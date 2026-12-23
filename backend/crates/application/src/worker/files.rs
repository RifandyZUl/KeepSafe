//! Physical deletion of stored files.

use keepsafe_domain::file::FileStatus;
use uuid::Uuid;

use super::JobError;
use crate::audit;
use crate::context::Services;

pub(super) async fn handle_file_delete(services: &Services, file_id: Uuid) -> Result<(), JobError> {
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
