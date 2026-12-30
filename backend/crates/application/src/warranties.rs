//! Warranty records, reminder materialization, and document linking.
//!
//! Status is always derived from `end_date` and the user's local "today".
//! Reminder rows are reconciled transactionally whenever a warranty is created,
//! changed, or removed, so expiry edits never leave stale pending reminders.

use chrono::{DateTime, NaiveDate, Utc};
use keepsafe_domain::ValidationIssue;
use keepsafe_domain::pagination::{decode_cursor, encode_cursor};
use keepsafe_domain::warranty::{
    DEFAULT_REMINDER_OFFSETS, WarrantyStatus, days_remaining, reminder_slots, validate_date_range,
    warranty_status,
};
use sqlx::{AssertSqlSafe, PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::audit;
use crate::auth::today_in_timezone;
use crate::context::Services;
use crate::dto::{CreateWarrantyInput, LinkDocumentInput, Page, UpdateWarrantyInput, WarrantyView};
use crate::error::AppError;
use crate::util::{clamp_limit, clean_optional, ensure_room};

#[derive(Debug, sqlx::FromRow)]
struct WarrantyRow {
    id: Uuid,
    item_id: Uuid,
    item_name: String,
    provider: Option<String>,
    start_date: Option<NaiveDate>,
    end_date: Option<NaiveDate>,
    terms: Option<String>,
    document_ids: Vec<Uuid>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl WarrantyRow {
    fn into_view(self, today: NaiveDate) -> WarrantyView {
        let status = warranty_status(self.start_date, self.end_date, today);
        WarrantyView {
            id: self.id,
            item_id: self.item_id,
            item_name: self.item_name,
            provider: self.provider,
            start_date: self.start_date,
            end_date: self.end_date,
            terms: self.terms,
            status,
            days_remaining: days_remaining(self.end_date, today),
            document_ids: self.document_ids,
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

const WARRANTY_SELECT: &str = "\
SELECT w.id, w.item_id, i.name AS item_name, w.provider, w.start_date, w.end_date, w.terms, \
       COALESCE(( \
           SELECT array_agg(wd.document_id ORDER BY wd.document_id) \
           FROM warranty_documents wd \
           JOIN documents d ON d.id = wd.document_id AND d.deleted_at IS NULL \
           WHERE wd.warranty_id = w.id \
       ), '{}'::uuid[]) AS document_ids, \
       w.created_at, w.updated_at \
FROM warranties w \
JOIN items i ON i.id = w.item_id AND i.owner_user_id = w.owner_user_id AND i.deleted_at IS NULL";

fn validate_provider(value: Option<String>) -> Result<Option<String>, ValidationIssue> {
    let cleaned = clean_optional(value);
    if cleaned
        .as_ref()
        .is_some_and(|text| text.chars().count() > 160)
    {
        return Err(ValidationIssue::new(
            "provider",
            "Nama penyedia garansi maksimal 160 karakter.",
        ));
    }
    Ok(cleaned)
}

fn validate_terms(value: Option<String>) -> Result<Option<String>, ValidationIssue> {
    let cleaned = clean_optional(value);
    if cleaned
        .as_ref()
        .is_some_and(|text| text.chars().count() > 4000)
    {
        return Err(ValidationIssue::new(
            "terms",
            "Ketentuan garansi maksimal 4.000 karakter.",
        ));
    }
    Ok(cleaned)
}

/// Make the reminder rows for a warranty match the schedule implied by its
/// current `end_date`. Cancelled rows are reactivated instead of duplicated so
/// the `(warranty_id, offset_days, scheduled_for)` unique constraint holds.
async fn reconcile_reminders_tx(
    tx: &mut Transaction<'_, Postgres>,
    owner_user_id: Uuid,
    warranty_id: Uuid,
    end_date: Option<NaiveDate>,
    today: NaiveDate,
) -> Result<(), AppError> {
    let desired = match end_date {
        Some(end) => reminder_slots(end, today, &DEFAULT_REMINDER_OFFSETS),
        None => Vec::new(),
    };

    let existing: Vec<(Uuid, i32, NaiveDate, String)> = sqlx::query_as(
        "SELECT id, offset_days, scheduled_for, status FROM reminders \
         WHERE warranty_id = $1 AND owner_user_id = $2 FOR UPDATE",
    )
    .bind(warranty_id)
    .bind(owner_user_id)
    .fetch_all(&mut **tx)
    .await?;

    let key = |offset: i32, date: NaiveDate| (offset, date);
    let desired_keys: std::collections::HashSet<(i32, NaiveDate)> = desired
        .iter()
        .map(|slot| key(slot.offset_days, slot.scheduled_for))
        .collect();

    // Cancel pending/unread notifications that no longer match the schedule.
    // Rows already marked read remain as history.
    for (id, offset, date, status) in &existing {
        if matches!(status.as_str(), "scheduled" | "delivered" | "failed")
            && !desired_keys.contains(&key(*offset, *date))
        {
            sqlx::query(
                "UPDATE reminders SET status = 'cancelled', cancelled_at = now() WHERE id = $1",
            )
            .bind(id)
            .execute(&mut **tx)
            .await?;
        }
    }

    for slot in &desired {
        let found = existing.iter().find(|(_, offset, date, _)| {
            *offset == slot.offset_days && *date == slot.scheduled_for
        });
        match found {
            Some((_, _, _, status))
                if matches!(status.as_str(), "scheduled" | "delivered" | "read") => {}
            Some((id, _, _, _)) => {
                // Cancelled/failed row for the same logical schedule: reactivate.
                sqlx::query(
                    "UPDATE reminders SET status = 'scheduled', delivered_at = NULL, \
                         read_at = NULL, cancelled_at = NULL WHERE id = $1",
                )
                .bind(id)
                .execute(&mut **tx)
                .await?;
            }
            None => {
                sqlx::query(
                    "INSERT INTO reminders (owner_user_id, warranty_id, offset_days, scheduled_for) \
                     VALUES ($1, $2, $3, $4)",
                )
                .bind(owner_user_id)
                .bind(warranty_id)
                .bind(slot.offset_days)
                .bind(slot.scheduled_for)
                .execute(&mut **tx)
                .await?;
            }
        }
    }
    Ok(())
}

async fn fetch_warranty(
    pool: &PgPool,
    owner_user_id: Uuid,
    warranty_id: Uuid,
) -> Result<Option<WarrantyRow>, AppError> {
    let sql = format!(
        "{WARRANTY_SELECT} WHERE w.id = $1 AND w.owner_user_id = $2 AND w.deleted_at IS NULL"
    );
    let row: Option<WarrantyRow> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(warranty_id)
        .bind(owner_user_id)
        .fetch_optional(pool)
        .await?;
    Ok(row)
}

pub async fn create_warranty(
    services: &Services,
    owner_user_id: Uuid,
    timezone: &str,
    input: CreateWarrantyInput,
    request_id: &str,
) -> Result<WarrantyView, AppError> {
    let mut issues = Vec::new();
    let provider = validate_provider(input.provider)
        .map_err(|issue| issues.push(issue))
        .ok();
    let terms = validate_terms(input.terms)
        .map_err(|issue| issues.push(issue))
        .ok();
    if !validate_date_range(input.start_date, input.end_date) {
        issues.push(ValidationIssue::new(
            "end_date",
            "Tanggal akhir garansi tidak boleh lebih awal dari tanggal mulai.",
        ));
    }
    if !issues.is_empty() {
        return Err(AppError::validation(issues));
    }
    let provider = provider.expect("validated");
    let terms = terms.expect("validated");
    let today = today_in_timezone(&services.pool, timezone).await?;

    let mut tx = services.pool.begin().await?;
    let item_ok: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM items WHERE id = $1 AND owner_user_id = $2 AND deleted_at IS NULL)",
    )
    .bind(input.item_id)
    .bind(owner_user_id)
    .fetch_one(&mut *tx)
    .await?;
    if !item_ok {
        return Err(AppError::not_found());
    }
    ensure_room(
        &mut *tx,
        "SELECT count(*) FROM warranties WHERE owner_user_id = $1",
        owner_user_id,
    )
    .await?;
    let warranty_id: Uuid = sqlx::query_scalar(
        "INSERT INTO warranties (owner_user_id, item_id, provider, start_date, end_date, terms) \
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
    )
    .bind(owner_user_id)
    .bind(input.item_id)
    .bind(&provider)
    .bind(input.start_date)
    .bind(input.end_date)
    .bind(&terms)
    .fetch_one(&mut *tx)
    .await?;

    reconcile_reminders_tx(&mut tx, owner_user_id, warranty_id, input.end_date, today).await?;
    tx.commit().await?;

    audit::record(
        &services.pool,
        Some(owner_user_id),
        "warranty.created",
        Some("warranty"),
        Some(warranty_id),
        Some(request_id),
        "success",
    )
    .await;
    let row = fetch_warranty(&services.pool, owner_user_id, warranty_id)
        .await?
        .ok_or_else(AppError::not_found)?;
    Ok(row.into_view(today))
}

pub async fn get_warranty(
    services: &Services,
    owner_user_id: Uuid,
    timezone: &str,
    warranty_id: Uuid,
) -> Result<WarrantyView, AppError> {
    let today = today_in_timezone(&services.pool, timezone).await?;
    let row = fetch_warranty(&services.pool, owner_user_id, warranty_id)
        .await?
        .ok_or_else(AppError::not_found)?;
    Ok(row.into_view(today))
}

pub async fn list_warranties(
    services: &Services,
    owner_user_id: Uuid,
    timezone: &str,
    item_id: Option<Uuid>,
    status: Option<String>,
    cursor: Option<String>,
    limit: Option<i64>,
) -> Result<Page<WarrantyView>, AppError> {
    let limit = clamp_limit(limit);
    let today = today_in_timezone(&services.pool, timezone).await?;
    let status =
        match status.as_deref().filter(|value| !value.is_empty()) {
            Some(raw) => Some(WarrantyStatus::parse(raw).ok_or_else(|| {
                AppError::validation_one("status", "Status garansi tidak dikenal.")
            })?),
            None => None,
        };
    let cursor =
        match cursor.as_deref().filter(|value| !value.is_empty()) {
            Some(raw) => Some(decode_cursor(raw).ok_or_else(|| {
                AppError::validation_one("cursor", "Cursor pencarian tidak valid.")
            })?),
            None => None,
        };
    let (cursor_created, cursor_id) = match cursor {
        Some((created_at, id)) => (Some(created_at), Some(id)),
        None => (None, None),
    };
    let soon_cutoff = today + chrono::Duration::days(keepsafe_domain::warranty::EXPIRING_SOON_DAYS);

    let sql = format!(
        "{WARRANTY_SELECT} \
         WHERE w.owner_user_id = $1 AND w.deleted_at IS NULL \
           AND ($2::uuid IS NULL OR w.item_id = $2) \
           AND ($3::timestamptz IS NULL OR (w.created_at, w.id) < ($3, $4)) \
           AND ($5::text IS NULL \
                OR ($5 = 'unknown' AND w.end_date IS NULL) \
                OR ($5 = 'active' AND w.end_date > $7) \
                OR ($5 = 'expiring_soon' AND w.end_date >= $6 AND w.end_date <= $7) \
                OR ($5 = 'expired' AND w.end_date < $6)) \
         ORDER BY w.created_at DESC, w.id DESC LIMIT $8"
    );
    let status_value = status.map(|value| value.as_str().to_string());
    let mut rows: Vec<WarrantyRow> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(owner_user_id)
        .bind(item_id)
        .bind(cursor_created)
        .bind(cursor_id)
        .bind(status_value)
        .bind(today)
        .bind(soon_cutoff)
        .bind(limit + 1)
        .fetch_all(&services.pool)
        .await?;

    let has_more = rows.len() as i64 > limit;
    if has_more {
        rows.truncate(limit as usize);
    }
    let next_cursor = if has_more {
        rows.last().map(|row| encode_cursor(row.created_at, row.id))
    } else {
        None
    };
    Ok(Page {
        items: rows.into_iter().map(|row| row.into_view(today)).collect(),
        next_cursor,
    })
}

type WarrantySnapshotRow = (
    Option<String>,
    Option<NaiveDate>,
    Option<NaiveDate>,
    Option<String>,
);

pub async fn update_warranty(
    services: &Services,
    owner_user_id: Uuid,
    timezone: &str,
    warranty_id: Uuid,
    input: UpdateWarrantyInput,
    request_id: &str,
) -> Result<WarrantyView, AppError> {
    if input.provider.is_none()
        && input.start_date.is_none()
        && input.end_date.is_none()
        && input.terms.is_none()
    {
        return Err(AppError::validation_one(
            "body",
            "Tidak ada perubahan yang dikirim.",
        ));
    }
    let today = today_in_timezone(&services.pool, timezone).await?;

    let mut tx = services.pool.begin().await?;
    let current: Option<WarrantySnapshotRow> = sqlx::query_as(
        "SELECT provider, start_date, end_date, terms FROM warranties \
             WHERE id = $1 AND owner_user_id = $2 AND deleted_at IS NULL FOR UPDATE",
    )
    .bind(warranty_id)
    .bind(owner_user_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((cur_provider, cur_start, cur_end, cur_terms)) = current else {
        return Err(AppError::not_found());
    };

    let mut issues = Vec::new();
    let provider = match input.provider {
        Some(value) => validate_provider(value)
            .map_err(|issue| issues.push(issue))
            .ok(),
        None => Some(cur_provider),
    };
    let terms = match input.terms {
        Some(value) => validate_terms(value)
            .map_err(|issue| issues.push(issue))
            .ok(),
        None => Some(cur_terms),
    };
    let start_date = input.start_date.unwrap_or(cur_start);
    let end_date = input.end_date.unwrap_or(cur_end);
    if !validate_date_range(start_date, end_date) {
        issues.push(ValidationIssue::new(
            "end_date",
            "Tanggal akhir garansi tidak boleh lebih awal dari tanggal mulai.",
        ));
    }
    if !issues.is_empty() {
        return Err(AppError::validation(issues));
    }
    let provider = provider.expect("validated");
    let terms = terms.expect("validated");

    sqlx::query(
        "UPDATE warranties SET provider = $3, start_date = $4, end_date = $5, terms = $6, \
             updated_at = now() \
         WHERE id = $1 AND owner_user_id = $2 AND deleted_at IS NULL",
    )
    .bind(warranty_id)
    .bind(owner_user_id)
    .bind(&provider)
    .bind(start_date)
    .bind(end_date)
    .bind(&terms)
    .execute(&mut *tx)
    .await?;

    reconcile_reminders_tx(&mut tx, owner_user_id, warranty_id, end_date, today).await?;
    tx.commit().await?;

    audit::record(
        &services.pool,
        Some(owner_user_id),
        "warranty.updated",
        Some("warranty"),
        Some(warranty_id),
        Some(request_id),
        "success",
    )
    .await;
    let row = fetch_warranty(&services.pool, owner_user_id, warranty_id)
        .await?
        .ok_or_else(AppError::not_found)?;
    Ok(row.into_view(today))
}

pub async fn delete_warranty(
    services: &Services,
    owner_user_id: Uuid,
    warranty_id: Uuid,
    request_id: &str,
) -> Result<(), AppError> {
    let mut tx = services.pool.begin().await?;
    let deleted: Option<Uuid> = sqlx::query_scalar(
        "UPDATE warranties SET deleted_at = now(), updated_at = now() \
         WHERE id = $1 AND owner_user_id = $2 AND deleted_at IS NULL RETURNING id",
    )
    .bind(warranty_id)
    .bind(owner_user_id)
    .fetch_optional(&mut *tx)
    .await?;
    if deleted.is_none() {
        return Err(AppError::not_found());
    }
    sqlx::query(
        "UPDATE reminders SET status = 'cancelled', cancelled_at = now() \
         WHERE warranty_id = $1 AND owner_user_id = $2 AND status IN ('scheduled', 'delivered', 'failed')",
    )
    .bind(warranty_id)
    .bind(owner_user_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM warranty_documents WHERE warranty_id = $1 AND owner_user_id = $2")
        .bind(warranty_id)
        .bind(owner_user_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    audit::record(
        &services.pool,
        Some(owner_user_id),
        "warranty.deleted",
        Some("warranty"),
        Some(warranty_id),
        Some(request_id),
        "success",
    )
    .await;
    Ok(())
}

/// Link an owner's document to an owner's warranty. Both ownership checks run
/// inside one transaction and the composite foreign keys enforce the same
/// invariant at the database level.
pub async fn link_document(
    services: &Services,
    owner_user_id: Uuid,
    warranty_id: Uuid,
    input: LinkDocumentInput,
    request_id: &str,
) -> Result<(), AppError> {
    let mut tx = services.pool.begin().await?;
    let warranty_ok: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM warranties WHERE id = $1 AND owner_user_id = $2 AND deleted_at IS NULL)",
    )
    .bind(warranty_id)
    .bind(owner_user_id)
    .fetch_one(&mut *tx)
    .await?;
    if !warranty_ok {
        return Err(AppError::not_found());
    }
    let document_ok: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM documents WHERE id = $1 AND owner_user_id = $2 AND deleted_at IS NULL)",
    )
    .bind(input.document_id)
    .bind(owner_user_id)
    .fetch_one(&mut *tx)
    .await?;
    if !document_ok {
        return Err(AppError::not_found());
    }
    sqlx::query(
        "INSERT INTO warranty_documents (warranty_id, document_id, owner_user_id) \
         VALUES ($1, $2, $3) ON CONFLICT (warranty_id, document_id) DO NOTHING",
    )
    .bind(warranty_id)
    .bind(input.document_id)
    .bind(owner_user_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    audit::record(
        &services.pool,
        Some(owner_user_id),
        "warranty.document_linked",
        Some("warranty"),
        Some(warranty_id),
        Some(request_id),
        "success",
    )
    .await;
    Ok(())
}

/// Remove a link. The original file and document metadata are untouched.
pub async fn unlink_document(
    services: &Services,
    owner_user_id: Uuid,
    warranty_id: Uuid,
    input: LinkDocumentInput,
    request_id: &str,
) -> Result<(), AppError> {
    let mut tx = services.pool.begin().await?;
    let warranty_ok: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM warranties WHERE id = $1 AND owner_user_id = $2 AND deleted_at IS NULL)",
    )
    .bind(warranty_id)
    .bind(owner_user_id)
    .fetch_one(&mut *tx)
    .await?;
    if !warranty_ok {
        return Err(AppError::not_found());
    }
    let result = sqlx::query(
        "DELETE FROM warranty_documents WHERE warranty_id = $1 AND document_id = $2 AND owner_user_id = $3",
    )
    .bind(warranty_id)
    .bind(input.document_id)
    .bind(owner_user_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    if result.rows_affected() > 0 {
        audit::record(
            &services.pool,
            Some(owner_user_id),
            "warranty.document_unlinked",
            Some("warranty"),
            Some(warranty_id),
            Some(request_id),
            "success",
        )
        .await;
    }
    Ok(())
}
