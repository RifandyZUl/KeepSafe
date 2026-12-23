//! Protected data export (ZIP).

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use keepsafe_domain::file::{FileStatus, ascii_fallback_filename};
use serde_json::json;
use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::{EXPORT_OBJECT_PREFIX, JobError};
use crate::audit;
use crate::context::Services;

type ReminderRow = (
    Uuid,
    Uuid,
    i32,
    chrono::NaiveDate,
    String,
    Option<DateTime<Utc>>,
    Option<DateTime<Utc>>,
    Option<DateTime<Utc>>,
);

#[derive(Debug, sqlx::FromRow)]
struct ExportItemRow {
    id: Uuid,
    name: String,
    description: Option<String>,
    purchased_on: Option<chrono::NaiveDate>,
    price: Option<rust_decimal::Decimal>,
    currency: String,
    merchant: Option<String>,
    created_at: DateTime<Utc>,
}

#[derive(Debug, sqlx::FromRow)]
struct ExportDocRow {
    id: Uuid,
    title: String,
    category: String,
    notes: Option<String>,
    item_id: Option<Uuid>,
    status: String,
    original_filename: Option<String>,
    content_type: Option<String>,
    size_bytes: Option<i64>,
    sha256: Option<Vec<u8>>,
    object_key: String,
    created_at: DateTime<Utc>,
}

#[derive(Debug, sqlx::FromRow)]
struct ExportWarrantyRow {
    id: Uuid,
    item_id: Uuid,
    provider: Option<String>,
    start_date: Option<chrono::NaiveDate>,
    end_date: Option<chrono::NaiveDate>,
    terms: Option<String>,
    document_ids: Vec<Uuid>,
    created_at: DateTime<Utc>,
}

/// The ZIP is built on disk because it can be as large as the storage quota. The
/// fixed name lets a retry overwrite what a killed attempt left behind.
pub(super) fn export_temp_path(export_id: Uuid) -> PathBuf {
    std::env::temp_dir().join(format!("keepsafe-export-{export_id}.zip"))
}

pub(super) async fn handle_export(services: &Services, export_id: Uuid) -> Result<(), JobError> {
    let row: Option<(String, Uuid, String, String, DateTime<Utc>)> = sqlx::query_as(
        "SELECT e.status, e.user_id, u.email, u.timezone, u.created_at \
         FROM export_requests e JOIN users u ON u.id = e.user_id WHERE e.id = $1",
    )
    .bind(export_id)
    .fetch_optional(&services.pool)
    .await
    .map_err(|_| JobError::Retry("database_unavailable"))?;
    let Some((status, user_id, email, timezone, user_created_at)) = row else {
        return Ok(());
    };
    if status == "ready" || status == "expired" {
        return Ok(());
    }
    sqlx::query("UPDATE export_requests SET status = 'processing' WHERE id = $1 AND status IN ('queued', 'processing', 'failed')")
        .bind(export_id)
        .execute(&services.pool)
        .await
        .map_err(|_| JobError::Retry("database_unavailable"))?;

    let zip_path = export_temp_path(export_id);
    let object_key = format!("{EXPORT_OBJECT_PREFIX}{export_id}.zip");
    let stored = async {
        let size_bytes = build_export_zip(
            services,
            &zip_path,
            user_id,
            &email,
            &timezone,
            user_created_at,
        )
        .await?;
        services
            .storage
            .put_file(&object_key, &zip_path, "application/zip")
            .await
            .map_err(|_| JobError::Retry("storage_unavailable"))?;
        Ok(size_bytes)
    }
    .await;
    let _ = std::fs::remove_file(&zip_path);
    let size_bytes: i64 = stored?;

    let ttl_hours = services.config.export_ttl_hours as i32;
    let updated = sqlx::query(
        "UPDATE export_requests SET status = 'ready', object_key = $2, size_bytes = $3, \
             expires_at = now() + make_interval(hours => $4::int), completed_at = now(), error_code = NULL \
         WHERE id = $1 AND status IN ('processing', 'queued', 'failed')",
    )
    .bind(export_id)
    .bind(&object_key)
    .bind(size_bytes)
    .bind(ttl_hours)
    .execute(&services.pool)
    .await
    .map_err(|_| JobError::Retry("database_unavailable"))?;
    if updated.rows_affected() == 1 {
        audit::record(
            &services.pool,
            Some(user_id),
            "privacy.export_ready",
            Some("export_request"),
            Some(export_id),
            None,
            "success",
        )
        .await;
    }
    Ok(())
}

