//! HTTP route handlers. Each handler is a thin translation layer: parse and
//! authorize at the edge, delegate rules and persistence to `keepsafe-application`.

pub mod auth;
pub mod documents;
pub mod health;
pub mod items;
pub mod privacy;
pub mod reminders;
pub mod warranties;

use axum::body::Body;
use axum::http::StatusCode;
use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use keepsafe_application::AppError;
use keepsafe_application::dto::DownloadPayload;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Serialize;
use tokio_util::io::ReaderStream;

use crate::error::{ApiError, ApiResult};

/// Unmatched API route: JSON envelope instead of an HTML or empty 404.
pub async fn fallback() -> Response {
    ApiError(AppError::not_found()).into_response()
}

#[derive(Serialize)]
pub struct ListResponse<T> {
    pub items: Vec<T>,
}

/// Encode a filename for RFC 5987 `filename*`.
fn rfc5987_encode(value: &str) -> String {
    // Everything outside RFC 5987 attr-char is percent-encoded.
    const ATTR_CHAR: &AsciiSet = &NON_ALPHANUMERIC
        .remove(b'!')
        .remove(b'#')
        .remove(b'$')
        .remove(b'&')
        .remove(b'+')
        .remove(b'-')
        .remove(b'.')
        .remove(b'^')
        .remove(b'_')
        .remove(b'`')
        .remove(b'|')
        .remove(b'~');
    utf8_percent_encode(value, ATTR_CHAR).to_string()
}

/// Defense in depth for the quoted ASCII fallback parameter.
fn quote_safe(filename: &str) -> String {
    filename
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Attachment download with browser-sniffing and caching protections.
pub fn download_response(payload: DownloadPayload) -> ApiResult<Response> {
    let content_type = HeaderValue::from_str(&payload.content_type)
        .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream"));
    let disposition = format!(
        "attachment; filename=\"{}\"; filename*=UTF-8''{}",
        quote_safe(&payload.filename),
        rfc5987_encode(&payload.filename_utf8)
    );
    let disposition = HeaderValue::from_str(&disposition).map_err(|_| {
        ApiError(AppError::internal(
            "content-disposition",
            "invalid header value",
        ))
    })?;
    let mut response = Response::new(Body::from_stream(ReaderStream::new(payload.body)));
    *response.status_mut() = StatusCode::OK;
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, content_type);
    headers.insert(header::CONTENT_DISPOSITION, disposition);
    headers.insert(
        header::CONTENT_LENGTH,
        HeaderValue::from_str(&payload.size_bytes.to_string()).map_err(|_| {
            ApiError(AppError::internal(
                "content-length",
                "invalid content length",
            ))
        })?,
    );
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; sandbox"),
    );
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc5987_encodes_spaces_and_unicode() {
        assert_eq!(
            rfc5987_encode("Nota Laptop 2026.pdf"),
            "Nota%20Laptop%202026.pdf"
        );
        assert_eq!(rfc5987_encode("Garansi Ñ.pdf"), "Garansi%20%C3%91.pdf");
    }

    #[test]
    fn quote_safe_removes_quotes_and_separators() {
        assert_eq!(quote_safe("a\"b;c\\d.pdf"), "a_b_c_d.pdf");
    }
}
