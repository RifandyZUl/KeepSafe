//! Document metadata and secure upload/download lifecycle.
//!
//! Database rows and object-store objects are made consistent through an
//! explicit state machine plus outbox jobs. The API never returns an object key
//! or a direct bucket URL; downloads are always authorized and streamed here.

use bytes::Bytes;
use chrono::{DateTime, Utc};
use keepsafe_domain::ValidationIssue;
use keepsafe_domain::file::{
    DocumentCategory, FileStatus, MAX_FILE_BYTES, ascii_fallback_filename, detect_content_type,
    extension_for, sanitize_filename,
};
use keepsafe_domain::pagination::{decode_cursor, encode_cursor};
use keepsafe_domain::warranty::warranty_status;
use sqlx::{AssertSqlSafe, PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::audit;
use crate::auth::{AuthContext, today_in_timezone};
use crate::context::Services;
use crate::dto::{
    CreateDocumentInput, DocumentDetailView, DocumentStatusView, DocumentView, DownloadPayload,
    LinkedWarrantyView, Page, UpdateDocumentInput,
};
use crate::error::AppError;
use crate::util::{clamp_limit, clean_optional, ensure_room, sha256_bytes};

const IDEMPOTENCY_ENDPOINT: &str = "POST /documents";
const IDEMPOTENCY_TTL_HOURS: i64 = 24;

#[derive(Debug, sqlx::FromRow)]
struct DocumentRow {
    id: Uuid,
    title: String,
    category: String,
    notes: Option<String>,
    item_id: Option<Uuid>,
    item_name: Option<String>,
    file_id: Uuid,
    status: String,
    original_filename: Option<String>,
    content_type: Option<String>,
    size_bytes: Option<i64>,
    sha256: Option<Vec<u8>>,
    scan_result: Option<String>,
    scan_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl DocumentRow {
    fn into_view(self, upload_url: Option<String>) -> DocumentView {
        DocumentView {
            id: self.id,
            title: self.title,
            category: self.category,
            notes: self.notes,
            item_id: self.item_id,
            item_name: self.item_name,
            file_id: self.file_id,
            status: self.status,
            original_filename: self.original_filename,
            content_type: self.content_type,
            size_bytes: self.size_bytes,
            sha256_hex: self.sha256.map(hex::encode),
            scan_result: self.scan_result,
            scan_at: self.scan_at,
            created_at: self.created_at,
            updated_at: self.updated_at,
            upload_url,
        }
    }
}

const DOCUMENT_SELECT: &str = "\
SELECT d.id, d.title, d.category, d.notes, d.item_id, i.name AS item_name, d.file_id, \
       f.status, f.original_filename_sanitized AS original_filename, \
       f.content_type_verified AS content_type, f.size_bytes, f.sha256, f.scan_result, \
       f.scan_at, d.created_at, d.updated_at \
FROM documents d \
JOIN file_objects f ON f.id = d.file_id AND f.owner_user_id = d.owner_user_id \
LEFT JOIN items i ON i.id = d.item_id AND i.owner_user_id = d.owner_user_id AND i.deleted_at IS NULL";

fn validate_title(value: &str) -> Result<String, ValidationIssue> {
    let trimmed = value.trim();
    let length = trimmed.chars().count();
    if !(1..=160).contains(&length) {
        return Err(ValidationIssue::new(
            "title",
            "Judul dokumen wajib diisi, 1–160 karakter.",
        ));
    }
    Ok(trimmed.to_string())
}

fn validate_category(value: &str) -> Result<DocumentCategory, ValidationIssue> {
    DocumentCategory::parse(value.trim()).ok_or_else(|| {
        ValidationIssue::new(
            "category",
            "Kategori harus salah satu dari: receipt, warranty_card, manual, other_safe.",
        )
    })
}

fn validate_notes(value: Option<String>) -> Result<Option<String>, ValidationIssue> {
    let cleaned = clean_optional(value);
    if cleaned
        .as_ref()
        .is_some_and(|text| text.chars().count() > 2000)
    {
        return Err(ValidationIssue::new(
            "notes",
            "Catatan maksimal 2.000 karakter.",
        ));
    }
    Ok(cleaned)
}

fn upload_url(document_id: Uuid) -> String {
    format!("/api/v1/documents/{document_id}/content")
}

async fn fetch_document_tx(
    tx: &mut Transaction<'_, Postgres>,
    owner_user_id: Uuid,
    document_id: Uuid,
) -> Result<Option<DocumentRow>, AppError> {
    let sql = format!(
        "{DOCUMENT_SELECT} WHERE d.id = $1 AND d.owner_user_id = $2 \
           AND d.deleted_at IS NULL AND f.deleted_at IS NULL"
    );
    let row: Option<DocumentRow> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(document_id)
        .bind(owner_user_id)
        .fetch_optional(&mut **tx)
        .await?;
    Ok(row)
}

async fn fetch_document(
    pool: &PgPool,
    owner_user_id: Uuid,
    document_id: Uuid,
) -> Result<Option<DocumentRow>, AppError> {
    let sql = format!(
        "{DOCUMENT_SELECT} WHERE d.id = $1 AND d.owner_user_id = $2 \
           AND d.deleted_at IS NULL AND f.deleted_at IS NULL"
    );
    let row: Option<DocumentRow> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(document_id)
        .bind(owner_user_id)
        .fetch_optional(pool)
        .await?;
    Ok(row)
}

// Each argument maps 1:1 to a query parameter of `GET /documents`.
#[allow(clippy::too_many_arguments)]
pub async fn list_documents(
    services: &Services,
    owner_user_id: Uuid,
    search: Option<String>,
    category: Option<String>,
    status: Option<String>,
    item_id: Option<Uuid>,
    cursor: Option<String>,
    limit: Option<i64>,
) -> Result<Page<DocumentView>, AppError> {
    let limit = clamp_limit(limit);
    let search = clean_optional(search).map(|value| {
        value
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
    });
    let category = match category.as_deref().filter(|value| !value.is_empty()) {
        Some(raw) => Some(
            validate_category(raw)
                .map_err(|issue| AppError::validation(vec![issue]))?
                .as_str()
                .to_string(),
        ),
        None => None,
    };
    let status = match status.as_deref().filter(|value| !value.is_empty()) {
        Some(raw) => Some(
            FileStatus::parse(raw)
                .ok_or_else(|| AppError::validation_one("status", "Status dokumen tidak dikenal."))?
                .as_str()
                .to_string(),
        ),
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

    let sql = format!(
        "{DOCUMENT_SELECT} \
         WHERE d.owner_user_id = $1 AND d.deleted_at IS NULL AND f.deleted_at IS NULL \
           AND ($2::text IS NULL OR d.title ILIKE ('%' || $2 || '%') ESCAPE '\\' \
                OR COALESCE(i.name, '') ILIKE ('%' || $2 || '%') ESCAPE '\\') \
           AND ($3::text IS NULL OR d.category = $3) \
           AND ($4::text IS NULL OR f.status = $4) \
           AND ($5::uuid IS NULL OR d.item_id = $5) \
           AND ($6::timestamptz IS NULL OR (d.created_at, d.id) < ($6, $7)) \
         ORDER BY d.created_at DESC, d.id DESC LIMIT $8"
    );
    let mut rows: Vec<DocumentRow> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(owner_user_id)
        .bind(search)
        .bind(category)
        .bind(status)
        .bind(item_id)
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
        items: rows.into_iter().map(|row| row.into_view(None)).collect(),
        next_cursor,
    })
}

/// Reserve document metadata and a pending file object.
///
/// Requires `Idempotency-Key`. Replaying the same key with the same normalized
/// payload returns the original document; reusing a key with a different body
/// returns 409. A transaction-scoped advisory lock serializes concurrent
/// requests with the same key.
pub async fn begin_upload(
    services: &Services,
    owner_user_id: Uuid,
    input: CreateDocumentInput,
    idempotency_key: Option<&str>,
    request_id: &str,
) -> Result<DocumentView, AppError> {
    let key = idempotency_key.unwrap_or("").trim();
    if !(8..=128).contains(&key.len()) {
        return Err(AppError::validation_one(
            "idempotency_key",
            "Header Idempotency-Key wajib diisi (8–128 karakter).",
        ));
    }

    let mut issues = Vec::new();
    let title = validate_title(&input.title)
        .map_err(|issue| issues.push(issue))
        .ok();
    let category = validate_category(&input.category)
        .map_err(|issue| issues.push(issue))
        .ok();
    let notes = validate_notes(input.notes)
        .map_err(|issue| issues.push(issue))
        .ok();
    if !issues.is_empty() {
        return Err(AppError::validation(issues));
    }
    let title = title.expect("validated");
    let category = category.expect("validated");
    let notes = notes.expect("validated");

    let canonical = serde_json::json!({
        "title": title,
        "category": category.as_str(),
        "notes": notes,
        "item_id": input.item_id,
    });
    let request_hash = sha256_bytes(canonical.to_string().as_bytes());

    let mut tx = services.pool.begin().await?;
    // Serialize requests sharing the same (user, endpoint, key).
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!("idem:{owner_user_id}:{IDEMPOTENCY_ENDPOINT}:{key}"))
        .execute(&mut *tx)
        .await?;

    let existing: Option<(Vec<u8>, Option<Uuid>)> = sqlx::query_as(
        "SELECT request_hash, resource_id FROM idempotency_keys \
         WHERE user_id = $1 AND endpoint = $2 AND key = $3 AND expires_at > now()",
    )
    .bind(owner_user_id)
    .bind(IDEMPOTENCY_ENDPOINT)
    .bind(key)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((stored_hash, resource_id)) = existing {
        if stored_hash != request_hash {
            return Err(AppError::conflict(
                "idempotency_conflict",
                "Idempotency-Key sudah dipakai untuk permintaan yang berbeda.",
            ));
        }
        let document_id = resource_id.ok_or_else(|| {
            AppError::conflict(
                "idempotency_conflict",
                "Permintaan dengan kunci ini masih diproses.",
            )
        })?;
        let row = fetch_document_tx(&mut tx, owner_user_id, document_id)
            .await?
            .ok_or_else(|| {
                AppError::conflict(
                    "idempotency_conflict",
                    "Dokumen untuk kunci ini sudah tidak tersedia.",
                )
            })?;
        tx.commit().await?;
        return Ok(row.into_view(Some(upload_url(document_id))));
    }

    // Expired keys are simply replaced.
    sqlx::query(
        "DELETE FROM idempotency_keys WHERE user_id = $1 AND endpoint = $2 AND key = $3 AND expires_at <= now()",
    )
    .bind(owner_user_id)
    .bind(IDEMPOTENCY_ENDPOINT)
    .bind(key)
    .execute(&mut *tx)
    .await?;

    if let Some(item_id) = input.item_id {
        let item_ok: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM items WHERE id = $1 AND owner_user_id = $2 AND deleted_at IS NULL)",
        )
        .bind(item_id)
        .bind(owner_user_id)
        .fetch_one(&mut *tx)
        .await?;
        if !item_ok {
            return Err(AppError::not_found());
        }
    }

    ensure_room(
        &mut *tx,
        "SELECT count(*) FROM documents WHERE owner_user_id = $1",
        owner_user_id,
    )
    .await?;
    let file_id = Uuid::new_v4();
    let object_key = format!("clean/{file_id}");
    let quarantine_key = format!("quarantine/{file_id}");
    sqlx::query(
        "INSERT INTO file_objects (id, owner_user_id, object_key, quarantine_key, status) \
         VALUES ($1, $2, $3, $4, 'pending_upload')",
    )
    .bind(file_id)
    .bind(owner_user_id)
    .bind(&object_key)
    .bind(&quarantine_key)
    .execute(&mut *tx)
    .await?;

    let document_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO documents (id, owner_user_id, title, category, notes, item_id, file_id) \
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(document_id)
    .bind(owner_user_id)
    .bind(&title)
    .bind(category.as_str())
    .bind(&notes)
    .bind(input.item_id)
    .bind(file_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO idempotency_keys \
             (user_id, endpoint, key, request_hash, resource_id, response_status, expires_at) \
         VALUES ($1, $2, $3, $4, $5, 202, now() + make_interval(hours => $6::int))",
    )
    .bind(owner_user_id)
    .bind(IDEMPOTENCY_ENDPOINT)
    .bind(key)
    .bind(&request_hash)
    .bind(document_id)
    .bind(IDEMPOTENCY_TTL_HOURS as i32)
    .execute(&mut *tx)
    .await?;

    let row = fetch_document_tx(&mut tx, owner_user_id, document_id)
        .await?
        .ok_or_else(AppError::not_found)?;
    tx.commit().await?;

    audit::record(
        &services.pool,
        Some(owner_user_id),
        "document.created",
        Some("document"),
        Some(document_id),
        Some(request_id),
        "success",
    )
    .await;
    Ok(row.into_view(Some(upload_url(document_id))))
}

