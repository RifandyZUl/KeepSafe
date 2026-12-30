//! User data rights: protected export and account deletion.

use chrono::{DateTime, Utc};
use sqlx::AssertSqlSafe;
use uuid::Uuid;

use crate::audit;
use crate::auth::{AuthContext, reauthenticate};
use crate::context::Services;
use crate::dto::{
    DeleteAccountInput, DeleteAccountResponse, DownloadPayload, ExportRequestView, ReauthInput,
};
use crate::error::AppError;

#[derive(Debug, sqlx::FromRow)]
struct ExportRow {
    id: Uuid,
    status: String,
    size_bytes: Option<i64>,
    expires_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    completed_at: Option<DateTime<Utc>>,
}

impl ExportRow {
    fn into_view(self, now: DateTime<Utc>) -> ExportRequestView {
        let downloadable =
            self.status == "ready" && self.expires_at.is_some_and(|expires_at| expires_at > now);
        ExportRequestView {
            download_url: downloadable
                .then(|| format!("/api/v1/privacy/export/{}/download", self.id)),
            id: self.id,
            status: self.status,
            size_bytes: self.size_bytes,
            expires_at: self.expires_at,
            created_at: self.created_at,
            completed_at: self.completed_at,
        }
    }
}

const EXPORT_COLUMNS: &str = "id, status, size_bytes, expires_at, created_at, completed_at";

/// Re-authenticate and enqueue a protected export. The worker builds the ZIP.
pub async fn request_export(
    services: &Services,
    auth: &AuthContext,
    input: ReauthInput,
    request_id: &str,
) -> Result<ExportRequestView, AppError> {
    services
        .enforce_rate_limit("export:user", &auth.user_id.to_string())
        .await?;
    reauthenticate(services, auth, input.password, "reauth:user").await?;

    let mut tx = services.pool.begin().await?;
    let active: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM export_requests WHERE user_id = $1 AND status IN ('queued', 'processing') \
         ORDER BY created_at DESC LIMIT 1",
    )
    .bind(auth.user_id)
    .fetch_optional(&mut *tx)
    .await?;
    if active.is_some() {
        return Err(AppError::conflict(
            "export_in_progress",
            "Ekspor sebelumnya masih diproses. Tunggu hingga selesai.",
        ));
    }

    let export_id: Uuid = sqlx::query_scalar(
        "INSERT INTO export_requests (user_id, status) VALUES ($1, 'queued') RETURNING id",
    )
    .bind(auth.user_id)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO outbox_events (aggregate_type, aggregate_id, event_type, payload, max_attempts) \
         VALUES ('export_request', $1, 'export.requested', jsonb_build_object('export_id', $1::text), 4)",
    )
    .bind(export_id)
    .execute(&mut *tx)
    .await?;
    let row: ExportRow = sqlx::query_as(AssertSqlSafe(format!(
        "SELECT {EXPORT_COLUMNS} FROM export_requests WHERE id = $1"
    )))
    .bind(export_id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;

    audit::record(
        &services.pool,
        Some(auth.user_id),
        "privacy.export_requested",
        Some("export_request"),
        Some(export_id),
        Some(request_id),
        "success",
    )
    .await;
    Ok(row.into_view(Utc::now()))
}

pub async fn list_exports(
    services: &Services,
    auth: &AuthContext,
) -> Result<Vec<ExportRequestView>, AppError> {
    let rows: Vec<ExportRow> = sqlx::query_as(AssertSqlSafe(format!(
        "SELECT {EXPORT_COLUMNS} FROM export_requests WHERE user_id = $1 \
         ORDER BY created_at DESC LIMIT 20"
    )))
    .bind(auth.user_id)
    .fetch_all(&services.pool)
    .await?;
    let now = Utc::now();
    Ok(rows.into_iter().map(|row| row.into_view(now)).collect())
}

pub async fn get_export(
    services: &Services,
    auth: &AuthContext,
    export_id: Uuid,
) -> Result<ExportRequestView, AppError> {
    let row: Option<ExportRow> = sqlx::query_as(AssertSqlSafe(format!(
        "SELECT {EXPORT_COLUMNS} FROM export_requests WHERE id = $1 AND user_id = $2"
    )))
    .bind(export_id)
    .bind(auth.user_id)
    .fetch_optional(&services.pool)
    .await?;
    row.map(|row| row.into_view(Utc::now()))
        .ok_or_else(AppError::not_found)
}

