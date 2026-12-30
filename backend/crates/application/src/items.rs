//! Item (belongings) use cases. Every query is scoped by `owner_user_id`.

use std::str::FromStr;

use chrono::{DateTime, NaiveDate, Utc};
use keepsafe_domain::ValidationIssue;
use keepsafe_domain::pagination::{decode_cursor, encode_cursor};
use rust_decimal::Decimal;
use sqlx::{AssertSqlSafe, PgPool};
use uuid::Uuid;

use crate::audit;
use crate::context::Services;
use crate::dto::{CreateItemInput, ItemView, Page, UpdateItemInput};
use crate::error::AppError;
use crate::util::{clamp_limit, clean_optional, ensure_room, format_price};

#[derive(Debug, sqlx::FromRow)]
struct ItemRow {
    id: Uuid,
    name: String,
    description: Option<String>,
    purchased_on: Option<NaiveDate>,
    price: Option<Decimal>,
    currency: String,
    merchant: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl ItemRow {
    fn into_view(self) -> ItemView {
        ItemView {
            id: self.id,
            name: self.name,
            description: self.description,
            purchased_on: self.purchased_on,
            price: format_price(self.price),
            currency: self.currency,
            merchant: self.merchant,
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

const ITEM_COLUMNS: &str =
    "id, name, description, purchased_on, price, currency, merchant, created_at, updated_at";

fn escape_like(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

pub fn validate_name(value: &str) -> Result<String, ValidationIssue> {
    let trimmed = value.trim();
    let length = trimmed.chars().count();
    if !(1..=120).contains(&length) {
        return Err(ValidationIssue::new(
            "name",
            "Nama barang wajib diisi, 1–120 karakter.",
        ));
    }
    Ok(trimmed.to_string())
}

pub fn validate_description(value: Option<String>) -> Result<Option<String>, ValidationIssue> {
    let cleaned = clean_optional(value);
    if cleaned
        .as_ref()
        .is_some_and(|text| text.chars().count() > 2000)
    {
        return Err(ValidationIssue::new(
            "description",
            "Deskripsi maksimal 2.000 karakter.",
        ));
    }
    Ok(cleaned)
}

pub fn validate_merchant(value: Option<String>) -> Result<Option<String>, ValidationIssue> {
    let cleaned = clean_optional(value);
    if cleaned
        .as_ref()
        .is_some_and(|text| text.chars().count() > 160)
    {
        return Err(ValidationIssue::new(
            "merchant",
            "Nama pemasok maksimal 160 karakter.",
        ));
    }
    Ok(cleaned)
}

pub fn validate_currency(value: Option<String>) -> Result<String, ValidationIssue> {
    let currency = value
        .unwrap_or_else(|| "IDR".to_string())
        .trim()
        .to_uppercase();
    if currency.len() != 3 || !currency.chars().all(|c| c.is_ascii_uppercase()) {
        return Err(ValidationIssue::new(
            "currency",
            "Mata uang harus berupa kode 3 huruf, misalnya IDR.",
        ));
    }
    Ok(currency)
}

/// Parse a decimal price without floating point or scientific notation.
pub fn parse_price(value: &str) -> Result<Decimal, ValidationIssue> {
    let invalid = || {
        ValidationIssue::new(
            "price",
            "Harga harus berupa angka rupiah yang valid, tanpa notasi ilmiah.",
        )
    };
    let raw = value.trim();
    if raw.is_empty() || raw.starts_with('-') || raw.starts_with('+') {
        return Err(invalid());
    }
    let (whole, fraction) = match raw.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (raw, None),
    };
    if whole.is_empty() || whole.len() > 13 || !whole.chars().all(|c| c.is_ascii_digit()) {
        return Err(invalid());
    }
    if let Some(fraction) = fraction
        && (fraction.is_empty()
            || fraction.len() > 2
            || !fraction.chars().all(|c| c.is_ascii_digit()))
    {
        return Err(invalid());
    }
    let normalized = match fraction {
        Some(fraction) => format!("{whole}.{fraction}"),
        None => whole.to_string(),
    };
    let price = Decimal::from_str(&normalized).map_err(|_| invalid())?;
    if price < Decimal::ZERO || price > Decimal::new(999_999_999_999_999, 2) {
        return Err(invalid());
    }
    Ok(price)
}

pub async fn list_items(
    services: &Services,
    owner_user_id: Uuid,
    search: Option<String>,
    cursor: Option<String>,
    limit: Option<i64>,
) -> Result<Page<ItemView>, AppError> {
    let limit = clamp_limit(limit);
    let search = clean_optional(search).map(|value| escape_like(&value));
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

    let sql = format!(
        "SELECT {ITEM_COLUMNS} FROM items \
         WHERE owner_user_id = $1 AND deleted_at IS NULL \
           AND ($2::text IS NULL OR name ILIKE ('%' || $2 || '%') ESCAPE '\\') \
           AND ($3::timestamptz IS NULL OR (created_at, id) < ($3, $4)) \
         ORDER BY created_at DESC, id DESC LIMIT $5"
    );
    let mut rows: Vec<ItemRow> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(owner_user_id)
        .bind(search)
        .bind(cursor_created)
        .bind(cursor_id)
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
        items: rows.into_iter().map(ItemRow::into_view).collect(),
        next_cursor,
    })
}

pub async fn create_item(
    services: &Services,
    owner_user_id: Uuid,
    input: CreateItemInput,
    request_id: &str,
) -> Result<ItemView, AppError> {
    let mut issues = Vec::new();
    let name = validate_name(&input.name)
        .map_err(|issue| issues.push(issue))
        .ok();
    let description = validate_description(input.description)
        .map_err(|issue| issues.push(issue))
        .ok();
    let merchant = validate_merchant(input.merchant)
        .map_err(|issue| issues.push(issue))
        .ok();
    let currency = validate_currency(input.currency)
        .map_err(|issue| issues.push(issue))
        .ok();
    let price = input
        .price
        .map(|raw| parse_price(&raw).map_err(|issue| issues.push(issue)));
    if !issues.is_empty() {
        return Err(AppError::validation(issues));
    }
    let price = price.and_then(Result::ok);
    let name = name.expect("validated above");
    let description = description.expect("validated above");
    let merchant = merchant.expect("validated above");
    let currency = currency.expect("validated above");
    ensure_room(
        &services.pool,
        "SELECT count(*) FROM items WHERE owner_user_id = $1",
        owner_user_id,
    )
    .await?;

    let sql = format!(
        "INSERT INTO items (owner_user_id, name, description, purchased_on, price, currency, merchant) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING {ITEM_COLUMNS}"
    );
    let row: ItemRow = sqlx::query_as(AssertSqlSafe(sql))
        .bind(owner_user_id)
        .bind(&name)
        .bind(&description)
        .bind(input.purchased_on)
        .bind(price)
        .bind(&currency)
        .bind(&merchant)
        .fetch_one(&services.pool)
        .await?;

    audit::record(
        &services.pool,
        Some(owner_user_id),
        "item.created",
        Some("item"),
        Some(row.id),
        Some(request_id),
        "success",
    )
    .await;
    Ok(row.into_view())
}

pub async fn get_item(
    services: &Services,
    owner_user_id: Uuid,
    item_id: Uuid,
) -> Result<ItemView, AppError> {
    let sql = format!(
        "SELECT {ITEM_COLUMNS} FROM items WHERE id = $1 AND owner_user_id = $2 AND deleted_at IS NULL"
    );
    let row: Option<ItemRow> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(item_id)
        .bind(owner_user_id)
        .fetch_optional(&services.pool)
        .await?;
    row.map(ItemRow::into_view).ok_or_else(AppError::not_found)
}

pub async fn update_item(
    services: &Services,
    owner_user_id: Uuid,
    item_id: Uuid,
    input: UpdateItemInput,
    request_id: &str,
) -> Result<ItemView, AppError> {
    if input.name.is_none()
        && input.description.is_none()
        && input.purchased_on.is_none()
        && input.price.is_none()
        && input.currency.is_none()
        && input.merchant.is_none()
    {
        return Err(AppError::validation_one(
            "body",
            "Tidak ada perubahan yang dikirim.",
        ));
    }

    let mut tx = services.pool.begin().await?;
    let sql = format!(
        "SELECT {ITEM_COLUMNS} FROM items \
         WHERE id = $1 AND owner_user_id = $2 AND deleted_at IS NULL FOR UPDATE"
    );
    let current: Option<ItemRow> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(item_id)
        .bind(owner_user_id)
        .fetch_optional(&mut *tx)
        .await?;
    let Some(current) = current else {
        return Err(AppError::not_found());
    };

    let mut issues = Vec::new();
    let name = match input.name {
        Some(value) => validate_name(&value)
            .map_err(|issue| issues.push(issue))
            .ok(),
        None => Some(current.name.clone()),
    };
    let description = match input.description {
        Some(value) => validate_description(value)
            .map_err(|issue| issues.push(issue))
            .ok(),
        None => Some(current.description.clone()),
    };
    let merchant = match input.merchant {
        Some(value) => validate_merchant(value)
            .map_err(|issue| issues.push(issue))
            .ok(),
        None => Some(current.merchant.clone()),
    };
    let currency = match input.currency {
        Some(value) => validate_currency(Some(value))
            .map_err(|issue| issues.push(issue))
            .ok(),
        None => Some(current.currency.clone()),
    };
    let purchased_on = match input.purchased_on {
        Some(value) => Some(value),
        None => Some(current.purchased_on),
    };
    let price: Option<Option<Decimal>> = match input.price {
        Some(Some(raw)) => Some(parse_price(&raw).map_err(|issue| issues.push(issue)).ok()),
        Some(None) => Some(None),
        None => Some(current.price),
    };
    if !issues.is_empty() {
        return Err(AppError::validation(issues));
    }

    let sql = format!(
        "UPDATE items SET name = $3, description = $4, purchased_on = $5, price = $6, \
             currency = $7, merchant = $8, updated_at = now() \
         WHERE id = $1 AND owner_user_id = $2 AND deleted_at IS NULL RETURNING {ITEM_COLUMNS}"
    );
    let row: ItemRow = sqlx::query_as(AssertSqlSafe(sql))
        .bind(item_id)
        .bind(owner_user_id)
        .bind(name.unwrap_or_default())
        .bind(description.flatten())
        .bind(purchased_on.flatten())
        .bind(price.flatten())
        .bind(currency.unwrap_or_else(|| "IDR".to_string()))
        .bind(merchant.flatten())
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;

    audit::record(
        &services.pool,
        Some(owner_user_id),
        "item.updated",
        Some("item"),
        Some(item_id),
        Some(request_id),
        "success",
    )
    .await;
    Ok(row.into_view())
}

/// Soft-delete an item, cancel its warranties' pending reminders, and detach
/// (not delete) documents that referenced it. Runs in one transaction.
pub async fn delete_item(
    services: &Services,
    owner_user_id: Uuid,
    item_id: Uuid,
    request_id: &str,
) -> Result<(), AppError> {
    let mut tx = services.pool.begin().await?;
    let deleted: Option<Uuid> = sqlx::query_scalar(
        "UPDATE items SET deleted_at = now(), updated_at = now() \
         WHERE id = $1 AND owner_user_id = $2 AND deleted_at IS NULL RETURNING id",
    )
    .bind(item_id)
    .bind(owner_user_id)
    .fetch_optional(&mut *tx)
    .await?;
    if deleted.is_none() {
        return Err(AppError::not_found());
    }

    sqlx::query(
        "UPDATE reminders r SET status = 'cancelled', cancelled_at = now() \
         FROM warranties w \
         WHERE r.warranty_id = w.id AND w.item_id = $1 AND w.owner_user_id = $2 \
           AND r.status IN ('scheduled', 'delivered')",
    )
    .bind(item_id)
    .bind(owner_user_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "DELETE FROM warranty_documents wd USING warranties w \
         WHERE wd.warranty_id = w.id AND w.item_id = $1 AND w.owner_user_id = $2",
    )
    .bind(item_id)
    .bind(owner_user_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE warranties SET deleted_at = now(), updated_at = now() \
         WHERE item_id = $1 AND owner_user_id = $2 AND deleted_at IS NULL",
    )
    .bind(item_id)
    .bind(owner_user_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE documents SET item_id = NULL, updated_at = now() \
         WHERE item_id = $1 AND owner_user_id = $2 AND deleted_at IS NULL",
    )
    .bind(item_id)
    .bind(owner_user_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    audit::record(
        &services.pool,
        Some(owner_user_id),
        "item.deleted",
        Some("item"),
        Some(item_id),
        Some(request_id),
        "success",
    )
    .await;
    Ok(())
}

/// Used by the worker/privacy flows to check whether an item belongs to a user.
pub async fn item_exists(
    pool: &PgPool,
    owner_user_id: Uuid,
    item_id: Uuid,
) -> Result<bool, AppError> {
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM items WHERE id = $1 AND owner_user_id = $2 AND deleted_at IS NULL)",
    )
    .bind(item_id)
    .bind(owner_user_id)
    .fetch_one(pool)
    .await?;
    Ok(exists)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn price_parser_accepts_two_decimals_and_rejects_exponents() {
        assert_eq!(
            parse_price("12000000").unwrap(),
            Decimal::new(1_200_000_000, 2)
        );
        assert_eq!(
            parse_price("12000000.5").unwrap(),
            Decimal::new(1_200_000_050, 2)
        );
        assert!(parse_price("1e3").is_err());
        assert!(parse_price("-1").is_err());
        assert!(parse_price("1.234").is_err());
        assert!(parse_price("").is_err());
        assert!(parse_price("10000000000000.00").is_err());
    }

    #[test]
    fn like_escaping_neutralizes_wildcards() {
        assert_eq!(escape_like("100%_laptop\\"), "100\\%\\_laptop\\\\");
    }

    #[test]
    fn name_and_currency_validation() {
        assert_eq!(validate_name("  Laptop  ").unwrap(), "Laptop");
        assert!(validate_name("   ").is_err());
        assert!(validate_name(&"x".repeat(121)).is_err());
        assert_eq!(validate_currency(None).unwrap(), "IDR");
        assert_eq!(validate_currency(Some("usd".into())).unwrap(), "USD");
        assert!(validate_currency(Some("rupiah".into())).is_err());
    }
}
