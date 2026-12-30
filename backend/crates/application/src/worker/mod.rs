//! Background job processing shared by the worker binary and tests.
//!
//! Delivery is at-least-once; every handler is idempotent and guarded by state
//! predicates. The outbox is the only way asynchronous work is enqueued, so a
//! state change and its follow-up job commit in the same transaction.

mod account;
mod export;
mod files;
pub(crate) mod mail;
mod maintenance;
mod reminders;
mod scan;

use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

use crate::context::Services;
use crate::error::AppError;

use account::handle_account_delete;
use export::{export_temp_path, handle_export};
use files::handle_file_delete;
use scan::handle_scan;

pub use mail::raise_alert;
pub use maintenance::{
    ReconcileReport, RetentionReport, run_logical_maintenance, run_reconcile, run_retention,
};
pub use reminders::deliver_due_reminders;

const EXPORT_OBJECT_PREFIX: &str = "exports/";
const OUTBOX_CLAIM_LIMIT: i64 = 10;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct TickReport {
    pub completed: usize,
    pub retried: usize,
    pub dead: usize,
    pub reminders_delivered: u64,
    pub exports_expired: u64,
    pub accounts_completed: u64,
}

#[derive(Debug, sqlx::FromRow)]
struct OutboxEvent {
    id: Uuid,
    aggregate_type: String,
    aggregate_id: Uuid,
    event_type: String,
    payload: sqlx::types::Json<Value>,
    attempts: i32,
    max_attempts: i32,
}

