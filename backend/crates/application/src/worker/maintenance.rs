//! Periodic reconciliation and retention.

use std::collections::HashSet;

use chrono::{DateTime, Duration, Utc};
use uuid::Uuid;

use super::EXPORT_OBJECT_PREFIX;
use crate::context::Services;
use crate::error::AppError;
use crate::ports::StorageError;

const STALE_DELETE_MINUTES: i64 = 5;
const STALE_SCAN_MINUTES: i64 = 15;
const ORPHAN_GRACE_MINUTES: i64 = 60;

/// Result of one retention cleanup pass (see `docs/retention-policy.md`).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RetentionReport {
    pub sessions_deleted: u64,
    pub auth_tokens_deleted: u64,
    pub idempotency_keys_deleted: u64,
    pub outbox_events_deleted: u64,
    pub audit_events_deleted: u64,
    pub export_requests_deleted: u64,
    pub deletion_requests_deleted: u64,
    pub rate_limit_buckets_deleted: u64,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ReconcileReport {
    pub exports_expired: u64,
    pub accounts_completed: u64,
    pub files_marked_missing: u64,
    pub scans_marked_failed: u64,
    pub deletions_requeued: u64,
    pub files_recovered: u64,
    /// User files in storage that no database row knows; never deleted here.
    pub unknown_files: u64,
    pub orphans_deleted: u64,
}

async fn expire_exports(services: &Services) -> Result<u64, AppError> {
    let rows: Vec<(Uuid, Option<String>)> = sqlx::query_as(
        "SELECT id, object_key FROM export_requests \
         WHERE status = 'ready' AND expires_at IS NOT NULL AND expires_at <= now() \
         ORDER BY expires_at LIMIT 100",
    )
    .fetch_all(&services.pool)
    .await?;
    let mut expired = 0;
    for (id, object_key) in rows {
        if let Some(key) = object_key {
            match services.storage.delete(&key).await {
                Ok(()) | Err(StorageError::NotFound) => {}
                Err(_) => continue,
            }
        }
        sqlx::query(
            "UPDATE export_requests SET status = 'expired', object_key = NULL WHERE id = $1 AND status = 'ready'",
        )
        .bind(id)
        .execute(&services.pool)
        .await?;
        expired += 1;
    }
    Ok(expired)
}

async fn complete_account_deletions(services: &Services) -> Result<u64, AppError> {
    let result = sqlx::query(
        "UPDATE deletion_requests d SET status = 'completed', completed_at = now() \
         WHERE d.status = 'processing' \
           AND NOT EXISTS (SELECT 1 FROM file_objects f WHERE f.owner_user_id = d.user_id AND f.status <> 'deleted') \
           AND NOT EXISTS (SELECT 1 FROM export_requests e WHERE e.user_id = d.user_id AND e.object_key IS NOT NULL)",
    )
    .execute(&services.pool)
    .await?;
    Ok(result.rows_affected())
}

