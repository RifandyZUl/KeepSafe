//! In-app reminder inbox.

use chrono::{DateTime, NaiveDate, Utc};
use keepsafe_domain::warranty::warranty_status;
use uuid::Uuid;

use crate::auth::AuthContext;
use crate::context::Services;
use crate::dto::{ReminderListResponse, ReminderView};
use crate::error::AppError;

#[derive(Debug, sqlx::FromRow)]
struct ReminderRow {
    id: Uuid,
    warranty_id: Uuid,
    item_id: Uuid,
    item_name: String,
    warranty_provider: Option<String>,
    warranty_end_date: Option<NaiveDate>,
    offset_days: i32,
    scheduled_for: NaiveDate,
    status: String,
    delivered_at: Option<DateTime<Utc>>,
    read_at: Option<DateTime<Utc>>,
    cancelled_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

/// `filter = "unread"` returns delivered but unread notifications. `all`
/// returns history (delivered/read/cancelled); future scheduled rows are not
/// notifications yet and are omitted.
pub async fn list_reminders(
    services: &Services,
    auth: &AuthContext,
    filter: Option<&str>,
) -> Result<ReminderListResponse, AppError> {
    let unread_only = match filter.unwrap_or("all") {
        "all" => false,
        "unread" => true,
        _ => {
            return Err(AppError::validation_one(
                "filter",
                "Filter harus 'all' atau 'unread'.",
            ));
        }
    };
    let today: NaiveDate = sqlx::query_scalar("SELECT (now() AT TIME ZONE $1)::date")
        .bind(&auth.timezone)
        .fetch_one(&services.pool)
        .await?;

    let rows: Vec<ReminderRow> = sqlx::query_as(
        "SELECT r.id, r.warranty_id, w.item_id, i.name AS item_name, w.provider AS warranty_provider, \
                w.end_date AS warranty_end_date, r.offset_days, r.scheduled_for, r.status, \
                r.delivered_at, r.read_at, r.cancelled_at, r.created_at \
         FROM reminders r \
         JOIN warranties w ON w.id = r.warranty_id AND w.owner_user_id = r.owner_user_id \
         JOIN items i ON i.id = w.item_id AND i.owner_user_id = w.owner_user_id \
         WHERE r.owner_user_id = $1 \
           AND (($2 = true AND r.status = 'delivered') \
                OR ($2 = false AND r.status IN ('delivered', 'read', 'cancelled'))) \
         ORDER BY r.delivered_at DESC NULLS LAST, r.scheduled_for DESC, r.created_at DESC \
         LIMIT 200",
    )
    .bind(auth.user_id)
    .bind(unread_only)
    .fetch_all(&services.pool)
    .await?;

    let unread_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM reminders WHERE owner_user_id = $1 AND status = 'delivered'",
    )
    .bind(auth.user_id)
    .fetch_one(&services.pool)
    .await?;

    let items = rows
        .into_iter()
        .map(|row| ReminderView {
            id: row.id,
            warranty_id: row.warranty_id,
            item_id: row.item_id,
            item_name: row.item_name,
            warranty_provider: row.warranty_provider,
            warranty_end_date: row.warranty_end_date,
            offset_days: row.offset_days,
            scheduled_for: row.scheduled_for,
            status: row.status,
            delivered_at: row.delivered_at,
            read_at: row.read_at,
            cancelled_at: row.cancelled_at,
            created_at: row.created_at,
            warranty_status: warranty_status(None, row.warranty_end_date, today),
        })
        .collect();
    Ok(ReminderListResponse {
        items,
        unread_count,
    })
}

/// Mark a delivered reminder as read. Idempotent; does not touch the warranty
/// or any other reminder schedule.
pub async fn mark_read(
    services: &Services,
    auth: &AuthContext,
    reminder_id: Uuid,
) -> Result<(), AppError> {
    let updated: Option<Uuid> = sqlx::query_scalar(
        "UPDATE reminders SET status = 'read', read_at = COALESCE(read_at, now()) \
         WHERE id = $1 AND owner_user_id = $2 AND status IN ('delivered', 'read') RETURNING id",
    )
    .bind(reminder_id)
    .bind(auth.user_id)
    .fetch_optional(&services.pool)
    .await?;
    if updated.is_some() {
        return Ok(());
    }

    let state: Option<(String,)> =
        sqlx::query_as("SELECT status FROM reminders WHERE id = $1 AND owner_user_id = $2")
            .bind(reminder_id)
            .bind(auth.user_id)
            .fetch_optional(&services.pool)
            .await?;
    match state {
        Some((status,)) if matches!(status.as_str(), "scheduled" | "cancelled" | "failed") => {
            Err(AppError::conflict(
                "invalid_state",
                "Pengingat ini belum dikirim atau sudah dibatalkan.",
            ))
        }
        _ => Err(AppError::not_found()),
    }
}
