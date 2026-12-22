//! Liveness and readiness probes.

use axum::Json;
use axum::extract::State;
use keepsafe_application::AppError;
use serde_json::{Value, json};

use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

/// `GET /health/live` — process is running; does not touch dependencies.
pub async fn live() -> Json<Value> {
    Json(json!({ "status": "ok", "service": "keepsafe-api" }))
}

/// `GET /health/ready` — database and private object storage are reachable.
pub async fn ready(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    if !keepsafe_infra::db::ready(&state.services.pool).await {
        return Err(ApiError(AppError::unavailable("Basis data belum siap.")));
    }
    if state.services.storage.health_check().await.is_err() {
        return Err(ApiError(AppError::unavailable(
            "Penyimpanan berkas belum siap.",
        )));
    }
    Ok(Json(
        json!({ "status": "ready", "service": "keepsafe-api" }),
    ))
}
