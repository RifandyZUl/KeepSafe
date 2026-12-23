//! Scheduled in-app reminders.

use sqlx::PgPool;

use crate::error::AppError;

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
