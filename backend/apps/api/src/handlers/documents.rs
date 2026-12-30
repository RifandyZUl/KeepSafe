//! Document metadata, upload, scan status, and controlled download endpoints.

use std::time::Duration;

use axum::Json;
use axum::body::{Body, to_bytes};
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use keepsafe_application::dto::{
    CreateDocumentInput, DocumentDetailView, DocumentStatusView, DocumentView, Page,
    UpdateDocumentInput,
};
use keepsafe_application::{AppError, documents};
use keepsafe_domain::file::MAX_FILE_BYTES;
use percent_encoding::percent_decode_str;
use serde::Deserialize;
use tokio::sync::Semaphore;
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};
use crate::extract::{ApiJson, ApiQuery, AuthUser};
use crate::handlers::download_response;
use crate::middleware::request_id;
use crate::state::AppState;

#[derive(Deserialize)]
pub struct ListDocumentsQuery {
    pub search: Option<String>,
    pub category: Option<String>,
    pub status: Option<String>,
    pub item_id: Option<Uuid>,
    pub cursor: Option<String>,
    pub limit: Option<i64>,
}

/// `GET /documents`
pub async fn list(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
    ApiQuery(query): ApiQuery<ListDocumentsQuery>,
) -> ApiResult<Json<Page<DocumentView>>> {
    let page = documents::list_documents(
        &state.services,
        auth.user_id,
        query.search,
        query.category,
        query.status,
        query.item_id,
        query.cursor,
        query.limit,
    )
    .await?;
    Ok(Json(page))
}

/// `POST /documents` — reserve metadata and obtain an upload URL.
/// Requires `Idempotency-Key`; responds 202.
pub async fn create(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
    headers: HeaderMap,
    ApiJson(input): ApiJson<CreateDocumentInput>,
) -> ApiResult<Response> {
    let rid = request_id();
    let key = headers
        .get("idempotency-key")
        .and_then(|value| value.to_str().ok());
    let view = documents::begin_upload(&state.services, auth.user_id, input, key, &rid).await?;
    Ok((StatusCode::ACCEPTED, Json(view)).into_response())
}

/// `GET /documents/{id}`
pub async fn get(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<DocumentDetailView>> {
    Ok(Json(
        documents::get_document(&state.services, auth.user_id, &auth.timezone, id).await?,
    ))
}

/// `GET /documents/{id}/status`
pub async fn status(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<DocumentStatusView>> {
    Ok(Json(
        documents::get_document_status(&state.services, auth.user_id, id).await?,
    ))
}

/// `PATCH /documents/{id}`
pub async fn update(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
    Path(id): Path<Uuid>,
    ApiJson(input): ApiJson<UpdateDocumentInput>,
) -> ApiResult<Json<DocumentView>> {
    let rid = request_id();
    Ok(Json(
        documents::update_document(&state.services, auth.user_id, id, input, &rid).await?,
    ))
}

/// `DELETE /documents/{id}` — soft delete; the worker purges the object.
pub async fn delete(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Response> {
    let rid = request_id();
    documents::delete_document(&state.services, auth.user_id, id, &rid).await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// Each upload holds up to 15 MiB and a database connection.
/// shortcut: one queue for all users, give each user their own when uploads often wait.
static UPLOAD_SLOTS: Semaphore = Semaphore::const_new(8);
/// Long enough for 15 MiB on a slow phone, short enough to free a stuck slot.
const UPLOAD_READ_TIMEOUT: Duration = Duration::from_secs(300);

/// `PUT /documents/{id}/content` — raw request body (not multipart).
///
/// The filename is sent URL-encoded in `X-File-Name`. The body is read with a
/// hard ceiling of `UPLOAD_MAX_BYTES + 1`; the verified content type comes from
/// magic bytes, never from a client header.
pub async fn upload_content(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    body: Body,
) -> ApiResult<Response> {
    let max_bytes = state.services.config.upload_max_bytes.min(MAX_FILE_BYTES);
    if let Some(declared) = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<u64>().ok())
        && declared > max_bytes
    {
        return Err(ApiError(AppError::payload_too_large(format!(
            "Ukuran berkas melebihi batas {} MiB.",
            max_bytes / 1024 / 1024
        ))));
    }

    let raw_filename = headers
        .get("x-file-name")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty() && value.len() <= 2048)
        .map(|value| percent_decode_str(value).decode_utf8_lossy().into_owned());

    documents::authorize_upload(&state.services, &auth, id).await?;
    let _slot = UPLOAD_SLOTS
        .acquire()
        .await
        .map_err(|error| ApiError(AppError::internal("upload slots", error)))?;
    let limit = max_bytes.saturating_add(1) as usize;
    let read = tokio::time::timeout(UPLOAD_READ_TIMEOUT, to_bytes(body, limit))
        .await
        .map_err(|_| {
            ApiError(AppError::bad_request(
                "Unggahan terlalu lama. Periksa koneksi Anda lalu coba lagi.",
            ))
        })?;
    let bytes: Bytes = read.map_err(|_| {
        ApiError(AppError::payload_too_large(format!(
            "Ukuran berkas melebihi batas {} MiB.",
            max_bytes / 1024 / 1024
        )))
    })?;
    if bytes.len() as u64 > max_bytes {
        return Err(ApiError(AppError::payload_too_large(format!(
            "Ukuran berkas melebihi batas {} MiB.",
            max_bytes / 1024 / 1024
        ))));
    }

    let rid = request_id();
    let status =
        documents::upload_content(&state.services, &auth, id, raw_filename, bytes, &rid).await?;
    Ok((StatusCode::ACCEPTED, Json(status)).into_response())
}

/// `GET /documents/{id}/content` — download only when fully scanned and clean.
pub async fn download_content(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Response> {
    let rid = request_id();
    let payload = documents::download_document(&state.services, auth.user_id, id, &rid).await?;
    download_response(payload)
}