pub async fn get_document(
    services: &Services,
    owner_user_id: Uuid,
    timezone: &str,
    document_id: Uuid,
) -> Result<DocumentDetailView, AppError> {
    let today = today_in_timezone(&services.pool, timezone).await?;
    let row = fetch_document(&services.pool, owner_user_id, document_id)
        .await?
        .ok_or_else(AppError::not_found)?;
    let linked: Vec<(Uuid, Option<String>, Option<chrono::NaiveDate>)> = sqlx::query_as(
        "SELECT w.id, w.provider, w.end_date FROM warranty_documents wd \
         JOIN warranties w ON w.id = wd.warranty_id AND w.owner_user_id = wd.owner_user_id \
         WHERE wd.document_id = $1 AND wd.owner_user_id = $2 AND w.deleted_at IS NULL \
         ORDER BY w.end_date ASC NULLS LAST, w.created_at DESC",
    )
    .bind(document_id)
    .bind(owner_user_id)
    .fetch_all(&services.pool)
    .await?;
    let linked_warranties = linked
        .into_iter()
        .map(|(id, provider, end_date)| LinkedWarrantyView {
            id,
            provider,
            end_date,
            status: warranty_status(None, end_date, today),
        })
        .collect();
    Ok(DocumentDetailView {
        document: row.into_view(None),
        linked_warranties,
    })
}

