//! Optional second factor: time-based one-time codes (RFC 6238, SHA-1, 30 s, 6 digits).
//!
//! shortcut: the secret is stored unencrypted, so a stolen database copy also gives
//! away the codes (never the password); encrypt it once a key store exists.

use chrono::Utc;
use rand::RngCore;
use sha1::{Digest, Sha1};
use sqlx::PgPool;
use uuid::Uuid;

use crate::audit;
use crate::auth::{AuthContext, reauthenticate};
use crate::context::Services;
use crate::dto::{ReauthInput, TwoFactorCodeInput, TwoFactorDisableInput, TwoFactorSetupView};
use crate::error::AppError;

const STEP_SECONDS: i64 = 30;

fn hmac_sha1(key: &[u8; 20], message: &[u8]) -> [u8; 20] {
    let pad = |byte: u8| {
        let mut block = [byte; 64];
        block.iter_mut().zip(key).for_each(|(b, k)| *b ^= k);
        block
    };
    let inner = Sha1::new().chain_update(pad(0x36)).chain_update(message);
    Sha1::new()
        .chain_update(pad(0x5c))
        .chain_update(inner.finalize())
        .finalize()
        .into()
}

fn code_at(secret: &[u8; 20], step: i64) -> u32 {
    let mac = hmac_sha1(secret, &step.to_be_bytes());
    let at = usize::from(mac[19] & 0x0f);
    let value = u32::from_be_bytes([mac[at], mac[at + 1], mac[at + 2], mac[at + 3]]);
    (value & 0x7fff_ffff) % 1_000_000
}

/// Base32 without padding. 20 bytes are exactly 32 characters.
fn base32(bytes: &[u8; 20]) -> String {
    const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut out = String::with_capacity(32);
    for chunk in bytes.chunks(5) {
        let bits = chunk.iter().fold(0u64, |acc, b| acc << 8 | u64::from(*b));
        for shift in (0..8).rev() {
            out.push(ALPHABET[(bits >> (shift * 5) & 31) as usize] as char);
        }
    }
    out
}

/// Check a code and mark it used. One step of clock drift is allowed either way.
pub(crate) async fn verify_code(
    pool: &PgPool,
    user_id: Uuid,
    code: &str,
) -> Result<bool, AppError> {
    let digits: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(false);
    }
    let secret: Option<Vec<u8>> =
        sqlx::query_scalar("SELECT totp_secret FROM users WHERE id = $1 AND deleted_at IS NULL")
            .bind(user_id)
            .fetch_optional(pool)
            .await?
            .flatten();
    let Some(secret) = secret.and_then(|raw| <[u8; 20]>::try_from(raw).ok()) else {
        return Ok(false);
    };
    let now = Utc::now().timestamp() / STEP_SECONDS;
    let Some(step) =
        (now - 1..=now + 1).find(|step| format!("{:06}", code_at(&secret, *step)) == digits)
    else {
        return Ok(false);
    };
    let updated = sqlx::query(
        "UPDATE users SET totp_last_step = $2 \
         WHERE id = $1 AND (totp_last_step IS NULL OR totp_last_step < $2)",
    )
    .bind(user_id)
    .bind(step)
    .execute(pool)
    .await?;
    Ok(updated.rows_affected() == 1)
}

fn wrong_code() -> AppError {
    AppError::validation_one(
        "code",
        "Kode salah atau sudah dipakai. Tunggu kode berikutnya, lalu coba lagi.",
    )
}

/// Create a pending secret. It protects nothing until `enable` proves that the
/// authenticator app knows it.
pub async fn setup(
    services: &Services,
    auth: &AuthContext,
    input: ReauthInput,
) -> Result<TwoFactorSetupView, AppError> {
    reauthenticate(services, auth, input.password, "two_factor:user").await?;
    let mut secret = [0u8; 20];
    rand::rngs::OsRng.fill_bytes(&mut secret);
    let updated = sqlx::query(
        "UPDATE users SET totp_secret = $2, totp_last_step = NULL \
         WHERE id = $1 AND totp_enabled_at IS NULL AND deleted_at IS NULL",
    )
    .bind(auth.user_id)
    .bind(&secret[..])
    .execute(&services.pool)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(AppError::conflict(
            "two_factor_enabled",
            "Verifikasi dua langkah sudah aktif.",
        ));
    }
    let secret = base32(&secret);
    let uri = format!(
        "otpauth://totp/KeepSafe:{}?secret={secret}&issuer=KeepSafe",
        auth.email.replace('%', "%25").replace(['?', '#', '&'], "_")
    );
    Ok(TwoFactorSetupView { secret, uri })
}

