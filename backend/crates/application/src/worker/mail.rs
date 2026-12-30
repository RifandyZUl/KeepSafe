//! Account and alert mail. The API tries once right after the request; the
//! outbox event it leaves behind lets the worker retry when that fails.

use chrono::{Duration, Utc};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use super::JobError;
use crate::context::Services;
use crate::error::AppError;
use crate::util::generate_token;

const VERIFY_TOKEN_TTL_HOURS: i64 = 24;
const RESET_TOKEN_TTL_MINUTES: i64 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AccountMail {
    Verify,
    Reset,
}

impl AccountMail {
    pub(crate) fn event_type(self) -> &'static str {
        match self {
            Self::Verify => "mail.verify_email",
            Self::Reset => "mail.password_reset",
        }
    }

    fn purpose(self) -> &'static str {
        match self {
            Self::Verify => "email_verify",
            Self::Reset => "password_reset",
        }
    }
}

/// Replace every open token of this purpose with a new one; returns it raw.
pub(crate) async fn issue_token(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    purpose: &str,
    ttl: Duration,
) -> Result<String, AppError> {
    revoke_tokens(tx, user_id, purpose).await?;
    let (raw, hash) = generate_token();
    sqlx::query(
        "INSERT INTO auth_tokens (user_id, purpose, token_hash, expires_at) VALUES ($1, $2, $3, $4)",
    )
    .bind(user_id)
    .bind(purpose)
    .bind(hash)
    .bind(Utc::now() + ttl)
    .execute(&mut **tx)
    .await?;
    Ok(raw)
}