pub async fn get_document_status(
    services: &Services,
    owner_user_id: Uuid,
    document_id: Uuid,
) -> Result<DocumentStatusView, AppError> {
    let row: Option<(Uuid, String, Option<String>, DateTime<Utc>)> = sqlx::query_as(
        "SELECT d.id, f.status, f.scan_result, f.updated_at \
         FROM documents d JOIN file_objects f ON f.id = d.file_id AND f.owner_user_id = d.owner_user_id \
         WHERE d.id = $1 AND d.owner_user_id = $2 AND d.deleted_at IS NULL AND f.deleted_at IS NULL",
    )
    .bind(document_id)
    .bind(owner_user_id)
    .fetch_optional(&services.pool)
    .await?;
    row.map(|(id, status, scan_result, updated_at)| DocumentStatusView {
        id,
        status,
        scan_result,
        updated_at,
    })
    .ok_or_else(AppError::not_found)
}

pub async fn update_document(
    services: &Services,
    owner_user_id: Uuid,
    document_id: Uuid,
    input: UpdateDocumentInput,
    request_id: &str,
) -> Result<DocumentView, AppError> {
    if input.title.is_none()
        && input.category.is_none()
        && input.notes.is_none()
        && input.item_id.is_none()
    {
        return Err(AppError::validation_one(
            "body",
            "Tidak ada perubahan yang dikirim.",
        ));
    }
    let mut tx = services.pool.begin().await?;
    let current: Option<(String, String, Option<String>, Option<Uuid>)> = sqlx::query_as(
        "SELECT title, category, notes, item_id FROM documents \
         WHERE id = $1 AND owner_user_id = $2 AND deleted_at IS NULL FOR UPDATE",
    )
    .bind(document_id)
    .bind(owner_user_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((cur_title, cur_category, cur_notes, cur_item)) = current else {
        return Err(AppError::not_found());
    };

    let mut issues = Vec::new();
    let title = match input.title {
        Some(value) => validate_title(&value)
            .map_err(|issue| issues.push(issue))
            .ok(),
        None => Some(cur_title),
    };
    let category = match input.category {
        Some(value) => validate_category(&value)
            .map_err(|issue| issues.push(issue))
            .ok(),
        None => DocumentCategory::parse(&cur_category),
    };
    let notes: Option<Option<String>> = match input.notes {
        Some(value) => Some(
            validate_notes(value)
                .map_err(|issue| issues.push(issue))
                .ok()
                .flatten(),
        ),
        None => Some(cur_notes),
    };
    let item_id = input.item_id.unwrap_or(cur_item);
    if let Some(item_id) = item_id {
        let item_ok: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM items WHERE id = $1 AND owner_user_id = $2 AND deleted_at IS NULL)",
        )
        .bind(item_id)
        .bind(owner_user_id)
        .fetch_one(&mut *tx)
        .await?;
        if !item_ok {
            return Err(AppError::not_found());
        }
    }
    if !issues.is_empty() {
        return Err(AppError::validation(issues));
    }

    sqlx::query(
        "UPDATE documents SET title = $3, category = $4, notes = $5, item_id = $6, updated_at = now() \
         WHERE id = $1 AND owner_user_id = $2 AND deleted_at IS NULL",
    )
    .bind(document_id)
    .bind(owner_user_id)
    .bind(title.unwrap_or_default())
    .bind(category.map(DocumentCategory::as_str))
    .bind(notes.flatten())
    .bind(item_id)
    .execute(&mut *tx)
    .await?;
    let row = fetch_document_tx(&mut tx, owner_user_id, document_id)
        .await?
        .ok_or_else(AppError::not_found)?;
    tx.commit().await?;

    audit::record(
        &services.pool,
        Some(owner_user_id),
        "document.updated",
        Some("document"),
        Some(document_id),
        Some(request_id),
        "success",
    )
    .await;
    Ok(row.into_view(None))
}