pub async fn enable(
    services: &Services,
    auth: &AuthContext,
    input: TwoFactorCodeInput,
    request_id: &str,
) -> Result<(), AppError> {
    services
        .enforce_rate_limit("two_factor:user", &auth.user_id.to_string())
        .await?;
    if !verify_code(&services.pool, auth.user_id, &input.code).await? {
        return Err(wrong_code());
    }
    let mut tx = services.pool.begin().await?;
    sqlx::query(
        "UPDATE users SET totp_enabled_at = COALESCE(totp_enabled_at, now()) WHERE id = $1",
    )
    .bind(auth.user_id)
    .execute(&mut *tx)
    .await?;
    // Sessions opened with the password alone end here.
    sqlx::query(
        "UPDATE sessions SET revoked_at = now() \
         WHERE user_id = $1 AND id <> $2 AND revoked_at IS NULL",
    )
    .bind(auth.user_id)
    .bind(auth.session_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    record(
        services,
        auth.user_id,
        "auth.two_factor_enabled",
        request_id,
    )
    .await;
    Ok(())
}

pub async fn disable(
    services: &Services,
    auth: &AuthContext,
    input: TwoFactorDisableInput,
    request_id: &str,
) -> Result<(), AppError> {
    reauthenticate(services, auth, input.password, "two_factor:user").await?;
    if !verify_code(&services.pool, auth.user_id, &input.code).await? {
        return Err(wrong_code());
    }
    clear(&services.pool, auth.user_id).await?;
    record(
        services,
        auth.user_id,
        "auth.two_factor_disabled",
        request_id,
    )
    .await;
    Ok(())
}

async fn clear(pool: &PgPool, user_id: Uuid) -> Result<(), AppError> {
    sqlx::query(
        "UPDATE users SET totp_secret = NULL, totp_enabled_at = NULL, totp_last_step = NULL \
         WHERE id = $1",
    )
    .bind(user_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// For the person who runs the server, when somebody lost their phone.
/// Returns `false` when the account does not exist.
pub async fn reset_by_operator(services: &Services, email: &str) -> Result<bool, AppError> {
    let user: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM users WHERE email = $1 AND deleted_at IS NULL")
            .bind(keepsafe_domain::user::normalize_email(email))
            .fetch_optional(&services.pool)
            .await?;
    let Some(user_id) = user else {
        return Ok(false);
    };
    clear(&services.pool, user_id).await?;
    record(services, user_id, "auth.two_factor_reset", "operator").await;
    Ok(true)
}

async fn record(services: &Services, user_id: Uuid, event: &str, request_id: &str) {
    audit::record(
        &services.pool,
        Some(user_id),
        event,
        Some("user"),
        Some(user_id),
        Some(request_id),
        "success",
    )
    .await;
}

/// The code an authenticator app shows for this secret, `offset` steps from now.
#[doc(hidden)]
pub fn code_for_tests(secret: &[u8], offset: i64) -> String {
    let secret = secret.try_into().expect("20-byte secret");
    let step = Utc::now().timestamp() / STEP_SECONDS + offset;
    format!("{:06}", code_at(secret, step))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_rfc_6238_vectors() {
        let secret = b"12345678901234567890";
        for (seconds, code) in [
            (59, 287_082),
            (1_111_111_109, 81_804),
            (1_234_567_890, 5_924),
            (20_000_000_000, 353_130),
        ] {
            assert_eq!(code_at(secret, seconds / STEP_SECONDS), code);
        }
        assert_eq!(base32(secret), "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
    }
}
