//! Small shared helpers for tokens, hashing, and formatting.

use rand::RngCore;
use rust_decimal::Decimal;
use sha2::{Digest, Sha256};

/// Generate a 256-bit random token. Returns `(raw_token_for_email, sha256_hash)`.
/// Only the hash is ever stored; the raw token exists only in the email link.
pub fn generate_token() -> (String, Vec<u8>) {
    let mut bytes = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    let raw = hex::encode(bytes);
    let hash = Sha256::digest(raw.as_bytes()).to_vec();
    (raw, hash)
}

pub fn sha256_bytes(input: &[u8]) -> Vec<u8> {
    Sha256::digest(input).to_vec()
}

pub fn sha256_hex(input: &[u8]) -> String {
    hex::encode(Sha256::digest(input))
}

pub fn format_price(value: Option<Decimal>) -> Option<String> {
    value.map(|price| format!("{price:.2}"))
}

/// Rows one account may ever create per table, deleted ones included. Far above any
/// household, low enough that one account cannot fill the database.
const MAX_ROWS_PER_ACCOUNT: i64 = 5_000;

/// shortcut: parallel requests can pass the limit by a few rows; lock the user row
/// if the number ever has to be exact.
pub(crate) async fn ensure_room(
    db: impl sqlx::PgExecutor<'_>,
    count_sql: &'static str,
    owner_user_id: uuid::Uuid,
) -> Result<(), crate::AppError> {
    let rows: i64 = sqlx::query_scalar(count_sql)
        .bind(owner_user_id)
        .fetch_one(db)
        .await?;
    if rows < MAX_ROWS_PER_ACCOUNT {
        return Ok(());
    }
    Err(crate::AppError::conflict(
        "account_limit",
        format!("Batas {MAX_ROWS_PER_ACCOUNT} catatan untuk akun ini sudah tercapai."),
    ))
}

/// Clamp a user-supplied page size to the public contract (1..=100).
pub fn clamp_limit(limit: Option<i64>) -> i64 {
    limit.unwrap_or(20).clamp(1, 100)
}

/// Trim and collapse only outer whitespace; returns `None` for empty strings.
pub fn clean_optional(input: Option<String>) -> Option<String> {
    input.and_then(|value| {
        let trimmed = value.trim().to_string();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_hash_matches_raw_token() {
        let (raw, hash) = generate_token();
        assert_eq!(raw.len(), 64);
        assert_eq!(hash, sha256_bytes(raw.as_bytes()));
        let (raw2, _) = generate_token();
        assert_ne!(raw, raw2);
    }

    #[test]
    fn limit_is_clamped() {
        assert_eq!(clamp_limit(None), 20);
        assert_eq!(clamp_limit(Some(0)), 1);
        assert_eq!(clamp_limit(Some(500)), 100);
        assert_eq!(clamp_limit(Some(50)), 50);
    }
}