pub(crate) async fn revoke_tokens(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    purpose: &str,
) -> Result<(), AppError> {
    sqlx::query(
        "UPDATE auth_tokens SET used_at = now() \
         WHERE user_id = $1 AND purpose = $2 AND used_at IS NULL",
    )
    .bind(user_id)
    .bind(purpose)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Record the mail in the caller's transaction. The worker leaves it alone for a
/// minute, the time `send_now` gets. The token is made when the mail is sent, so
/// the database never holds a usable link.
pub(crate) async fn enqueue(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    mail: AccountMail,
) -> Result<Uuid, AppError> {
    let id = sqlx::query_scalar(
        "INSERT INTO outbox_events \
             (aggregate_type, aggregate_id, event_type, payload, max_attempts, available_at) \
         VALUES ('user', $1, $2, jsonb_build_object('user_id', $1::text), 10, now() + interval '1 minute') \
         RETURNING id",
    )
    .bind(user_id)
    .bind(mail.event_type())
    .fetch_one(&mut **tx)
    .await?;
    Ok(id)
}

pub(crate) async fn send_now(
    services: &Services,
    event_id: Uuid,
    user_id: Uuid,
    mail: AccountMail,
) {
    match deliver(services, user_id, mail).await {
        Ok(()) => {
            // On failure here the person gets a second, equally valid mail.
            let _ = sqlx::query("UPDATE outbox_events SET processed_at = now() WHERE id = $1")
                .bind(event_id)
                .execute(&services.pool)
                .await;
        }
        Err(error) => {
            tracing::warn!(
                event_type = mail.event_type(),
                code = error.code(),
                "mail not sent yet, the worker will retry"
            );
        }
    }
}

pub(super) async fn deliver(
    services: &Services,
    user_id: Uuid,
    mail: AccountMail,
) -> Result<(), JobError> {
    let database = |_| JobError::Retry("database_error");
    // Verification is for unverified accounts, recovery for verified ones.
    let email: Option<String> = sqlx::query_scalar(
        "SELECT email FROM users \
         WHERE id = $1 AND deleted_at IS NULL AND (email_verified_at IS NULL) = $2",
    )
    .bind(user_id)
    .bind(mail == AccountMail::Verify)
    .fetch_optional(&services.pool)
    .await
    .map_err(|_| JobError::Retry("database_error"))?;
    let Some(email) = email else {
        return Ok(());
    };
    let ttl = match mail {
        AccountMail::Verify => Duration::hours(VERIFY_TOKEN_TTL_HOURS),
        AccountMail::Reset => Duration::minutes(RESET_TOKEN_TTL_MINUTES),
    };
    let mut tx = services
        .pool
        .begin()
        .await
        .map_err(|_| JobError::Retry("database_error"))?;
    let token = issue_token(&mut tx, user_id, mail.purpose(), ttl)
        .await
        .map_err(database)?;
    tx.commit()
        .await
        .map_err(|_| JobError::Retry("database_error"))?;

    let (subject, body) = match mail {
        AccountMail::Verify => (
            "Verifikasi email KeepSafe",
            format!(
                "Halo,\n\nBuka tautan berikut, lalu masukkan kata sandi yang Anda daftarkan untuk memverifikasi \
                 email Anda di KeepSafe:\n{}\n\n\
                 Tautan ini berlaku 24 jam dan hanya dapat digunakan satu kali.\n\
                 Jika Anda tidak membuat akun, abaikan email ini.\n",
                services.link(&format!("/verify-email?token={token}"))
            ),
        ),
        AccountMail::Reset => (
            "Atur ulang kata sandi KeepSafe",
            format!(
                "Halo,\n\nKami menerima permintaan untuk mengatur ulang kata sandi KeepSafe Anda.\n\
                 Buka tautan berikut:\n{}\n\n\
                 Tautan berlaku 30 menit dan hanya dapat digunakan satu kali. Semua sesi aktif akan diakhiri.\n\
                 Jika Anda tidak meminta ini, abaikan email ini; kata sandi Anda tidak berubah.\n",
                services.link(&format!("/reset-password?token={token}"))
            ),
        ),
    };
    services
        .mailer
        .send(&email, subject, &body)
        .await
        .map_err(|_| JobError::Retry("mail_failed"))
}

const DENIED_LOGINS_PER_HOUR: i64 = 20;

/// Ask for one mail to the operator when something needs a look, at most once a
/// day. Returns whether an alert was raised. Off without `ALERT_EMAIL`.
pub async fn raise_alert(services: &Services) -> Result<bool, AppError> {
    if services.config.alert_email.is_none() {
        return Ok(false);
    }
    let raised = sqlx::query(
        "INSERT INTO outbox_events (aggregate_type, aggregate_id, event_type, payload, max_attempts) \
         SELECT 'alert', gen_random_uuid(), 'mail.alert', to_jsonb(s), 10 FROM ( \
             SELECT (SELECT count(*) FROM outbox_events \
                      WHERE dead_at > now() - interval '1 day' AND event_type <> 'mail.alert') AS failed_jobs, \
                    (SELECT count(*) FROM file_objects \
                      WHERE status = 'failed' AND scan_result = 'object_missing' \
                        AND updated_at > now() - interval '1 day') AS missing_files, \
                    (SELECT count(*) FROM audit_events \
                      WHERE event_type = 'auth.login' AND outcome = 'denied' \
                        AND occurred_at > now() - interval '1 hour') AS denied_logins, \
                    COALESCE((SELECT max(occurred_at) < now() - interval '2 days' FROM audit_events \
                      WHERE event_type = 'backup.stored'), false) AS backup_late \
         ) s \
         WHERE (failed_jobs > 0 OR missing_files > 0 OR denied_logins >= $1 OR backup_late) \
           AND NOT EXISTS (SELECT 1 FROM outbox_events \
                            WHERE event_type = 'mail.alert' AND created_at > now() - interval '1 day')",
    )
    .bind(DENIED_LOGINS_PER_HOUR)
    .execute(&services.pool)
    .await?
    .rows_affected();
    Ok(raised > 0)
}

pub(super) async fn deliver_alert(
    services: &Services,
    counts: &serde_json::Value,
) -> Result<(), JobError> {
    let Some(to) = &services.config.alert_email else {
        return Ok(());
    };
    let backup = if counts["backup_late"] == true {
        "TERLAMBAT lebih dari 2 hari"
    } else {
        "tidak ada keterlambatan yang tercatat"
    };
    let body = format!(
        "Halo,\n\nKeepSafe di {} perlu diperiksa:\n\n\
         - Pekerjaan latar yang gagal (24 jam): {}\n\
         - Berkas yang hilang dari penyimpanan (24 jam): {}\n\
         - Percobaan masuk yang ditolak (1 jam): {}\n\
         - Cadangan basis data: {backup}\n\n\
         Langkah pemeriksaan ada di docs/server.md. Email ini dikirim paling banyak sekali sehari.\n",
        services.config.public_base_url,
        counts["failed_jobs"],
        counts["missing_files"],
        counts["denied_logins"],
    );
    services
        .mailer
        .send(to, "KeepSafe perlu diperiksa", &body)
        .await
        .map_err(|_| JobError::Retry("mail_failed"))
}
