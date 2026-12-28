//! Request correlation, CSRF defense, and baseline security headers.
//!
//! - A per-request ID is generated server-side and attached to logs and the
//!   error envelope through a task-local, and echoed in `X-Request-Id`.
//! - Unsafe `/api/v1` methods must carry an `Origin` matching the single
//!   configured public origin. Fetch Metadata is checked when present and
//!   rejected if it indicates a cross-site or `no-cors` request.
//!   The mobile app is exempt: it sends its session as a bearer token, which no
//!   browser attaches on its own.
//! - CORS is deliberately not enabled; the browser only talks to its own
//!   origin through the reverse proxy.

use std::time::Instant;

use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use uuid::Uuid;

use crate::error::ApiError;
use crate::state::AppState;

tokio::task_local! {
    static REQUEST_ID: String;
}

/// Current request ID, or `"unknown"` outside an HTTP request (CLI/tests).
pub fn request_id() -> String {
    REQUEST_ID
        .try_with(|id| id.clone())
        .unwrap_or_else(|_| "unknown".to_string())
}

pub const X_REQUEST_ID: HeaderName = HeaderName::from_static("x-request-id");

fn is_unsafe(method: &Method) -> bool {
    matches!(
        *method,
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    )
}

/// Issues a session as JSON instead of a cookie, so there is no cookie to abuse.
pub const TOKEN_PATH: &str = "/api/v1/auth/token";

/// CSRF needs credentials the browser adds by itself. A request with any cookie
/// is therefore never exempt, even when it also carries a bearer token.
fn csrf_exempt(path: &str, headers: &HeaderMap) -> bool {
    path == TOKEN_PATH || (bearer_token(headers).is_some() && !headers.contains_key(header::COOKIE))
}

fn normalized_origin(value: &str) -> String {
    value.trim().trim_end_matches('/').to_ascii_lowercase()
}

/// Returns `Err(())` when a state-changing request fails the CSRF checks.
fn csrf_check(allowed_origin: &str, method: &Method, headers: &HeaderMap) -> Result<(), ()> {
    if !is_unsafe(method) {
        return Ok(());
    }
    let expected = normalized_origin(allowed_origin);
    let origin = headers
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok())
        .map(normalized_origin)
        .ok_or(())?;
    // Exact single-origin match only; opaque `null` origins are never accepted.
    if origin == "null" || origin != expected {
        return Err(());
    }
    if let Some(site) = headers.get("sec-fetch-site") {
        let site = site.to_str().map_err(|_| ())?;
        if !site.eq_ignore_ascii_case("same-origin") {
            return Err(());
        }
    }
    if let Some(mode) = headers.get("sec-fetch-mode") {
        let mode = mode.to_str().map_err(|_| ())?;
        if !(mode.eq_ignore_ascii_case("cors") || mode.eq_ignore_ascii_case("same-origin")) {
            return Err(());
        }
    }
    Ok(())
}

fn apply_security_headers(response: &mut Response, state: &AppState) {
    let headers = response.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    // A handler may tighten the CSP (file downloads add `sandbox`); only set
    // the default when the handler did not provide one.
    headers
        .entry(header::CONTENT_SECURITY_POLICY)
        .or_insert(HeaderValue::from_static(
            "default-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'",
        ));
    headers.insert(
        HeaderName::from_static("permissions-policy"),
        HeaderValue::from_static("camera=(), microphone=(), geolocation=(), payment=()"),
    );
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    headers.insert(
        HeaderName::from_static("cross-origin-opener-policy"),
        HeaderValue::from_static("same-origin"),
    );
    headers.insert(
        HeaderName::from_static("cross-origin-resource-policy"),
        HeaderValue::from_static("same-origin"),
    );
    if state.cookie_secure {
        headers.insert(
            header::STRICT_TRANSPORT_SECURITY,
            HeaderValue::from_static("max-age=31536000; includeSubDomains"),
        );
    }
}

/// Outer middleware for every API route.
pub async fn guard(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let request_id = Uuid::new_v4().simple().to_string();
    let method = request.method().clone();
    let path = request.uri().path().to_string();
    let started = Instant::now();

    let csrf_ok = csrf_exempt(&path, request.headers())
        || csrf_check(&state.allowed_origin, &method, request.headers()).is_ok();
    let inner = REQUEST_ID
        .scope(request_id.clone(), async move {
            if !csrf_ok {
                ApiError(keepsafe_application::AppError::new(
                    keepsafe_application::ErrorKind::Forbidden,
                    "csrf_failed",
                    "Permintaan ditolak karena asal permintaan tidak valid.",
                ))
                .into_response()
            } else {
                next.run(request).await
            }
        })
        .await;

    let mut inner = inner;
    if let Ok(value) = HeaderValue::from_str(&request_id) {
        inner.headers_mut().insert(X_REQUEST_ID, value);
    }
    apply_security_headers(&mut inner, &state);
    tracing::info!(
        request_id = %request_id,
        method = %method,
        path = %path,
        status = inner.status().as_u16(),
        duration_ms = started.elapsed().as_millis() as u64,
        "http request"
    );
    inner
}

