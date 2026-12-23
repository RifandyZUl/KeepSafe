//! Account deletion.

use uuid::Uuid;

use super::JobError;
use crate::audit;
use crate::context::Services;

pub(super) async fn handle_account_delete(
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