#[derive(Debug)]
pub(crate) enum JobError {
    Retry(&'static str),
    Permanent(&'static str),
}

impl JobError {
    fn code(&self) -> &'static str {
        match self {
            Self::Retry(code) | Self::Permanent(code) => code,
        }
    }
}

/// Execute one poll cycle: claim and process up to ten outbox events, then
/// deliver all due reminders. Safe to run concurrently in multiple workers.
pub async fn run_once(services: &Services) -> Result<TickReport, AppError> {
    let mut report = TickReport::default();
    let events = claim_events(&services.pool).await?;
    for event in events {
        process_event(services, &event, &mut report).await?;
    }
    report.reminders_delivered = deliver_due_reminders(&services.pool).await?;
    Ok(report)
}

async fn claim_events(pool: &PgPool) -> Result<Vec<OutboxEvent>, AppError> {
    let events: Vec<OutboxEvent> = sqlx::query_as(
        "WITH due AS ( \
             SELECT id FROM outbox_events \
             WHERE processed_at IS NULL AND dead_at IS NULL AND available_at <= now() \
               AND (locked_until IS NULL OR locked_until < now()) \
             ORDER BY available_at, id LIMIT $1 FOR UPDATE SKIP LOCKED \
         ) \
         UPDATE outbox_events e SET locked_until = now() + interval '90 seconds', attempts = e.attempts + 1 \
         FROM due WHERE e.id = due.id \
         RETURNING e.id, e.aggregate_type, e.aggregate_id, e.event_type, e.payload, e.attempts, e.max_attempts",
    )
    .bind(OUTBOX_CLAIM_LIMIT)
    .fetch_all(pool)
    .await?;
    Ok(events)
}

async fn process_event(
    services: &Services,
    event: &OutboxEvent,
    report: &mut TickReport,
) -> Result<(), AppError> {
    // Only reachable when earlier attempts killed the process before it could
    // record a failure; running the job again would kill it again.
    let result = if event.attempts > event.max_attempts {
        Err(JobError::Permanent("attempts_exhausted"))
    } else {
        dispatch_event(services, event).await
    };
    match result {
        Ok(()) => {
            sqlx::query(
                "UPDATE outbox_events SET processed_at = now(), locked_until = NULL, last_error = NULL WHERE id = $1",
            )
            .bind(event.id)
            .execute(&services.pool)
            .await?;
            report.completed += 1;
        }
        Err(error) => {
            let permanent = matches!(error, JobError::Permanent(_));
            let exhausted = permanent || event.attempts >= event.max_attempts;
            if exhausted {
                sqlx::query(
                    "UPDATE outbox_events SET dead_at = now(), locked_until = NULL, last_error = $2 WHERE id = $1",
                )
                .bind(event.id)
                .bind(error.code())
                .execute(&services.pool)
                .await?;
                tracing::error!(aggregate_type = %event.aggregate_type, event_type = %event.event_type, aggregate_id = %event.aggregate_id, code = error.code(), "outbox event dead-lettered");
                finalize_dead_event(services, event, error.code()).await?;
                report.dead += 1;
            } else {
                // Exponential backoff: 5s, 10s, 20s, 40s, capped at 300s.
                let backoff = (5_i64 * 2_i64.pow((event.attempts - 1).max(0) as u32)).min(300);
                sqlx::query(
                    "UPDATE outbox_events SET available_at = now() + make_interval(secs => $2), \
                         locked_until = NULL, last_error = $3 WHERE id = $1",
                )
                .bind(event.id)
                .bind(backoff as f64)
                .bind(error.code())
                .execute(&services.pool)
                .await?;
                tracing::warn!(event_type = %event.event_type, aggregate_id = %event.aggregate_id, code = error.code(), "outbox event will be retried");
                report.retried += 1;
            }
        }
    }
    Ok(())
}

async fn dispatch_event(services: &Services, event: &OutboxEvent) -> Result<(), JobError> {
    match event.event_type.as_str() {
        "scan.requested" => {
            let file_id = payload_uuid(event, "file_id")?;
            handle_scan(services, file_id).await
        }
        "file.delete_requested" => {
            let file_id = payload_uuid(event, "file_id")?;
            handle_file_delete(services, file_id).await
        }
        "export.requested" => {
            let export_id = payload_uuid(event, "export_id")?;
            handle_export(services, export_id).await
        }
        "account.delete_requested" => {
            let deletion_request_id = payload_uuid(event, "deletion_request_id")?;
            let user_id = payload_uuid(event, "user_id")?;
            handle_account_delete(services, deletion_request_id, user_id).await
        }
        "mail.verify_email" => {
            let user_id = payload_uuid(event, "user_id")?;
            mail::deliver(services, user_id, mail::AccountMail::Verify).await
        }
        "mail.password_reset" => {
            let user_id = payload_uuid(event, "user_id")?;
            mail::deliver(services, user_id, mail::AccountMail::Reset).await
        }
        "mail.alert" => mail::deliver_alert(services, &event.payload.0).await,
        _ => Err(JobError::Permanent("unknown_event_type")),
    }
}

fn payload_uuid(event: &OutboxEvent, key: &str) -> Result<Uuid, JobError> {
    event
        .payload
        .0
        .get(key)
        .and_then(Value::as_str)
        .and_then(|value| Uuid::parse_str(value).ok())
        .ok_or(JobError::Permanent("invalid_event_payload"))
}

async fn finalize_dead_event(
    services: &Services,
    event: &OutboxEvent,
    code: &str,
) -> Result<(), AppError> {
    match event.event_type.as_str() {
        "scan.requested" => {
            if let Ok(file_id) = payload_uuid(event, "file_id") {
                sqlx::query(
                    "UPDATE file_objects SET status = 'failed', scan_result = 'scan_unavailable', \
                         scan_at = now(), updated_at = now() \
                     WHERE id = $1 AND status = 'scanning' AND deleted_at IS NULL",
                )
                .bind(file_id)
                .execute(&services.pool)
                .await?;
            }
        }
        "export.requested" => {
            if let Ok(export_id) = payload_uuid(event, "export_id") {
                let _ = std::fs::remove_file(export_temp_path(export_id));
                sqlx::query(
                    "UPDATE export_requests SET status = 'failed', error_code = $2 \
                     WHERE id = $1 AND status IN ('queued', 'processing')",
                )
                .bind(export_id)
                .bind(code)
                .execute(&services.pool)
                .await?;
            }
        }
        "account.delete_requested" => {
            if let Ok(request_id) = payload_uuid(event, "deletion_request_id") {
                sqlx::query(
                    "UPDATE deletion_requests SET status = 'failed', failure_reason_code = $2 \
                     WHERE id = $1 AND status IN ('queued', 'processing')",
                )
                .bind(request_id)
                .bind(code)
                .execute(&services.pool)
                .await?;
            }
        }
        _ => {}
    }
    Ok(())
}