/// Read a cookie value by exact name from the `Cookie` header.
fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    for value in headers.get_all(header::COOKIE) {
        let Ok(raw) = value.to_str() else { continue };
        for pair in raw.split(';') {
            let pair = pair.trim();
            if let Some((key, val)) = pair.split_once('=')
                && key.trim() == name
            {
                let val = val.trim();
                if !val.is_empty() {
                    return Some(val.to_string());
                }
            }
        }
    }
    None
}

fn bearer_token(headers: &HeaderMap) -> Option<String> {
    let (scheme, token) = headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .split_once(' ')?;
    let token = token.trim();
    (scheme.eq_ignore_ascii_case("bearer") && !token.is_empty()).then(|| token.to_string())
}

/// Raw session token of the request: bearer (mobile app) or cookie (web).
pub fn session_token(headers: &HeaderMap, cookie_name: &str) -> Option<String> {
    bearer_token(headers).or_else(|| cookie_value(headers, cookie_name))
}

fn build_cookie(name: &str, cookie_secure: bool, token: &str, max_age_secs: i64) -> String {
    let secure = if cookie_secure { "; Secure" } else { "" };
    format!(
        "{name}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={}{secure}",
        max_age_secs.max(0)
    )
}

fn build_cleared_cookie(name: &str, cookie_secure: bool) -> String {
    let secure = if cookie_secure { "; Secure" } else { "" };
    format!(
        "{name}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0; Expires=Thu, 01 Jan 1970 00:00:00 GMT{secure}"
    )
}

/// Build a `Set-Cookie` value for the session cookie.
///
/// `__Host-` cookies require `Secure`, `Path=/`, and no `Domain` attribute.
pub fn session_cookie(state: &AppState, token: &str, max_age_secs: i64) -> String {
    build_cookie(&state.cookie_name, state.cookie_secure, token, max_age_secs)
}

/// Expire the session cookie immediately.
pub fn clear_session_cookie(state: &AppState) -> String {
    build_cleared_cookie(&state.cookie_name, state.cookie_secure)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGIN: &str = "https://keepsafe.example";

    #[test]
    fn cookie_attributes_follow_host_prefix_requirements() {
        let cookie = build_cookie("__Host-keepsafe_session", true, "abc", 3600);
        assert!(cookie.starts_with(
            "__Host-keepsafe_session=abc; Path=/; HttpOnly; SameSite=Lax; Max-Age=3600; Secure"
        ));
        assert!(!cookie.contains("Domain="));
        let cleared = build_cleared_cookie("__Host-keepsafe_session", true);
        assert!(cleared.contains("Max-Age=0"));
        assert!(cleared.ends_with("; Secure"));
    }

    #[test]
    fn csrf_exempts_only_requests_without_cookies() {
        let mut headers = HeaderMap::new();
        assert!(csrf_exempt(TOKEN_PATH, &headers));
        assert!(!csrf_exempt("/api/v1/items", &headers));
        headers.insert(header::AUTHORIZATION, HeaderValue::from_static("Basic abc"));
        assert!(!csrf_exempt("/api/v1/items", &headers));
        headers.insert(
            header::AUTHORIZATION,
            HeaderValue::from_static("Bearer abc"),
        );
        assert!(csrf_exempt("/api/v1/items", &headers));
        headers.insert(header::COOKIE, HeaderValue::from_static("other=1"));
        assert!(!csrf_exempt("/api/v1/items", &headers));
    }

    #[test]
    fn csrf_requires_matching_origin_and_same_origin_fetch_metadata() {
        let mut headers = HeaderMap::new();
        // Missing Origin is rejected for unsafe methods.
        assert!(csrf_check(ORIGIN, &Method::POST, &headers).is_err());
        headers.insert(
            header::ORIGIN,
            HeaderValue::from_static("https://evil.example"),
        );
        assert!(csrf_check(ORIGIN, &Method::POST, &headers).is_err());
        headers.insert(header::ORIGIN, HeaderValue::from_static("null"));
        assert!(csrf_check(ORIGIN, &Method::POST, &headers).is_err());
        headers.insert(header::ORIGIN, HeaderValue::from_static(ORIGIN));
        assert!(csrf_check(ORIGIN, &Method::POST, &headers).is_ok());
        headers.insert("sec-fetch-site", HeaderValue::from_static("cross-site"));
        assert!(csrf_check(ORIGIN, &Method::POST, &headers).is_err());
        headers.insert("sec-fetch-site", HeaderValue::from_static("same-origin"));
        headers.insert("sec-fetch-mode", HeaderValue::from_static("no-cors"));
        assert!(csrf_check(ORIGIN, &Method::POST, &headers).is_err());
        headers.insert("sec-fetch-mode", HeaderValue::from_static("cors"));
        assert!(csrf_check(ORIGIN, &Method::POST, &headers).is_ok());
        // Safe methods are unaffected.
        let mut safe_headers = HeaderMap::new();
        safe_headers.insert(
            header::ORIGIN,
            HeaderValue::from_static("https://evil.example"),
        );
        assert!(csrf_check(ORIGIN, &Method::GET, &safe_headers).is_ok());
    }
}