/// Soft-delete metadata immediately and enqueue idempotent physical cleanup.
pub async fn delete_document(
    services: &Services,
    owner_user_id: Uuid,
    document_id: Uuid,
    request_id: &str,
) -> Result<(), AppError> {
    let mut tx = services.pool.begin().await?;
    let file_id: Option<Uuid> = sqlx::query_scalar(
        "UPDATE documents SET deleted_at = now(), updated_at = now() \
         WHERE id = $1 AND owner_user_id = $2 AND deleted_at IS NULL RETURNING file_id",
    )
    .bind(document_id)
    .bind(owner_user_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(file_id) = file_id else {
        return Err(AppError::not_found());
    };

    let marked: Option<Uuid> = sqlx::query_scalar(
        "UPDATE file_objects SET status = 'deleting', deleted_at = now(), updated_at = now() \
         WHERE id = $1 AND owner_user_id = $2 AND status <> 'deleted' RETURNING id",
    )
    .bind(file_id)
    .bind(owner_user_id)
    .fetch_optional(&mut *tx)
    .await?;
    if marked.is_some() {
        sqlx::query(
            "INSERT INTO outbox_events (aggregate_type, aggregate_id, event_type, payload, max_attempts) \
             VALUES ('file_object', $1, 'file.delete_requested', jsonb_build_object('file_id', $1::text), 8)",
        )
        .bind(file_id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    audit::record(
        &services.pool,
        Some(owner_user_id),
        "document.deleted",
        Some("document"),
        Some(document_id),
        Some(request_id),
        "success",
    )
    .await;
    Ok(())
}

fn filename_with_extension(raw: &str, content_type: &str) -> String {
    let sanitized = sanitize_filename(raw);
    let extension = extension_for(content_type);
    let lower = sanitized.to_lowercase();
    let has_expected = match content_type {
        keepsafe_domain::file::PDF_CONTENT_TYPE => lower.ends_with(".pdf"),
        keepsafe_domain::file::JPEG_CONTENT_TYPE => {
            lower.ends_with(".jpg") || lower.ends_with(".jpeg")
        }
        keepsafe_domain::file::PNG_CONTENT_TYPE => lower.ends_with(".png"),
        _ => false,
    };
    if has_expected {
        sanitized
    } else {
        let mut base = sanitized;
        if base.eq_ignore_ascii_case("dokumen") {
            return format!("dokumen.{extension}");
        }
        // Replace a conflicting extension rather than appending a second one.
        if let Some((stem, ext)) = base.rsplit_once('.')
            && !stem.is_empty()
            && ext.len() <= 5
            && ext.chars().all(|c| c.is_ascii_alphanumeric())
        {
            base = stem.to_string();
        }
        format!("{base}.{extension}")
    }
}

/// Per-account storage quota (active files only).
async fn ensure_quota_tx(
    services: &Services,
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    file_id: Uuid,
    new_bytes: u64,
) -> Result<(), AppError> {
    let used: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(size_bytes), 0)::bigint FROM file_objects \
         WHERE owner_user_id = $1 AND id <> $2 AND deleted_at IS NULL \
           AND status IN ('scanning', 'available')",
    )
    .bind(user_id)
    .bind(file_id)
    .fetch_one(&mut **tx)
    .await?;
    if (used as u64).saturating_add(new_bytes) > services.config.storage_quota_bytes {
        return Err(AppError::new(
            crate::error::ErrorKind::PayloadTooLarge,
            "storage_quota_exceeded",
            "Kuota penyimpanan akun tidak cukup untuk berkas ini.",
        ));
    }
    Ok(())
}

fn ensure_uploadable(status: &str) -> Result<(), AppError> {
    if matches!(status, "pending_upload" | "failed") {
        return Ok(());
    }
    Err(AppError::conflict(
        "invalid_state",
        "Berkas untuk dokumen ini tidak dapat diunggah pada status saat ini.",
    ))
}

/// Refuse an upload before its body is read into memory. `upload_content`
/// checks the document again under a row lock.
pub async fn authorize_upload(
    services: &Services,
    auth: &AuthContext,
    document_id: Uuid,
) -> Result<(), AppError> {
    services
        .enforce_rate_limit("upload:user", &auth.user_id.to_string())
        .await?;
    let status: Option<String> = sqlx::query_scalar(
        "SELECT f.status \
         FROM documents d JOIN file_objects f ON f.id = d.file_id AND f.owner_user_id = d.owner_user_id \
         WHERE d.id = $1 AND d.owner_user_id = $2 AND d.deleted_at IS NULL AND f.deleted_at IS NULL",
    )
    .bind(document_id)
    .bind(auth.user_id)
    .fetch_optional(&services.pool)
    .await?;
    ensure_uploadable(&status.ok_or_else(AppError::not_found)?)
}

/// Accept the raw bytes of a previously reserved document. Call
/// `authorize_upload` first.
///
/// The body size is enforced by the HTTP layer while reading; this function
/// re-checks it against configuration and the database limit. Content type is
/// derived from bytes only. A valid file moves to `scanning` and a scan outbox
/// event is committed atomically with that state change.
pub async fn upload_content(
    services: &Services,
    auth: &AuthContext,
    document_id: Uuid,
    raw_filename: Option<String>,
    bytes: Bytes,
    request_id: &str,
) -> Result<DocumentStatusView, AppError> {
    let max_bytes = services.config.upload_max_bytes.min(MAX_FILE_BYTES);
    if bytes.is_empty() {
        return Err(AppError::bad_request("Berkas kosong tidak dapat diunggah."));
    }
    if bytes.len() as u64 > max_bytes {
        return Err(AppError::payload_too_large(format!(
            "Ukuran berkas melebihi batas {} MiB.",
            max_bytes / 1024 / 1024
        )));
    }

    let mut tx = services.pool.begin().await?;
    let row: Option<(Uuid, String, String)> = sqlx::query_as(
        "SELECT f.id, f.status, f.quarantine_key \
         FROM documents d JOIN file_objects f ON f.id = d.file_id AND f.owner_user_id = d.owner_user_id \
         WHERE d.id = $1 AND d.owner_user_id = $2 AND d.deleted_at IS NULL AND f.deleted_at IS NULL \
         FOR UPDATE OF f",
    )
    .bind(document_id)
    .bind(auth.user_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((file_id, status, quarantine_key)) = row else {
        return Err(AppError::not_found());
    };
    ensure_uploadable(&status)?;

    let Some(content_type) = detect_content_type(&bytes) else {
        sqlx::query(
            "UPDATE file_objects SET status = 'rejected', scan_result = 'content_type_unsupported', \
                 scan_at = now(), updated_at = now() WHERE id = $1",
        )
        .bind(file_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        audit::record(
            &services.pool,
            Some(auth.user_id),
            "document.upload_rejected",
            Some("document"),
            Some(document_id),
            Some(request_id),
            "denied",
        )
        .await;
        return Err(AppError::unsupported_media_type(
            "Hanya PDF, JPEG, atau PNG dengan tanda tangan berkas yang valid yang diterima.",
        ));
    };

    // Refuse early, before the file is stored.
    ensure_quota_tx(services, &mut tx, auth.user_id, file_id, bytes.len() as u64).await?;

    let filename = match raw_filename {
        Some(raw) if !raw.trim().is_empty() => filename_with_extension(&raw, content_type),
        _ => format!("dokumen.{}", extension_for(content_type)),
    };
    let size_bytes = bytes.len() as i64;
    let digest = sha256_bytes(&bytes);

    if let Err(error) = services
        .storage
        .put(&quarantine_key, bytes.clone(), content_type)
        .await
    {
        tracing::error!(error = %error, "failed to store quarantine object");
        return Err(AppError::unavailable(
            "Penyimpanan berkas sedang tidak tersedia. Coba lagi.",
        ));
    }

    // Decide again with the account locked: parallel uploads could all have passed
    // the first check. Locking only now keeps the slow storage write outside.
    sqlx::query("SELECT 1 FROM users WHERE id = $1 FOR NO KEY UPDATE")
        .bind(auth.user_id)
        .execute(&mut *tx)
        .await?;
    if let Err(error) =
        ensure_quota_tx(services, &mut tx, auth.user_id, file_id, bytes.len() as u64).await
    {
        let _ = services.storage.delete(&quarantine_key).await;
        return Err(error);
    }

    let updated: Option<DateTime<Utc>> = sqlx::query_scalar(
        "UPDATE file_objects SET status = 'scanning', original_filename_sanitized = $2, \
             content_type_verified = $3, sha256 = $4, size_bytes = $5, scan_result = NULL, \
             scan_at = NULL, updated_at = now() \
         WHERE id = $1 AND status IN ('pending_upload', 'failed') RETURNING updated_at",
    )
    .bind(file_id)
    .bind(&filename)
    .bind(content_type)
    .bind(&digest)
    .bind(size_bytes)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(updated_at) = updated else {
        return Err(AppError::conflict(
            "invalid_state",
            "Status berkas berubah saat unggahan diproses. Muat ulang halaman.",
        ));
    };
    sqlx::query(
        "INSERT INTO outbox_events (aggregate_type, aggregate_id, event_type, payload, max_attempts) \
         VALUES ('file_object', $1, 'scan.requested', \
                 jsonb_build_object('file_id', $1::text, 'owner_user_id', $2::text), 5)",
    )
    .bind(file_id)
    .bind(auth.user_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    audit::record(
        &services.pool,
        Some(auth.user_id),
        "document.upload_started",
        Some("document"),
        Some(document_id),
        Some(request_id),
        "success",
    )
    .await;
    Ok(DocumentStatusView {
        id: document_id,
        status: FileStatus::Scanning.as_str().to_string(),
        scan_result: None,
        updated_at,
    })
}

/// Authorize and fetch file bytes for owner download.
type DownloadRow = (String, String, Option<String>, Option<String>, Option<i64>);

pub async fn download_document(
    services: &Services,
    owner_user_id: Uuid,
    document_id: Uuid,
    request_id: &str,
) -> Result<DownloadPayload, AppError> {
    let row: Option<DownloadRow> = sqlx::query_as(
        "SELECT f.status, f.object_key, f.content_type_verified, \
                f.original_filename_sanitized, f.size_bytes \
         FROM documents d JOIN file_objects f ON f.id = d.file_id AND f.owner_user_id = d.owner_user_id \
         WHERE d.id = $1 AND d.owner_user_id = $2 AND d.deleted_at IS NULL AND f.deleted_at IS NULL",
    )
    .bind(document_id)
    .bind(owner_user_id)
    .fetch_optional(&services.pool)
    .await?;
    let Some((status, object_key, content_type, filename, size_bytes)) = row else {
        return Err(AppError::not_found());
    };
    if status != FileStatus::Available.as_str() {
        audit::record(
            &services.pool,
            Some(owner_user_id),
            "document.downloaded",
            Some("document"),
            Some(document_id),
            Some(request_id),
            "denied",
        )
        .await;
        return Err(AppError::conflict(
            "file_not_available",
            "Berkas belum tersedia atau tidak lolos pemeriksaan keamanan.",
        ));
    }
    let content_type = content_type.unwrap_or_else(|| "application/octet-stream".to_string());
    let (body, object_size) = match services.storage.open(&object_key).await {
        Ok(object) => object,
        Err(error) => {
            tracing::error!(error = %error, document_id = %document_id, "available file object could not be read");
            return Err(AppError::unavailable(
                "Berkas sementara tidak dapat diakses. Coba lagi.",
            ));
        }
    };
    if let Some(expected) = size_bytes
        && object_size as i64 != expected
    {
        tracing::error!(document_id = %document_id, "file object size mismatch");
        return Err(AppError::unavailable(
            "Berkas sementara tidak dapat diakses. Coba lagi.",
        ));
    }
    audit::record(
        &services.pool,
        Some(owner_user_id),
        "document.downloaded",
        Some("document"),
        Some(document_id),
        Some(request_id),
        "success",
    )
    .await;

    let filename = filename.unwrap_or_else(|| format!("dokumen.{}", extension_for(&content_type)));
    Ok(DownloadPayload {
        body,
        size_bytes: object_size,
        content_type: content_type.clone(),
        filename: ascii_fallback_filename(&filename, &content_type),
        filename_utf8: filename,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use keepsafe_domain::file::{JPEG_CONTENT_TYPE, PDF_CONTENT_TYPE, PNG_CONTENT_TYPE};

    #[test]
    fn filename_extension_is_aligned_with_verified_type() {
        assert_eq!(
            filename_with_extension("Nota Laptop.pdf", PDF_CONTENT_TYPE),
            "Nota Laptop.pdf"
        );
        assert_eq!(
            filename_with_extension("nota.exe", PDF_CONTENT_TYPE),
            "nota.pdf"
        );
        assert_eq!(
            filename_with_extension("foto", JPEG_CONTENT_TYPE),
            "foto.jpg"
        );
        assert_eq!(
            filename_with_extension("scan.JPEG", JPEG_CONTENT_TYPE),
            "scan.JPEG"
        );
        assert_eq!(
            filename_with_extension("../../x", PNG_CONTENT_TYPE),
            "x.png"
        );
        assert_eq!(
            filename_with_extension("dokumen", PNG_CONTENT_TYPE),
            "dokumen.png"
        );
    }
}
