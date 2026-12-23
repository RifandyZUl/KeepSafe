//! Dashboard aggregate and privacy endpoints (export, account deletion).

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use keepsafe_application::dto::{
    DashboardView, DeleteAccountInput, DeleteAccountResponse, ExportRequestView, ReauthInput,
};
use keepsafe_application::{dashboard, privacy};
use uuid::Uuid;

use crate::error::ApiResult;
use crate::extract::{ApiJson, AuthUser};
use crate::handlers::{ListResponse, download_response};
use crate::middleware::{clear_session_cookie, request_id};
use crate::state::AppState;

/// `GET /dashboard` — aggregates scoped to the authenticated owner.
pub async fn dashboard(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
) -> ApiResult<Json<DashboardView>> {
    Ok(Json(dashboard::dashboard(&state.services, &auth).await?))
}

/// `POST /privacy/export` — password re-authentication required; 202.
pub async fn request_export(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
    ApiJson(input): ApiJson<ReauthInput>,
) -> ApiResult<Response> {
    let rid = request_id();
    let view = privacy::request_export(&state.services, &auth, input, &rid).await?;
    Ok((StatusCode::ACCEPTED, Json(view)).into_response())
}

/// `GET /privacy/export` — recent export requests for the current user.
pub async fn list_exports(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
) -> ApiResult<Json<ListResponse<ExportRequestView>>> {
    let items = privacy::list_exports(&state.services, &auth).await?;
    Ok(Json(ListResponse { items }))
}

/// `GET /privacy/export/{id}` — status of an owned export.
pub async fn get_export(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<ExportRequestView>> {
    Ok(Json(privacy::get_export(&state.services, &auth, id).await?))
}

/// `GET /privacy/export/{id}/download` — short-lived, owner-only ZIP.
pub async fn download_export(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Response> {
    let rid = request_id();
    let payload = privacy::download_export(&state.services, &auth, id, &rid).await?;
    download_response(payload)
}

/// `POST /privacy/delete-account` — re-auth + typed confirmation; account is
/// disabled immediately, sessions revoked, and cleanup completes asynchronously.
pub async fn delete_account(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
    ApiJson(input): ApiJson<DeleteAccountInput>,
) -> ApiResult<Response> {
    let rid = request_id();
    let response = privacy::request_delete_account(&state.services, &auth, input, &rid).await?;
    let mut http_response = (
        StatusCode::ACCEPTED,
        Json::<DeleteAccountResponse>(response),
    )
        .into_response();
    if let Ok(value) = HeaderValue::from_str(&clear_session_cookie(&state)) {
        http_response
            .headers_mut()
            .append(header::SET_COOKIE, value);
    }
    Ok(http_response)
}
