//! Item endpoints (all owner-scoped).

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use keepsafe_application::dto::{CreateItemInput, ItemView, Page, UpdateItemInput};
use keepsafe_application::items;
use serde::Deserialize;
use uuid::Uuid;

use crate::error::ApiResult;
use crate::extract::{ApiJson, ApiQuery, AuthUser};
use crate::middleware::request_id;
use crate::state::AppState;

#[derive(Deserialize)]
pub struct ListItemsQuery {
    pub search: Option<String>,
    pub cursor: Option<String>,
    pub limit: Option<i64>,
}

/// `GET /items`
pub async fn list(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
    ApiQuery(query): ApiQuery<ListItemsQuery>,
) -> ApiResult<Json<Page<ItemView>>> {
    let page = items::list_items(
        &state.services,
        auth.user_id,
        query.search,
        query.cursor,
        query.limit,
    )
    .await?;
    Ok(Json(page))
}

/// `POST /items`
pub async fn create(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
    ApiJson(input): ApiJson<CreateItemInput>,
) -> ApiResult<Response> {
    let rid = request_id();
    let view = items::create_item(&state.services, auth.user_id, input, &rid).await?;
    Ok((StatusCode::CREATED, Json(view)).into_response())
}

/// `GET /items/{id}`
pub async fn get(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<ItemView>> {
    Ok(Json(
        items::get_item(&state.services, auth.user_id, id).await?,
    ))
}

/// `PATCH /items/{id}`
pub async fn update(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
    Path(id): Path<Uuid>,
    ApiJson(input): ApiJson<UpdateItemInput>,
) -> ApiResult<Json<ItemView>> {
    let rid = request_id();
    Ok(Json(
        items::update_item(&state.services, auth.user_id, id, input, &rid).await?,
    ))
}

/// `DELETE /items/{id}` — soft delete.
pub async fn delete(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Response> {
    let rid = request_id();
    items::delete_item(&state.services, auth.user_id, id, &rid).await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}
