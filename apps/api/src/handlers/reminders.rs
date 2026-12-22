//! Reminder inbox endpoints.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use keepsafe_application::dto::ReminderListResponse;
use keepsafe_application::reminders;
use serde::Deserialize;
use uuid::Uuid;

use crate::error::ApiResult;
use crate::extract::{ApiQuery, AuthUser};
use crate::state::AppState;

#[derive(Deserialize)]
pub struct ListRemindersQuery {
    pub filter: Option<String>,
}

/// `GET /reminders?filter=all|unread`
pub async fn list(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
    ApiQuery(query): ApiQuery<ListRemindersQuery>,
) -> ApiResult<Json<ReminderListResponse>> {
    let response =
        reminders::list_reminders(&state.services, &auth, query.filter.as_deref()).await?;
    Ok(Json(response))
}

/// `POST /reminders/{id}/read` — idempotent.
pub async fn mark_read(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Response> {
    reminders::mark_read(&state.services, &auth, id).await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}
