//! Public error envelope.
//!
//! Every API error has the same shape:
//! `{ "error": { "code", "message", "request_id", "fields"? } }`.
//! Internal details (SQL, object keys, stack traces) never appear here.

use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use keepsafe_application::{AppError, ErrorKind};
use serde_json::json;

use crate::middleware::request_id;

pub struct ApiError(pub AppError);

impl From<AppError> for ApiError {
    fn from(value: AppError) -> Self {
        Self(value)
    }
}

pub type ApiResult<T> = Result<T, ApiError>;

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let error = self.0;
        let status = StatusCode::from_u16(error.kind.status_code())
            .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let mut error_body = json!({
            "code": error.code,
            "message": error.message,
            "request_id": request_id(),
        });
        if !error.fields.is_empty() {
            error_body["fields"] = serde_json::to_value(&error.fields).unwrap_or(json!([]));
        }
        let body = json!({ "error": error_body });
        let mut response = (status, axum::Json(body)).into_response();
        if let Some(retry_after) = error.retry_after_secs
            && let Ok(value) = HeaderValue::from_str(&retry_after.max(1).to_string())
        {
            response.headers_mut().insert(header::RETRY_AFTER, value);
        }
        if error.kind == ErrorKind::Unauthorized {
            // Never let a browser or proxy cache an authentication failure.
            response.headers_mut().insert(
                header::CACHE_CONTROL,
                HeaderValue::from_static("private, no-store"),
            );
        }
        response
    }
}
