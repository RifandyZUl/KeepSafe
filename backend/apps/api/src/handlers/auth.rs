//! Authentication and session endpoints.

use crate::error::ApiResult;
use crate::extract::{ApiJson, AuthUser, ClientIp};
use crate::handlers::ListResponse;
use crate::middleware::{clear_session_cookie, request_id, session_cookie, session_token};
use crate::state::AppState;
use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use keepsafe_application::auth::{self, RevocationResult};
use keepsafe_application::dto::{
    ChangePasswordInput, ForgotPasswordInput, LoginInput, MessageResponse, ReauthInput,
    RegisterInput, ResetPasswordInput, RevokeSessionsInput, TwoFactorCodeInput,
    TwoFactorDisableInput, TwoFactorSetupView, UserView, VerifyEmailInput,
};
use keepsafe_application::two_factor;
use serde::Serialize;

fn no_content() -> Response {
    StatusCode::NO_CONTENT.into_response()
}

fn with_cookie(mut response: Response, cookie: String) -> Response {
    if let Ok(value) = HeaderValue::from_str(&cookie) {
        response.headers_mut().append(header::SET_COOKIE, value);
    }
    response
}

/// `POST /auth/register` — always 202 with a generic message to prevent
/// account enumeration.
pub async fn register(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    ApiJson(input): ApiJson<RegisterInput>,
) -> ApiResult<Response> {
    let rid = request_id();
    auth::register(&state.services, input, &ip, &rid).await?;
    Ok((
        StatusCode::ACCEPTED,
        Json(MessageResponse {
            message: "Jika email tersebut dapat digunakan, kami telah mengirim tautan verifikasi. Periksa kotak masuk dan folder spam Anda.".to_string(),
        }),
    )
        .into_response())
}

/// `POST /auth/verify-email` — consumes a one-time token; needs the password.
pub async fn verify_email(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    ApiJson(input): ApiJson<VerifyEmailInput>,
) -> ApiResult<Response> {
    let rid = request_id();
    auth::verify_email(&state.services, input, &ip, &rid).await?;
    Ok(no_content())
}

/// `POST /auth/login` — sets the opaque session cookie; the raw token never
/// appears in the JSON body.
pub async fn login(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    ApiJson(input): ApiJson<LoginInput>,
) -> ApiResult<Response> {
    let rid = request_id();
    let outcome = auth::login(&state.services, input, &ip, &rid).await?;
    let max_age = (outcome.expires_at - Utc::now()).num_seconds().max(0);
    let cookie = session_cookie(&state, &outcome.session_token, max_age);
    let response = (StatusCode::OK, Json::<UserView>(outcome.user)).into_response();
    Ok(with_cookie(response, cookie))
}

#[derive(Serialize)]
pub struct TokenResponse {
    token: String,
    expires_at: DateTime<Utc>,
    user: UserView,
}

/// `POST /auth/token` — login for the mobile app: the same session as
/// `/auth/login`, returned in the body for use as a bearer token.
pub async fn token(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    ApiJson(input): ApiJson<LoginInput>,
) -> ApiResult<Json<TokenResponse>> {
    let outcome = auth::login(&state.services, input, &ip, &request_id()).await?;
    Ok(Json(TokenResponse {
        token: outcome.session_token,
        expires_at: outcome.expires_at,
        user: outcome.user,
    }))
}

/// `POST /auth/logout` — always 204 and always clears the cookie.
pub async fn logout(State(state): State<AppState>, headers: HeaderMap) -> ApiResult<Response> {
    let token = session_token(&headers, &state.cookie_name);
    auth::logout(&state.services, token.as_deref(), &request_id()).await?;
    let response = no_content();
    Ok(with_cookie(response, clear_session_cookie(&state)))
}

/// `GET /auth/me` — current user profile.
pub async fn me(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
) -> ApiResult<Json<UserView>> {
    Ok(Json(auth::me(&state.services, &auth).await?))
}

/// `POST /auth/password/forgot` — always 202 for well-formed input.
pub async fn forgot_password(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    ApiJson(input): ApiJson<ForgotPasswordInput>,
) -> ApiResult<Response> {
    let rid = request_id();
    auth::forgot_password(&state.services, input, &ip, &rid).await?;
    Ok((
        StatusCode::ACCEPTED,
        Json(MessageResponse {
            message: "Jika email terdaftar dan terverifikasi, kami telah mengirim tautan atur ulang kata sandi. Periksa kotak masuk Anda.".to_string(),
        }),
    )
        .into_response())
}

/// `POST /auth/password/reset` — revokes all existing sessions.
pub async fn reset_password(
    State(state): State<AppState>,
    ApiJson(input): ApiJson<ResetPasswordInput>,
) -> ApiResult<Response> {
    let rid = request_id();
    auth::reset_password(&state.services, input, &rid).await?;
    Ok(no_content())
}

/// `POST /auth/password/change` — revokes every other session.
pub async fn change_password(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
    ApiJson(input): ApiJson<ChangePasswordInput>,
) -> ApiResult<Response> {
    let rid = request_id();
    auth::change_password(&state.services, &auth, input, &rid).await?;
    Ok(no_content())
}

/// `POST /auth/two-factor/setup` — a pending secret for the authenticator app.
pub async fn two_factor_setup(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
    ApiJson(input): ApiJson<ReauthInput>,
) -> ApiResult<Json<TwoFactorSetupView>> {
    Ok(Json(
        two_factor::setup(&state.services, &auth, input).await?,
    ))
}

/// `POST /auth/two-factor/enable` — ends every other session.
pub async fn two_factor_enable(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
    ApiJson(input): ApiJson<TwoFactorCodeInput>,
) -> ApiResult<Response> {
    two_factor::enable(&state.services, &auth, input, &request_id()).await?;
    Ok(no_content())
}

/// `POST /auth/two-factor/disable` — needs the password and a code.
pub async fn two_factor_disable(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
    ApiJson(input): ApiJson<TwoFactorDisableInput>,
) -> ApiResult<Response> {
    two_factor::disable(&state.services, &auth, input, &request_id()).await?;
    Ok(no_content())
}

/// `GET /auth/sessions` — live sessions without token material.
pub async fn list_sessions(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
) -> ApiResult<Json<ListResponse<keepsafe_application::dto::SessionView>>> {
    let sessions = auth::list_sessions(&state.services, &auth).await?;
    Ok(Json(ListResponse { items: sessions }))
}

/// `POST /auth/sessions/revoke` — revoke one owned session or all sessions.
pub async fn revoke_sessions(
    State(state): State<AppState>,
    AuthUser(auth): AuthUser,
    ApiJson(input): ApiJson<RevokeSessionsInput>,
) -> ApiResult<Response> {
    let rid = request_id();
    let result = auth::revoke_sessions(&state.services, &auth, input, &rid).await?;
    let revoke_cookie = matches!(
        result,
        RevocationResult::All
            | RevocationResult::Specific {
                revoked_current: true
            }
    );
    let response = no_content();
    if revoke_cookie {
        Ok(with_cookie(response, clear_session_cookie(&state)))
    } else {
        Ok(response)
    }
}