/// Download an unexpired export through the authenticated API.
pub async fn download_export(
    services: &Services,
    auth: &AuthContext,
    export_id: Uuid,
    request_id: &str,
) -> Result<DownloadPayload, AppError> {
    let row: Option<(String, Option<String>, Option<DateTime<Utc>>)> = sqlx::query_as(
        "SELECT status, object_key, expires_at FROM export_requests WHERE id = $1 AND user_id = $2",
    )
    .bind(export_id)
    .bind(auth.user_id)
    .fetch_optional(&services.pool)
    .await?;
    let Some((status, object_key, expires_at)) = row else {
        return Err(AppError::not_found());
    };
    if status == "expired" || expires_at.is_some_and(|expiry| expiry <= Utc::now()) {
        audit::record(
            &services.pool,
            Some(auth.user_id),
            "privacy.export_downloaded",
            Some("export_request"),
            Some(export_id),
            Some(request_id),
            "denied",
        )
        .await;
        return Err(AppError::gone(
            "export_expired",
            "Tautan ekspor sudah kedaluwarsa. Buat permintaan ekspor baru.",
        ));
    }
    if status != "ready" {
        return Err(AppError::conflict(
            "export_not_ready",
            "Ekspor belum siap diunduh.",
        ));
    }
    let Some(object_key) = object_key else {
        return Err(AppError::not_found());
    };
    let (body, size_bytes) = services.storage.open(&object_key).await.map_err(|_| {
        AppError::unavailable("Paket ekspor sementara tidak dapat diakses. Coba lagi.")
    })?;

    audit::record(
        &services.pool,
        Some(auth.user_id),
        "privacy.export_downloaded",
        Some("export_request"),
        Some(export_id),
        Some(request_id),
        "success",
    )
    .await;
    let filename = format!("keepsafe-export-{}.zip", Utc::now().format("%Y%m%d"));
    Ok(DownloadPayload {
        body,
        size_bytes,
        content_type: "application/zip".to_string(),
        filename: filename.clone(),
        filename_utf8: filename,
    })
}

/// Re-authenticate, anonymize the account immediately, revoke every session,
/// and enqueue physical cleanup. The worker finishes object deletion and marks
/// the deletion request complete.
pub async fn request_delete_account(
    services: &Services,
    auth: &AuthContext,
    input: DeleteAccountInput,
    request_id: &str,
) -> Result<DeleteAccountResponse, AppError> {
    // A mistyped confirmation phrase is a cheap local validation and must not
    // consume the rate-limit budget; password guessing is capped by both the
    // per-user reauth and delete-request limits.
    if input.confirmation.trim() != "HAPUS AKUN" {
        return Err(AppError::validation_one(
            "confirmation",
            "Ketik HAPUS AKUN (huruf kapital) untuk mengonfirmasi.",
        ));
    }
    services
        .enforce_rate_limit("delete:user", &auth.user_id.to_string())
        .await?;
    reauthenticate(services, auth, input.password, "reauth:user").await?;

    let mut tx = services.pool.begin().await?;
    let request_id_row: Uuid = sqlx::query_scalar(
        "INSERT INTO deletion_requests (user_id, scope, status) VALUES ($1, 'account_delete', 'queued') \
         RETURNING id",
    )
    .bind(auth.user_id)
    .fetch_one(&mut *tx)
    .await?;

    let anonymized_email = format!("deleted+{}@deleted.invalid", auth.user_id);
    let disabled_hash = format!("disabled:{}", auth.user_id);
    let updated = sqlx::query(
        "UPDATE users SET deleted_at = now(), email = $2, password_hash = $3, updated_at = now(), \
             totp_secret = NULL, totp_enabled_at = NULL, totp_last_step = NULL \
         WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(auth.user_id)
    .bind(&anonymized_email)
    .bind(&disabled_hash)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(AppError::unauthorized());
    }

    sqlx::query("UPDATE sessions SET revoked_at = now() WHERE user_id = $1 AND revoked_at IS NULL")
        .bind(auth.user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE auth_tokens SET used_at = now() WHERE user_id = $1 AND used_at IS NULL")
        .bind(auth.user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "UPDATE export_requests SET status = 'expired' \
         WHERE user_id = $1 AND status IN ('queued', 'processing', 'ready')",
    )
    .bind(auth.user_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO outbox_events (aggregate_type, aggregate_id, event_type, payload, max_attempts) \
         VALUES ('deletion_request', $1, 'account.delete_requested', \
                 jsonb_build_object('deletion_request_id', $1::text, 'user_id', $2::text), 8)",
    )
    .bind(request_id_row)
    .bind(auth.user_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    audit::record(
        &services.pool,
        Some(auth.user_id),
        "privacy.account_deletion_requested",
        Some("deletion_request"),
        Some(request_id_row),
        Some(request_id),
        "success",
    )
    .await;

    Ok(DeleteAccountResponse {
        request_id: request_id_row,
        status: "queued".to_string(),
        message: "Akun telah dinonaktifkan. Penghapusan metadata dan berkas fisik diproses di latar belakang.".to_string(),
    })
}
