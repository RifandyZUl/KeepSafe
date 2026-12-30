//! HTTP extractors shared by handlers: authenticated session, JSON/query
//! parsing with the public error envelope, and client IP resolution.

use std::net::{IpAddr, Ipv6Addr, SocketAddr};

use axum::Json;
use axum::extract::{ConnectInfo, FromRequest, FromRequestParts, Query, Request};
use axum::http::HeaderMap;
use axum::http::request::Parts;
use keepsafe_application::AppError;
use keepsafe_application::auth::{AuthContext, authenticate_session};
use serde::de::DeserializeOwned;

use crate::error::ApiError;
use crate::middleware::session_token;
use crate::state::AppState;

/// User authenticated by session cookie or bearer token. Missing, expired, revoked, or idle sessions all
/// receive the same generic 401 response.
pub struct AuthUser(pub AuthContext);

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let token = session_token(&parts.headers, &state.cookie_name)
            .ok_or_else(|| ApiError(AppError::unauthorized()))?;
        let auth = authenticate_session(&state.services, &token)
            .await
            .ok_or_else(|| ApiError(AppError::unauthorized()))?;
        Ok(AuthUser(auth))
    }
}

/// JSON request body with explicit allowlisted errors.
pub struct ApiJson<T>(pub T);

impl<T, S> FromRequest<S> for ApiJson<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        match Json::<T>::from_request(request, state).await {
            Ok(Json(value)) => Ok(ApiJson(value)),
            Err(rejection) => Err(ApiError(map_json_rejection(rejection))),
        }
    }
}

fn map_json_rejection(rejection: axum::extract::rejection::JsonRejection) -> AppError {
    use axum::extract::rejection::JsonRejection;
    match rejection {
        JsonRejection::JsonDataError(_) => AppError::validation_one(
            "body",
            "Data JSON tidak sesuai skema atau memuat kolom yang tidak dikenal.",
        ),
        JsonRejection::JsonSyntaxError(_) => AppError::bad_request("JSON tidak valid."),
        JsonRejection::MissingJsonContentType(_) => {
            AppError::unsupported_media_type("Content-Type harus application/json.")
        }
        other => {
            if other.status() == axum::http::StatusCode::PAYLOAD_TOO_LARGE {
                AppError::payload_too_large("Badan permintaan terlalu besar.")
            } else {
                AppError::bad_request("Badan permintaan tidak dapat dibaca.")
            }
        }
    }
}

/// Query parameters with a generic validation error.
pub struct ApiQuery<T>(pub T);

impl<T, S> FromRequestParts<S> for ApiQuery<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        match Query::<T>::from_request_parts(parts, state).await {
            Ok(Query(value)) => Ok(ApiQuery(value)),
            Err(_) => Err(ApiError(AppError::validation_one(
                "query",
                "Parameter kueri tidak valid.",
            ))),
        }
    }
}

/// Best-effort client address for rate limiting.
///
/// The TCP peer address is always used unless `trust_proxy_hops` is greater
/// than zero. In that case the address appended by the trusted reverse proxy is
/// taken from `X-Forwarded-For`. IPv6 addresses are cut to their /64 network.
/// Only the IP is retained; it is never logged together with account data.
pub struct ClientIp(pub String);

impl FromRequestParts<AppState> for ClientIp {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let peer = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|info| info.0.ip());
        let ip = if state.trust_proxy_hops > 0 {
            forwarded_ip(&parts.headers, state.trust_proxy_hops).or(peer)
        } else {
            peer
        };
        Ok(ClientIp(
            ip.map(|value| rate_limit_key(value).to_string())
                .unwrap_or_else(|| "unknown".to_string()),
        ))
    }
}

/// One IPv6 subscriber usually owns a whole /64 and can change address at will,
/// so the network is the visitor. IPv4-mapped addresses stay individual IPv4 ones.
fn rate_limit_key(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(v6) => Ipv6Addr::from_bits(v6.to_bits() & (!0 << 64)).into(),
        v4 => v4,
    }
}

fn forwarded_ip(headers: &HeaderMap, hops: usize) -> Option<IpAddr> {
    let mut entries: Vec<&str> = Vec::new();
    for value in headers.get_all("x-forwarded-for") {
        if let Ok(raw) = value.to_str() {
            entries.extend(
                raw.split(',')
                    .map(str::trim)
                    .filter(|part| !part.is_empty()),
            );
        }
    }
    if entries.is_empty() {
        return None;
    }
    // The entry appended by the nearest trusted proxy is `hops` from the end.
    // Fewer entries than proxies means the first ones were written by the visitor.
    let index = entries.len().checked_sub(hops)?;
    entries
        .get(index)
        .and_then(|value| value.parse::<IpAddr>().ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::header;

    #[test]
    fn forwarded_ip_uses_trusted_proxy_position() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-forwarded-for",
            header::HeaderValue::from_static("203.0.113.9, 198.51.100.7"),
        );
        assert_eq!(
            forwarded_ip(&headers, 1),
            Some("198.51.100.7".parse().expect("ip"))
        );
        assert_eq!(
            forwarded_ip(&headers, 2),
            Some("203.0.113.9".parse().expect("ip"))
        );
        // More hops than entries: every entry could be the visitor's own text.
        assert_eq!(forwarded_ip(&headers, 5), None);
    }

    #[test]
    fn rate_limit_key_groups_ipv6_by_network_only() {
        let key = |ip: &str| rate_limit_key(ip.parse().expect("ip")).to_string();
        assert_eq!(key("2001:db8:1:2:aaaa::1"), "2001:db8:1:2::");
        assert_eq!(key("2001:db8:1:2:bbbb::9"), key("2001:db8:1:2:aaaa::1"));
        assert_ne!(key("2001:db8:1:3::1"), key("2001:db8:1:2::1"));
        assert_eq!(key("203.0.113.9"), "203.0.113.9");
        assert_eq!(key("::ffff:203.0.113.9"), "203.0.113.9");
    }

    #[test]
    fn forwarded_ip_ignores_non_ip_values() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-forwarded-for",
            header::HeaderValue::from_static("not-an-ip"),
        );
        assert_eq!(forwarded_ip(&headers, 1), None);
    }
}
