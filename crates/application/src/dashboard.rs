//! Owner-scoped dashboard aggregates.

use chrono::{Duration, NaiveDate};
use keepsafe_domain::warranty::{EXPIRING_SOON_DAYS, days_remaining, warranty_status};
use uuid::Uuid;

use crate::auth::AuthContext;
use crate::context::Services;
use crate::dto::{DashboardView, UpcomingWarrantyView};
use crate::error::AppError;

pub async fn dashboard(services: &Services, auth: &AuthContext) -> Result<DashboardView, AppError> {
    let today: NaiveDate = sqlx::query_scalar("SELECT (now() AT TIME ZONE $1)::date")
        .bind(&auth.timezone)
        .fetch_one(&services.pool)
        .await?;
    let soon_cutoff = today + Duration::days(EXPIRING_SOON_DAYS);
    let owner = auth.user_id;

    let total_items: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM items WHERE owner_user_id = $1 AND deleted_at IS NULL",
    )
    .bind(owner)
    .fetch_one(&services.pool)
    .await?;

    let available_documents: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM documents d \
         JOIN file_objects f ON f.id = d.file_id AND f.owner_user_id = d.owner_user_id \
         WHERE d.owner_user_id = $1 AND d.deleted_at IS NULL AND f.deleted_at IS NULL \
           AND f.status = 'available'",
    )
    .bind(owner)
    .fetch_one(&services.pool)
    .await?;

    let (active_warranties, expiring_soon_warranties, expired_warranties): (i64, i64, i64) =
        sqlx::query_as(
            "SELECT \
               COUNT(*) FILTER (WHERE w.end_date >= $2)::bigint, \
               COUNT(*) FILTER (WHERE w.end_date >= $2 AND w.end_date <= $3)::bigint, \
               COUNT(*) FILTER (WHERE w.end_date < $2)::bigint \
             FROM warranties w \
             JOIN items i ON i.id = w.item_id AND i.owner_user_id = w.owner_user_id AND i.deleted_at IS NULL \
             WHERE w.owner_user_id = $1 AND w.deleted_at IS NULL",
        )
        .bind(owner)
        .bind(today)
        .bind(soon_cutoff)
        .fetch_one(&services.pool)
        .await?;

    let unread_reminders: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM reminders WHERE owner_user_id = $1 AND status = 'delivered'",
    )
    .bind(owner)
    .fetch_one(&services.pool)
    .await?;

    let storage_used_bytes: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(size_bytes), 0)::bigint FROM file_objects \
         WHERE owner_user_id = $1 AND deleted_at IS NULL AND status IN ('scanning', 'available')",
    )
    .bind(owner)
    .fetch_one(&services.pool)
    .await?;

    let upcoming_rows: Vec<(Uuid, Uuid, String, Option<String>, NaiveDate)> = sqlx::query_as(
        "SELECT w.id, w.item_id, i.name, w.provider, w.end_date \
         FROM warranties w \
         JOIN items i ON i.id = w.item_id AND i.owner_user_id = w.owner_user_id AND i.deleted_at IS NULL \
         WHERE w.owner_user_id = $1 AND w.deleted_at IS NULL AND w.end_date >= $2 \
         ORDER BY w.end_date ASC, w.created_at ASC LIMIT 5",
    )
    .bind(owner)
    .bind(today)
    .fetch_all(&services.pool)
    .await?;

    let upcoming = upcoming_rows
        .into_iter()
        .map(
            |(warranty_id, item_id, item_name, provider, end_date)| UpcomingWarrantyView {
                warranty_id,
                item_id,
                item_name,
                provider,
                end_date,
                days_remaining: days_remaining(Some(end_date), today).unwrap_or_default(),
                status: warranty_status(None, Some(end_date), today),
            },
        )
        .collect();

    Ok(DashboardView {
        total_items,
        available_documents,
        active_warranties,
        expiring_soon_warranties,
        expired_warranties,
        unread_reminders,
        storage_used_bytes,
        storage_quota_bytes: services.config.storage_quota_bytes as i64,
        upcoming,
    })
}