fn zip_err(_: zip::result::ZipError) -> JobError {
    JobError::Permanent("export_archive_failed")
}

async fn build_export_zip(
    services: &Services,
    zip_path: &Path,
    user_id: Uuid,
    email: &str,
    timezone: &str,
    user_created_at: DateTime<Utc>,
) -> Result<i64, JobError> {
    let db = || JobError::Retry("database_unavailable");
    let items: Vec<ExportItemRow> = sqlx::query_as(
        "SELECT id, name, description, purchased_on, price, currency, merchant, created_at \
         FROM items WHERE owner_user_id = $1 AND deleted_at IS NULL ORDER BY created_at, id",
    )
    .bind(user_id)
    .fetch_all(&services.pool)
    .await
    .map_err(|_| db())?;

    let documents: Vec<ExportDocRow> = sqlx::query_as(
        "SELECT d.id, d.title, d.category, d.notes, d.item_id, f.status, \
                f.original_filename_sanitized AS original_filename, f.content_type_verified AS content_type, \
                f.size_bytes, f.sha256, f.object_key, d.created_at \
         FROM documents d JOIN file_objects f ON f.id = d.file_id AND f.owner_user_id = d.owner_user_id \
         WHERE d.owner_user_id = $1 AND d.deleted_at IS NULL AND f.deleted_at IS NULL \
         ORDER BY d.created_at, d.id",
    )
    .bind(user_id)
    .fetch_all(&services.pool)
    .await
    .map_err(|_| db())?;

    let warranties: Vec<ExportWarrantyRow> = sqlx::query_as(
        "SELECT w.id, w.item_id, w.provider, w.start_date, w.end_date, w.terms, \
                COALESCE((SELECT array_agg(wd.document_id ORDER BY wd.document_id) FROM warranty_documents wd \
                          WHERE wd.warranty_id = w.id), '{}'::uuid[]) AS document_ids, w.created_at \
         FROM warranties w \
         JOIN items i ON i.id = w.item_id AND i.owner_user_id = w.owner_user_id AND i.deleted_at IS NULL \
         WHERE w.owner_user_id = $1 AND w.deleted_at IS NULL ORDER BY w.created_at, w.id",
    )
    .bind(user_id)
    .fetch_all(&services.pool)
    .await
    .map_err(|_| db())?;

    let reminders: Vec<ReminderRow> =
        sqlx::query_as(
            "SELECT id, warranty_id, offset_days, scheduled_for, status, delivered_at, read_at, cancelled_at \
             FROM reminders WHERE owner_user_id = $1 ORDER BY scheduled_for, id",
        )
        .bind(user_id)
        .fetch_all(&services.pool)
        .await
        .map_err(|_| db())?;

    let metadata = json!({
        "exported_at": Utc::now(),
        "account": { "email": email, "timezone": timezone, "created_at": user_created_at },
        "items": items.iter().map(|item| json!({
            "id": item.id, "name": item.name, "description": item.description,
            "purchased_on": item.purchased_on,
            "price": item.price.map(|p| format!("{p:.2}")),
            "currency": item.currency, "merchant": item.merchant, "created_at": item.created_at,
        })).collect::<Vec<_>>(),
        "documents": documents.iter().map(|doc| json!({
            "id": doc.id, "title": doc.title, "category": doc.category, "notes": doc.notes,
            "item_id": doc.item_id, "file_status": doc.status, "file_included": doc.status == "available",
            "original_filename": doc.original_filename, "content_type": doc.content_type,
            "size_bytes": doc.size_bytes, "sha256_hex": doc.sha256.as_ref().map(hex::encode),
            "created_at": doc.created_at,
        })).collect::<Vec<_>>(),
        "warranties": warranties.iter().map(|w| json!({
            "id": w.id, "item_id": w.item_id, "provider": w.provider,
            "start_date": w.start_date, "end_date": w.end_date, "terms": w.terms,
            "document_ids": w.document_ids, "created_at": w.created_at,
        })).collect::<Vec<_>>(),
        "reminders": reminders.iter().map(|r| json!({
            "id": r.0, "warranty_id": r.1, "offset_days": r.2, "scheduled_for": r.3,
            "status": r.4, "delivered_at": r.5, "read_at": r.6, "cancelled_at": r.7,
        })).collect::<Vec<_>>(),
    });

    let mut options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    let file = File::create(zip_path).map_err(|_| JobError::Retry("export_temp_unavailable"))?;
    let mut zip = ZipWriter::new(file);
    zip.start_file("metadata.json", options).map_err(zip_err)?;
    let metadata_bytes = serde_json::to_vec_pretty(&metadata)
        .map_err(|_| JobError::Permanent("export_encode_failed"))?;
    zip.write_all(&metadata_bytes)
        .map_err(|_| JobError::Permanent("export_archive_failed"))?;

    // items.csv
    let mut items_csv = csv::Writer::from_writer(Vec::new());
    items_csv
        .write_record([
            "id",
            "name",
            "description",
            "purchased_on",
            "price",
            "currency",
            "merchant",
            "created_at",
        ])
        .map_err(|_| JobError::Permanent("export_encode_failed"))?;
    for item in &items {
        items_csv
            .serialize((
                item.id.to_string(),
                &item.name,
                &item.description,
                item.purchased_on.map(|d| d.to_string()),
                item.price.map(|p| format!("{p:.2}")),
                &item.currency,
                &item.merchant,
                item.created_at.to_rfc3339(),
            ))
            .map_err(|_| JobError::Permanent("export_encode_failed"))?;
    }
    zip.start_file("items.csv", options).map_err(zip_err)?;
    zip.write_all(
        &items_csv
            .into_inner()
            .map_err(|_| JobError::Permanent("export_encode_failed"))?,
    )
    .map_err(|_| JobError::Permanent("export_archive_failed"))?;

    // documents.csv
    let mut docs_csv = csv::Writer::from_writer(Vec::new());
    docs_csv
        .write_record([
            "id",
            "title",
            "category",
            "item_id",
            "file_status",
            "original_filename",
            "content_type",
            "size_bytes",
            "sha256_hex",
            "created_at",
        ])
        .map_err(|_| JobError::Permanent("export_encode_failed"))?;
    for doc in &documents {
        docs_csv
            .serialize((
                doc.id.to_string(),
                &doc.title,
                &doc.category,
                doc.item_id.map(|id| id.to_string()),
                &doc.status,
                &doc.original_filename,
                &doc.content_type,
                doc.size_bytes,
                doc.sha256.as_ref().map(hex::encode),
                doc.created_at.to_rfc3339(),
            ))
            .map_err(|_| JobError::Permanent("export_encode_failed"))?;
    }
    zip.start_file("documents.csv", options).map_err(zip_err)?;
    zip.write_all(
        &docs_csv
            .into_inner()
            .map_err(|_| JobError::Permanent("export_encode_failed"))?,
    )
    .map_err(|_| JobError::Permanent("export_archive_failed"))?;

    // warranties.csv
    let mut warranties_csv = csv::Writer::from_writer(Vec::new());
    warranties_csv
        .write_record([
            "id",
            "item_id",
            "provider",
            "start_date",
            "end_date",
            "terms",
            "created_at",
        ])
        .map_err(|_| JobError::Permanent("export_encode_failed"))?;
    for warranty in &warranties {
        warranties_csv
            .serialize((
                warranty.id.to_string(),
                warranty.item_id.to_string(),
                &warranty.provider,
                warranty.start_date.map(|d| d.to_string()),
                warranty.end_date.map(|d| d.to_string()),
                &warranty.terms,
                warranty.created_at.to_rfc3339(),
            ))
            .map_err(|_| JobError::Permanent("export_encode_failed"))?;
    }
    zip.start_file("warranties.csv", options).map_err(zip_err)?;
    zip.write_all(
        &warranties_csv
            .into_inner()
            .map_err(|_| JobError::Permanent("export_encode_failed"))?,
    )
    .map_err(|_| JobError::Permanent("export_archive_failed"))?;

    // Original files (only fully scanned/available objects).
    for doc in &documents {
        if doc.status != FileStatus::Available.as_str() {
            continue;
        }
        let bytes = services
            .storage
            .get(&doc.object_key)
            .await
            .map_err(|_| JobError::Retry("storage_unavailable"))?;
        let filename = doc
            .original_filename
            .clone()
            .unwrap_or_else(|| "dokumen".to_string());
        let safe = ascii_fallback_filename(
            &filename,
            doc.content_type
                .as_deref()
                .unwrap_or("application/octet-stream"),
        );
        options = options.large_file(true);
        zip.start_file(format!("files/{}-{}", doc.id, safe), options)
            .map_err(zip_err)?;
        zip.write_all(&bytes)
            .map_err(|_| JobError::Permanent("export_archive_failed"))?;
    }
    let file = zip.finish().map_err(zip_err)?;
    let metadata = file
        .metadata()
        .map_err(|_| JobError::Retry("export_temp_unavailable"))?;
    Ok(metadata.len() as i64)
}
