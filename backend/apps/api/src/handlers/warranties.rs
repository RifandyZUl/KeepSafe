//! Warranty endpoints, including owner-scoped document linking.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use keepsafe_application::dto::{
    CreateWarrantyInput, LinkDocumentInput, Page, UpdateWarrantyInput, WarrantyView,
};
use keepsafe_application::warranties;
use serde::Deserialize;
use uuid::Uuid;

use crate::error::ApiResult;
use crate::extract::{ApiJson, ApiQuery, AuthUser};
use crate::middleware::request_id;
use crate::state::AppState;

#[derive(Deserialize)]
pub struct ListWarrantiesQuery {
    pub item_id: Option<Uuid>,
    pub status: Option<String>,
    pub cursor: Option<String>,
    pub limit: Option<i64>,
}

/// `GET /warranties`
pub async fn list(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
    ApiQuery(query): ApiQuery<ListWarrantiesQuery>,
) -> ApiResult<Json<Page<WarrantyView>>> {
    let page = warranties::list_warranties(
        &state.services,
        auth.user_id,
        &auth.timezone,
        query.item_id,
        query.status,
        query.cursor,
        query.limit,
    )
    .await?;
    Ok(Json(page))
}

/// `POST /warranties` — creates the warranty and its reminder schedule.
pub async fn create(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
    ApiJson(input): ApiJson<CreateWarrantyInput>,
) -> ApiResult<Response> {
    let rid = request_id();
    let view =
        warranties::create_warranty(&state.services, auth.user_id, &auth.timezone, input, &rid)
            .await?;
    Ok((StatusCode::CREATED, Json(view)).into_response())
}

/// `GET /warranties/{id}`
pub async fn get(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<WarrantyView>> {
    Ok(Json(
        warranties::get_warranty(&state.services, auth.user_id, &auth.timezone, id).await?,
    ))
}

/// `PATCH /warranties/{id}`
pub async fn update(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
    Path(id): Path<Uuid>,
    ApiJson(input): ApiJson<UpdateWarrantyInput>,
) -> ApiResult<Json<WarrantyView>> {
    let rid = request_id();
    Ok(Json(
        warranties::update_warranty(
            &state.services,
            auth.user_id,
            &auth.timezone,
            id,
            input,
            &rid,
        )
        .await?,
    ))
}

/// `DELETE /warranties/{id}` — soft delete and cancel pending reminders.
pub async fn delete(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Response> {
    let rid = request_id();
    warranties::delete_warranty(&state.services, auth.user_id, id, &rid).await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// `POST /warranties/{id}/documents` — link an owned document.
pub async fn link_document(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
    Path(id): Path<Uuid>,
    ApiJson(input): ApiJson<LinkDocumentInput>,
) -> ApiResult<Response> {
    let rid = request_id();
    warranties::link_document(&state.services, auth.user_id, id, input, &rid).await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// `DELETE /warranties/{id}/documents` — unlink without deleting the file.
pub async fn unlink_document(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
    Path(id): Path<Uuid>,
    ApiJson(input): ApiJson<LinkDocumentInput>,
) -> ApiResult<Response> {
    let rid = request_id();
    warranties::unlink_document(&state.services, auth.user_id, id, input, &rid).await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}