/// Run logical maintenance and object-store reconciliation. Intended to run
/// periodically (not on every fast poll) in the worker loop.
pub async fn run_reconcile(services: &Services) -> Result<ReconcileReport, AppError> {
    let mut report = ReconcileReport {
        exports_expired: expire_exports(services).await?,
        accounts_completed: complete_account_deletions(services).await?,
        ..ReconcileReport::default()
    };

    let listed = |prefix: &'static str| {
        let storage = services.storage.clone();
        async move { storage.list(prefix).await }
    };
    let clean_objects = listed("clean/").await;
    let quarantine_objects = listed("quarantine/").await;
    let export_objects = listed(EXPORT_OBJECT_PREFIX).await;
    let (Ok(clean_objects), Ok(quarantine_objects), Ok(export_objects)) =
        (clean_objects, quarantine_objects, export_objects)
    else {
        tracing::warn!("storage listing unavailable; skipping orphan reconciliation");
        return Ok(report);
    };

    // 1. Fail closed for available rows whose clean object is missing.
    let clean_keys: HashSet<&str> = clean_objects
        .iter()
        .map(|object| object.key.as_str())
        .collect();
    let available: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, object_key FROM file_objects WHERE status = 'available' AND deleted_at IS NULL",
    )
    .fetch_all(&services.pool)
    .await?;
    for (file_id, object_key) in available {
        if !clean_keys.contains(object_key.as_str()) {
            sqlx::query(
                "UPDATE file_objects SET status = 'failed', scan_result = 'object_missing', updated_at = now() \
                 WHERE id = $1 AND status = 'available'",
            )
            .bind(file_id)
            .execute(&services.pool)
            .await?;
            report.files_marked_missing += 1;
        }
    }

    // Undo that mark when the object is back, for example after correcting S3_BUCKET.
    let present: Vec<&str> = clean_keys.iter().copied().collect();
    report.files_recovered = sqlx::query(
        "UPDATE file_objects SET status = 'available', scan_result = 'clean', updated_at = now() \
         WHERE status = 'failed' AND scan_result = 'object_missing' AND deleted_at IS NULL \
           AND object_key = ANY($1)",
    )
    .bind(&present)
    .execute(&services.pool)
    .await?
    .rows_affected();

    // 2. Stale scanning rows with no pending scan job -> terminal failed.
    let stale_scans: Vec<Uuid> = sqlx::query_scalar(
        "SELECT f.id FROM file_objects f \
         WHERE f.status = 'scanning' AND f.deleted_at IS NULL \
           AND f.updated_at < now() - make_interval(mins => $1::int) \
           AND NOT EXISTS (SELECT 1 FROM outbox_events o \
                           WHERE o.aggregate_type = 'file_object' AND o.aggregate_id = f.id \
                             AND o.event_type = 'scan.requested' AND o.processed_at IS NULL AND o.dead_at IS NULL)",
    )
    .bind(STALE_SCAN_MINUTES as i32)
    .fetch_all(&services.pool)
    .await?;
    for file_id in stale_scans {
        let updated = sqlx::query(
            "UPDATE file_objects SET status = 'failed', scan_result = 'scan_unavailable', scan_at = now(), updated_at = now() \
             WHERE id = $1 AND status = 'scanning'",
        )
        .bind(file_id)
        .execute(&services.pool)
        .await?;
        report.scans_marked_failed += updated.rows_affected();
    }

    // 3. Stale deleting rows with no pending delete job -> re-enqueue once.
    let stale_deletes: Vec<Uuid> = sqlx::query_scalar(
        "SELECT f.id FROM file_objects f \
         WHERE f.status = 'deleting' \
           AND f.updated_at < now() - make_interval(mins => $1::int) \
           AND NOT EXISTS (SELECT 1 FROM outbox_events o \
                           WHERE o.aggregate_type = 'file_object' AND o.aggregate_id = f.id \
                             AND o.event_type = 'file.delete_requested' AND o.processed_at IS NULL AND o.dead_at IS NULL)",
    )
    .bind(STALE_DELETE_MINUTES as i32)
    .fetch_all(&services.pool)
    .await?;
    for file_id in stale_deletes {
        sqlx::query(
            "INSERT INTO outbox_events (aggregate_type, aggregate_id, event_type, payload, max_attempts) \
             VALUES ('file_object', $1, 'file.delete_requested', jsonb_build_object('file_id', $1::text), 8)",
        )
        .bind(file_id)
        .execute(&services.pool)
        .await?;
        report.deletions_requeued += 1;
    }

    // 4. Unreferenced objects. Only exports are removed: they can be made again.
    // User files are only reported, because after restoring an older database, or
    // with the wrong bucket configured, every newer file looks unreferenced.
    let referenced_files: HashSet<String> =
        sqlx::query_scalar("SELECT unnest(ARRAY[object_key, quarantine_key]) FROM file_objects")
            .fetch_all(&services.pool)
            .await?
            .into_iter()
            .collect();
    let referenced_exports: HashSet<String> =
        sqlx::query_scalar("SELECT object_key FROM export_requests WHERE object_key IS NOT NULL")
            .fetch_all(&services.pool)
            .await?
            .into_iter()
            .collect();
    let cutoff = Utc::now() - Duration::minutes(ORPHAN_GRACE_MINUTES);
    let is_old =
        |last_modified: Option<DateTime<Utc>>| last_modified.is_none_or(|time| time < cutoff);
    report.unknown_files = clean_objects
        .iter()
        .chain(&quarantine_objects)
        .filter(|object| !referenced_files.contains(&object.key) && is_old(object.last_modified))
        .count() as u64;
    for object in export_objects {
        if !referenced_exports.contains(&object.key)
            && is_old(object.last_modified)
            && services.storage.delete(&object.key).await.is_ok()
        {
            report.orphans_deleted += 1;
        }
    }

    Ok(report)
}

