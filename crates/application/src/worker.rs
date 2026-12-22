//! Background job processing shared by the worker binary and tests.
//!
//! Delivery is at-least-once; every handler is idempotent and guarded by state
//! predicates. The outbox is the only way asynchronous work is enqueued, so a
//! state change and its follow-up job commit in the same transaction.

use std::collections::HashSet;
use std::io::{Cursor, Write};

use chrono::{DateTime, Duration, Utc};
use keepsafe_domain::file::{FileStatus, ascii_fallback_filename};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::audit;
use crate::context::Services;
use crate::error::AppError;
use crate::ports::{ScanOutcome, StorageError};

const OUTBOX_CLAIM_LIMIT: i64 = 10;
const EXPORT_OBJECT_PREFIX: &str = "exports/";
const ORPHAN_GRACE_MINUTES: i64 = 60;
const STALE_SCAN_MINUTES: i64 = 15;
const STALE_DELETE_MINUTES: i64 = 5;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct TickReport {
    pub completed: usize,
    pub retried: usize,
    pub dead: usize,
    pub reminders_delivered: u64,
    pub exports_expired: u64,
    pub accounts_completed: u64,
}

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
    pub orphans_deleted: u64,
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
enum JobError {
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
    let result = dispatch_event(services, event).await;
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

// ---------------------------------------------------------------------------
// Scan + promotion
// ---------------------------------------------------------------------------

type ScanRow = (
    Uuid,
    String,
    String,
    String,
    Option<String>,
    Option<DateTime<Utc>>,
);
type ReminderRow = (
    Uuid,
    Uuid,
    i32,
    chrono::NaiveDate,
    String,
    Option<DateTime<Utc>>,
    Option<DateTime<Utc>>,
    Option<DateTime<Utc>>,
);

async fn handle_scan(services: &Services, file_id: Uuid) -> Result<(), JobError> {
    let row: Option<ScanRow> =
        sqlx::query_as(
            "SELECT owner_user_id, status, object_key, quarantine_key, content_type_verified, deleted_at \
             FROM file_objects WHERE id = $1",
        )
        .bind(file_id)
        .fetch_optional(&services.pool)
        .await
        .map_err(|_| JobError::Retry("database_unavailable"))?;
    let Some((owner_user_id, status, clean_key, quarantine_key, content_type, deleted_at)) = row
    else {
        return Ok(());
    };
    if status != FileStatus::Scanning.as_str() || deleted_at.is_some() {
        return Ok(());
    }
    let Some(content_type) = content_type else {
        return reject_file(services, file_id, owner_user_id, "content_invalid").await;
    };

    let bytes = match services.storage.get(&quarantine_key).await {
        Ok(bytes) => bytes,
        Err(StorageError::NotFound) => return Err(JobError::Retry("quarantine_missing")),
        Err(_) => return Err(JobError::Retry("storage_unavailable")),
    };
    let outcome = services
        .scanner
        .scan(&content_type, &bytes)
        .await
        .map_err(|_| JobError::Retry("scanner_unavailable"))?;

    match outcome {
        ScanOutcome::Clean => {
            if services
                .storage
                .put(&clean_key, bytes, &content_type)
                .await
                .is_err()
            {
                return Err(JobError::Retry("storage_unavailable"));
            }
            let updated = sqlx::query(
                "UPDATE file_objects SET status = 'available', scan_result = 'clean', \
                     scan_at = now(), updated_at = now() \
                 WHERE id = $1 AND status = 'scanning' AND deleted_at IS NULL",
            )
            .bind(file_id)
            .execute(&services.pool)
            .await
            .map_err(|_| JobError::Retry("database_unavailable"))?;
            if updated.rows_affected() == 1 {
                let _ = services.storage.delete(&quarantine_key).await;
                audit::record(
                    &services.pool,
                    Some(owner_user_id),
                    "file.available",
                    Some("file_object"),
                    Some(file_id),
                    None,
                    "success",
                )
                .await;
            } else {
                // The file was deleted or otherwise moved while scanning.
                let _ = services.storage.delete(&clean_key).await;
            }
            Ok(())
        }
        ScanOutcome::MalwareDetected => {
            reject_file(services, file_id, owner_user_id, "malware_detected").await?;
            let _ = services.storage.delete(&quarantine_key).await;
            let _ = services.storage.delete(&clean_key).await;
            Ok(())
        }
        ScanOutcome::ContentInvalid(_) => {
            reject_file(services, file_id, owner_user_id, "content_invalid").await?;
            let _ = services.storage.delete(&quarantine_key).await;
            let _ = services.storage.delete(&clean_key).await;
            Ok(())
        }
    }
}

async fn reject_file(
    services: &Services,
    file_id: Uuid,
    owner_user_id: Uuid,
    scan_result: &'static str,
) -> Result<(), JobError> {
    let updated = sqlx::query(
        "UPDATE file_objects SET status = 'rejected', scan_result = $2, scan_at = now(), updated_at = now() \
         WHERE id = $1 AND status = 'scanning' AND deleted_at IS NULL",
    )
    .bind(file_id)
    .bind(scan_result)
    .execute(&services.pool)
    .await
    .map_err(|_| JobError::Retry("database_unavailable"))?;
    if updated.rows_affected() == 1 {
        audit::record(
            &services.pool,
            Some(owner_user_id),
            "file.rejected",
            Some("file_object"),
            Some(file_id),
            None,
            "denied",
        )
        .await;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Physical file deletion
// ---------------------------------------------------------------------------

async fn handle_file_delete(services: &Services, file_id: Uuid) -> Result<(), JobError> {
    let row: Option<(Uuid, String, String, String)> = sqlx::query_as(
        "SELECT owner_user_id, status, object_key, quarantine_key FROM file_objects WHERE id = $1",
    )
    .bind(file_id)
    .fetch_optional(&services.pool)
    .await
    .map_err(|_| JobError::Retry("database_unavailable"))?;
    let Some((owner_user_id, status, clean_key, quarantine_key)) = row else {
        return Ok(());
    };
    if status != FileStatus::Deleting.as_str() && status != FileStatus::Deleted.as_str() {
        // Deletion was not meant for this state (e.g. stale event after recovery).
        return Ok(());
    }

    services
        .storage
        .delete(&clean_key)
        .await
        .map_err(|_| JobError::Retry("storage_delete_failed"))?;
    services
        .storage
        .delete(&quarantine_key)
        .await
        .map_err(|_| JobError::Retry("storage_delete_failed"))?;

    if status == FileStatus::Deleting.as_str() {
        let updated = sqlx::query(
            "UPDATE file_objects SET status = 'deleted', updated_at = now() \
             WHERE id = $1 AND status = 'deleting'",
        )
        .bind(file_id)
        .execute(&services.pool)
        .await
        .map_err(|_| JobError::Retry("database_unavailable"))?;
        if updated.rows_affected() == 1 {
            audit::record(
                &services.pool,
                Some(owner_user_id),
                "file.purged",
                Some("file_object"),
                Some(file_id),
                None,
                "success",
            )
            .await;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Protected data export
// ---------------------------------------------------------------------------

#[derive(Debug, sqlx::FromRow)]
struct ExportItemRow {
    id: Uuid,
    name: String,
    description: Option<String>,
    purchased_on: Option<chrono::NaiveDate>,
    price: Option<rust_decimal::Decimal>,
    currency: String,
    merchant: Option<String>,
    created_at: DateTime<Utc>,
}

#[derive(Debug, sqlx::FromRow)]
struct ExportDocRow {
    id: Uuid,
    title: String,
    category: String,
    notes: Option<String>,
    item_id: Option<Uuid>,
    status: String,
    original_filename: Option<String>,
    content_type: Option<String>,
    size_bytes: Option<i64>,
    sha256: Option<Vec<u8>>,
    object_key: String,
    created_at: DateTime<Utc>,
}

#[derive(Debug, sqlx::FromRow)]
struct ExportWarrantyRow {
    id: Uuid,
    item_id: Uuid,
    provider: Option<String>,
    start_date: Option<chrono::NaiveDate>,
    end_date: Option<chrono::NaiveDate>,
    terms: Option<String>,
    document_ids: Vec<Uuid>,
    created_at: DateTime<Utc>,
}

async fn handle_export(services: &Services, export_id: Uuid) -> Result<(), JobError> {
    let row: Option<(String, Uuid, String, String, DateTime<Utc>)> = sqlx::query_as(
        "SELECT e.status, e.user_id, u.email, u.timezone, u.created_at \
         FROM export_requests e JOIN users u ON u.id = e.user_id WHERE e.id = $1",
    )
    .bind(export_id)
    .fetch_optional(&services.pool)
    .await
    .map_err(|_| JobError::Retry("database_unavailable"))?;
    let Some((status, user_id, email, timezone, user_created_at)) = row else {
        return Ok(());
    };
    if status == "ready" || status == "expired" {
        return Ok(());
    }
    sqlx::query("UPDATE export_requests SET status = 'processing' WHERE id = $1 AND status IN ('queued', 'processing', 'failed')")
        .bind(export_id)
        .execute(&services.pool)
        .await
        .map_err(|_| JobError::Retry("database_unavailable"))?;

    let zip_bytes = build_export_zip(services, user_id, &email, &timezone, user_created_at).await?;
    let size_bytes = zip_bytes.len() as i64;
    let object_key = format!("{EXPORT_OBJECT_PREFIX}{export_id}.zip");
    services
        .storage
        .put(
            &object_key,
            bytes::Bytes::from(zip_bytes),
            "application/zip",
        )
        .await
        .map_err(|_| JobError::Retry("storage_unavailable"))?;

    let ttl_hours = services.config.export_ttl_hours as i32;
    let updated = sqlx::query(
        "UPDATE export_requests SET status = 'ready', object_key = $2, size_bytes = $3, \
             expires_at = now() + make_interval(hours => $4::int), completed_at = now(), error_code = NULL \
         WHERE id = $1 AND status IN ('processing', 'queued', 'failed')",
    )
    .bind(export_id)
    .bind(&object_key)
    .bind(size_bytes)
    .bind(ttl_hours)
    .execute(&services.pool)
    .await
    .map_err(|_| JobError::Retry("database_unavailable"))?;
    if updated.rows_affected() == 1 {
        audit::record(
            &services.pool,
            Some(user_id),
            "privacy.export_ready",
            Some("export_request"),
            Some(export_id),
            None,
            "success",
        )
        .await;
    }
    Ok(())
}

fn zip_err(_: zip::result::ZipError) -> JobError {
    JobError::Permanent("export_archive_failed")
}

async fn build_export_zip(
    services: &Services,
    user_id: Uuid,
    email: &str,
    timezone: &str,
    user_created_at: DateTime<Utc>,
) -> Result<Vec<u8>, JobError> {
    let db = || JobError::Retry("database_unavailable");
    let items: Vec<ExportItemRow> = sqlx::query_as(
        "SELECT id, name, description, purchased_on, price, currency, merchant, created_at \
         FROM items WHERE owner_user_id = $1 AND deleted_at IS NULL ORDER BY created_at, id",
    )
    .bind(user_id)
    .fetch_all(&services.pool)
    .await
    .map_err(|_| db())?;

    let documents: Vec<ExportDocRow> = sqlx::query_as(
        "SELECT d.id, d.title, d.category, d.notes, d.item_id, f.status, \
                f.original_filename_sanitized AS original_filename, f.content_type_verified AS content_type, \
                f.size_bytes, f.sha256, f.object_key, d.created_at \
         FROM documents d JOIN file_objects f ON f.id = d.file_id AND f.owner_user_id = d.owner_user_id \
         WHERE d.owner_user_id = $1 AND d.deleted_at IS NULL AND f.deleted_at IS NULL \
         ORDER BY d.created_at, d.id",
    )
    .bind(user_id)
    .fetch_all(&services.pool)
    .await
    .map_err(|_| db())?;

    let warranties: Vec<ExportWarrantyRow> = sqlx::query_as(
        "SELECT w.id, w.item_id, w.provider, w.start_date, w.end_date, w.terms, \
                COALESCE((SELECT array_agg(wd.document_id ORDER BY wd.document_id) FROM warranty_documents wd \
                          WHERE wd.warranty_id = w.id), '{}'::uuid[]) AS document_ids, w.created_at \
         FROM warranties w \
         JOIN items i ON i.id = w.item_id AND i.owner_user_id = w.owner_user_id AND i.deleted_at IS NULL \
         WHERE w.owner_user_id = $1 AND w.deleted_at IS NULL ORDER BY w.created_at, w.id",
    )
    .bind(user_id)
    .fetch_all(&services.pool)
    .await
    .map_err(|_| db())?;

    let reminders: Vec<ReminderRow> =
        sqlx::query_as(
            "SELECT id, warranty_id, offset_days, scheduled_for, status, delivered_at, read_at, cancelled_at \
             FROM reminders WHERE owner_user_id = $1 ORDER BY scheduled_for, id",
        )
        .bind(user_id)
        .fetch_all(&services.pool)
        .await
        .map_err(|_| db())?;

    let metadata = json!({
        "exported_at": Utc::now(),
        "account": { "email": email, "timezone": timezone, "created_at": user_created_at },
        "items": items.iter().map(|item| json!({
            "id": item.id, "name": item.name, "description": item.description,
            "purchased_on": item.purchased_on,
            "price": item.price.map(|p| format!("{p:.2}")),
            "currency": item.currency, "merchant": item.merchant, "created_at": item.created_at,
        })).collect::<Vec<_>>(),
        "documents": documents.iter().map(|doc| json!({
            "id": doc.id, "title": doc.title, "category": doc.category, "notes": doc.notes,
            "item_id": doc.item_id, "file_status": doc.status, "file_included": doc.status == "available",
            "original_filename": doc.original_filename, "content_type": doc.content_type,
            "size_bytes": doc.size_bytes, "sha256_hex": doc.sha256.as_ref().map(hex::encode),
            "created_at": doc.created_at,
        })).collect::<Vec<_>>(),
        "warranties": warranties.iter().map(|w| json!({
            "id": w.id, "item_id": w.item_id, "provider": w.provider,
            "start_date": w.start_date, "end_date": w.end_date, "terms": w.terms,
            "document_ids": w.document_ids, "created_at": w.created_at,
        })).collect::<Vec<_>>(),
        "reminders": reminders.iter().map(|r| json!({
            "id": r.0, "warranty_id": r.1, "offset_days": r.2, "scheduled_for": r.3,
            "status": r.4, "delivered_at": r.5, "read_at": r.6, "cancelled_at": r.7,
        })).collect::<Vec<_>>(),
    });

    let mut options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut cursor);
        zip.start_file("metadata.json", options).map_err(zip_err)?;
        let metadata_bytes = serde_json::to_vec_pretty(&metadata)
            .map_err(|_| JobError::Permanent("export_encode_failed"))?;
        zip.write_all(&metadata_bytes)
            .map_err(|_| JobError::Permanent("export_archive_failed"))?;

        // items.csv
        let mut items_csv = csv::Writer::from_writer(Vec::new());
        items_csv
            .write_record([
                "id",
                "name",
                "description",
                "purchased_on",
                "price",
                "currency",
                "merchant",
                "created_at",
            ])
            .map_err(|_| JobError::Permanent("export_encode_failed"))?;
        for item in &items {
            items_csv
                .serialize((
                    item.id.to_string(),
                    &item.name,
                    &item.description,
                    item.purchased_on.map(|d| d.to_string()),
                    item.price.map(|p| format!("{p:.2}")),
                    &item.currency,
                    &item.merchant,
                    item.created_at.to_rfc3339(),
                ))
                .map_err(|_| JobError::Permanent("export_encode_failed"))?;
        }
        zip.start_file("items.csv", options).map_err(zip_err)?;
        zip.write_all(
            &items_csv
                .into_inner()
                .map_err(|_| JobError::Permanent("export_encode_failed"))?,
        )
        .map_err(|_| JobError::Permanent("export_archive_failed"))?;

        // documents.csv
        let mut docs_csv = csv::Writer::from_writer(Vec::new());
        docs_csv
            .write_record([
                "id",
                "title",
                "category",
                "item_id",
                "file_status",
                "original_filename",
                "content_type",
                "size_bytes",
                "sha256_hex",
                "created_at",
            ])
            .map_err(|_| JobError::Permanent("export_encode_failed"))?;
        for doc in &documents {
            docs_csv
                .serialize((
                    doc.id.to_string(),
                    &doc.title,
                    &doc.category,
                    doc.item_id.map(|id| id.to_string()),
                    &doc.status,
                    &doc.original_filename,
                    &doc.content_type,
                    doc.size_bytes,
                    doc.sha256.as_ref().map(hex::encode),
                    doc.created_at.to_rfc3339(),
                ))
                .map_err(|_| JobError::Permanent("export_encode_failed"))?;
        }
        zip.start_file("documents.csv", options).map_err(zip_err)?;
        zip.write_all(
            &docs_csv
                .into_inner()
                .map_err(|_| JobError::Permanent("export_encode_failed"))?,
        )
        .map_err(|_| JobError::Permanent("export_archive_failed"))?;

        // warranties.csv
        let mut warranties_csv = csv::Writer::from_writer(Vec::new());
        warranties_csv
            .write_record([
                "id",
                "item_id",
                "provider",
                "start_date",
                "end_date",
                "terms",
                "created_at",
            ])
            .map_err(|_| JobError::Permanent("export_encode_failed"))?;
        for warranty in &warranties {
            warranties_csv
                .serialize((
                    warranty.id.to_string(),
                    warranty.item_id.to_string(),
                    &warranty.provider,
                    warranty.start_date.map(|d| d.to_string()),
                    warranty.end_date.map(|d| d.to_string()),
                    &warranty.terms,
                    warranty.created_at.to_rfc3339(),
                ))
                .map_err(|_| JobError::Permanent("export_encode_failed"))?;
        }
        zip.start_file("warranties.csv", options).map_err(zip_err)?;
        zip.write_all(
            &warranties_csv
                .into_inner()
                .map_err(|_| JobError::Permanent("export_encode_failed"))?,
        )
        .map_err(|_| JobError::Permanent("export_archive_failed"))?;

        // Original files (only fully scanned/available objects).
        for doc in &documents {
            if doc.status != FileStatus::Available.as_str() {
                continue;
            }
            let bytes = services
                .storage
                .get(&doc.object_key)
                .await
                .map_err(|_| JobError::Retry("storage_unavailable"))?;
            let filename = doc
                .original_filename
                .clone()
                .unwrap_or_else(|| "dokumen".to_string());
            let safe = ascii_fallback_filename(
                &filename,
                doc.content_type
                    .as_deref()
                    .unwrap_or("application/octet-stream"),
            );
            options = options.large_file(true);
            zip.start_file(format!("files/{}-{}", doc.id, safe), options)
                .map_err(zip_err)?;
            zip.write_all(&bytes)
                .map_err(|_| JobError::Permanent("export_archive_failed"))?;
        }
        zip.finish().map_err(zip_err)?;
    }
    Ok(cursor.into_inner())
}

// ---------------------------------------------------------------------------
// Account deletion
// ---------------------------------------------------------------------------

async fn handle_account_delete(
    services: &Services,
    deletion_request_id: Uuid,
    user_id: Uuid,
) -> Result<(), JobError> {
    let db = || JobError::Retry("database_unavailable");
    let mut tx = services.pool.begin().await.map_err(|_| db())?;
    let updated = sqlx::query(
        "UPDATE deletion_requests SET status = 'processing' \
         WHERE id = $1 AND user_id = $2 AND status IN ('queued', 'processing')",
    )
    .bind(deletion_request_id)
    .bind(user_id)
    .execute(&mut *tx)
    .await
    .map_err(|_| db())?;
    if updated.rows_affected() == 0 {
        return Ok(());
    }

    sqlx::query(
        "UPDATE reminders SET status = 'cancelled', cancelled_at = now() \
         WHERE owner_user_id = $1 AND status IN ('scheduled', 'delivered', 'failed')",
    )
    .bind(user_id)
    .execute(&mut *tx)
    .await
    .map_err(|_| db())?;
    sqlx::query("DELETE FROM warranty_documents WHERE owner_user_id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(|_| db())?;
    sqlx::query("UPDATE warranties SET deleted_at = COALESCE(deleted_at, now()), updated_at = now() WHERE owner_user_id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(|_| db())?;
    sqlx::query("UPDATE documents SET deleted_at = COALESCE(deleted_at, now()), updated_at = now() WHERE owner_user_id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(|_| db())?;
    sqlx::query("UPDATE items SET deleted_at = COALESCE(deleted_at, now()), updated_at = now() WHERE owner_user_id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(|_| db())?;

    let file_ids: Vec<Uuid> = sqlx::query_scalar(
        "UPDATE file_objects SET status = 'deleting', deleted_at = COALESCE(deleted_at, now()), updated_at = now() \
         WHERE owner_user_id = $1 AND status <> 'deleted' RETURNING id",
    )
    .bind(user_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(|_| db())?;
    for file_id in file_ids {
        sqlx::query(
            "INSERT INTO outbox_events (aggregate_type, aggregate_id, event_type, payload, max_attempts) \
             VALUES ('file_object', $1, 'file.delete_requested', jsonb_build_object('file_id', $1::text), 8)",
        )
        .bind(file_id)
        .execute(&mut *tx)
        .await
        .map_err(|_| db())?;
    }

    let export_keys: Vec<(Uuid, Option<String>)> = sqlx::query_as(
        "UPDATE export_requests SET status = 'expired' \
         WHERE user_id = $1 AND status <> 'expired' RETURNING id, object_key",
    )
    .bind(user_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(|_| db())?;
    let mut key_pairs = export_keys;
    let existing_keys: Vec<(Uuid, Option<String>)> = sqlx::query_as(
        "SELECT id, object_key FROM export_requests WHERE user_id = $1 AND status = 'expired' AND object_key IS NOT NULL",
    )
    .bind(user_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(|_| db())?;
    for pair in existing_keys {
        if !key_pairs.iter().any(|(id, _)| *id == pair.0) {
            key_pairs.push(pair);
        }
    }
    tx.commit().await.map_err(|_| db())?;

    // Delete export objects after the logical account state is committed.
    for (export_id, object_key) in key_pairs {
        let Some(object_key) = object_key else {
            continue;
        };
        services
            .storage
            .delete(&object_key)
            .await
            .map_err(|_| JobError::Retry("export_cleanup_failed"))?;
        sqlx::query(
            "UPDATE export_requests SET object_key = NULL, size_bytes = NULL WHERE id = $1",
        )
        .bind(export_id)
        .execute(&services.pool)
        .await
        .map_err(|_| db())?;
    }

    audit::record(
        &services.pool,
        Some(user_id),
        "privacy.account_data_detached",
        Some("deletion_request"),
        Some(deletion_request_id),
        None,
        "success",
    )
    .await;
    Ok(())
}

// ---------------------------------------------------------------------------
// Scheduled reminders
// ---------------------------------------------------------------------------

/// Move due scheduled reminders to `delivered`, exactly once per logical row.
/// Concurrent workers skip rows locked by another transaction.
pub async fn deliver_due_reminders(pool: &PgPool) -> Result<u64, AppError> {
    let result = sqlx::query(
        "WITH due AS ( \
             SELECT r.id FROM reminders r \
             JOIN users u ON u.id = r.owner_user_id \
             JOIN warranties w ON w.id = r.warranty_id AND w.deleted_at IS NULL \
             WHERE r.status = 'scheduled' AND u.deleted_at IS NULL \
               AND r.scheduled_for <= (now() AT TIME ZONE u.timezone)::date \
             ORDER BY r.scheduled_for, r.id LIMIT 200 FOR UPDATE OF r SKIP LOCKED \
         ) \
         UPDATE reminders r SET status = 'delivered', delivered_at = now() \
         FROM due WHERE r.id = due.id",
    )
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

// ---------------------------------------------------------------------------
// Logical maintenance and storage reconciliation
// ---------------------------------------------------------------------------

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

    // 4. Delete unreferenced objects older than the grace period.
    let referenced_clean: HashSet<String> =
        sqlx::query_scalar("SELECT object_key FROM file_objects")
            .fetch_all(&services.pool)
            .await?
            .into_iter()
            .collect();
    let referenced_quarantine: HashSet<String> =
        sqlx::query_scalar("SELECT quarantine_key FROM file_objects")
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
    for object in clean_objects {
        if !referenced_clean.contains(&object.key)
            && is_old(object.last_modified)
            && services.storage.delete(&object.key).await.is_ok()
        {
            report.orphans_deleted += 1;
        }
    }
    for object in quarantine_objects {
        if !referenced_quarantine.contains(&object.key)
            && is_old(object.last_modified)
            && services.storage.delete(&object.key).await.is_ok()
        {
            report.orphans_deleted += 1;
        }
    }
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
