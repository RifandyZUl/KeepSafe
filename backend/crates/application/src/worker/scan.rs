//! Malware scanning and promotion out of quarantine.

use chrono::{DateTime, Utc};
use keepsafe_domain::file::FileStatus;
use uuid::Uuid;

use super::JobError;
use crate::audit;
use crate::context::Services;
use crate::ports::{ScanOutcome, StorageError};

type ScanRow = (
    Uuid,
    String,
    String,
    String,
    Option<String>,
    Option<DateTime<Utc>>,
);

pub(super) async fn handle_scan(services: &Services, file_id: Uuid) -> Result<(), JobError> {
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
                // Deleted while scanning: remove the copy. If another worker finished
                // the same scan first, that copy is the user's file and must stay.
                let deleted: Option<bool> = sqlx::query_scalar(
                    "SELECT status IN ('deleting', 'deleted') FROM file_objects WHERE id = $1",
                )
                .bind(file_id)
                .fetch_optional(&services.pool)
                .await
                .map_err(|_| JobError::Retry("database_unavailable"))?;
                if deleted.unwrap_or(true) {
                    let _ = services.storage.delete(&clean_key).await;
                }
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