/// Maintenance that does not touch object listings (cheap enough for tests and
/// frequent polling): expire ready exports whose TTL elapsed and complete
/// account deletions whose physical files are gone.
pub async fn run_logical_maintenance(services: &Services) -> Result<(u64, u64), AppError> {
    let expired = expire_exports(services).await?;
    let completed = complete_account_deletions(services).await?;
    Ok((expired, completed))
}

/// Apply the documented retention schedule. Intended to run periodically (the
/// worker runs it at startup and then every six hours). Every statement is
/// idempotent and only removes rows that are past their retention window;
/// terminal records needed for an ongoing investigation are protected by the
/// configured windows (`AUDIT_RETENTION_DAYS`, etc.).
pub async fn run_retention(services: &Services) -> Result<RetentionReport, AppError> {
    let pool = &services.pool;

    // Sessions: keep revoked/expired rows for one day so that logs and support
    // can correlate a just-ended session; delete everything older.
    let sessions_deleted = sqlx::query(
        "DELETE FROM sessions WHERE expires_at < now() - interval '1 day' \
            OR (revoked_at IS NOT NULL AND revoked_at < now() - interval '1 day')",
    )
    .execute(pool)
    .await?
    .rows_affected();

    // Verification and reset tokens are single-use; once expired for a day
    // they have no remaining purpose.
    let auth_tokens_deleted =
        sqlx::query("DELETE FROM auth_tokens WHERE expires_at < now() - interval '1 day'")
            .execute(pool)
            .await?
            .rows_affected();

    // Idempotency keys only matter while the client may still retry.
    let idempotency_keys_deleted =
        sqlx::query("DELETE FROM idempotency_keys WHERE expires_at < now()")
            .execute(pool)
            .await?
            .rows_affected();

    // Processed outbox events are kept 30 days for tracing; dead-lettered
    // events are kept 90 days so operators can inspect and replay them.
    let outbox_events_deleted = sqlx::query(
        "DELETE FROM outbox_events \
         WHERE (processed_at IS NOT NULL AND processed_at < now() - interval '30 days') \
            OR (dead_at IS NOT NULL AND dead_at < now() - interval '90 days')",
    )
    .execute(pool)
    .await?
    .rows_affected();

    let audit_events_deleted = sqlx::query(
        "DELETE FROM audit_events WHERE occurred_at < now() - make_interval(days => $1::int)",
    )
    .bind(services.config.audit_retention_days as i32)
    .execute(pool)
    .await?
    .rows_affected();

    // Only terminal export metadata is removed; queued/processing rows belong
    // to active jobs. Object bytes are removed earlier by `expire_exports`.
    let export_requests_deleted = sqlx::query(
        "DELETE FROM export_requests \
         WHERE status IN ('ready', 'failed', 'expired') \
           AND COALESCE(completed_at, created_at) < now() - make_interval(days => $1::int)",
    )
    .bind(services.config.export_metadata_retention_days as i32)
    .execute(pool)
    .await?
    .rows_affected();

    // Deletion requests are the proof that an account was erased. Keep the
    // terminal record for the configured window; never drop open requests.
    let deletion_requests_deleted = sqlx::query(
        "DELETE FROM deletion_requests \
         WHERE status IN ('completed', 'failed') \
           AND COALESCE(completed_at, requested_at) < now() - make_interval(days => $1::int)",
    )
    .bind(services.config.deletion_request_retention_days as i32)
    .execute(pool)
    .await?
    .rows_affected();

    // Rate-limit buckets older than the longest window (one hour) cannot
    // affect any decision; two hours leaves margin for clock skew.
    let rate_limit_buckets_deleted = sqlx::query(
        "DELETE FROM rate_limit_buckets WHERE window_start < now() - interval '2 hours'",
    )
    .execute(pool)
    .await?
    .rows_affected();

    Ok(RetentionReport {
        sessions_deleted,
        auth_tokens_deleted,
        idempotency_keys_deleted,
        outbox_events_deleted,
        audit_events_deleted,
        export_requests_deleted,
        deletion_requests_deleted,
        rate_limit_buckets_deleted,
    })
}
