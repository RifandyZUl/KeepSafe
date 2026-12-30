//! KeepSafe HTTP API.
//!
//! A single-origin JSON API mounted at `/api/v1`. Cross-cutting concerns
//! (request IDs, CSRF checks, security headers, and the error envelope) are
//! applied centrally; handlers only translate HTTP to application use cases.

pub mod error;
pub mod extract;
pub mod handlers;
pub mod middleware;
pub mod state;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::routing::{get, post};

pub use state::AppState;

/// JSON request bodies are capped at 1 MiB. File uploads are read separately
/// with the dedicated `UPLOAD_MAX_BYTES` ceiling.
const JSON_BODY_LIMIT: usize = 1024 * 1024;

/// Build the complete API router for the given state.
pub fn router(state: AppState) -> Router {
    let api = Router::new()
        // Health
        .route("/health/live", get(handlers::health::live))
        .route("/health/ready", get(handlers::health::ready))
        // Auth
        .route("/auth/register", post(handlers::auth::register))
        .route("/auth/verify-email", post(handlers::auth::verify_email))
        .route("/auth/login", post(handlers::auth::login))
        .route("/auth/token", post(handlers::auth::token))
        .route("/auth/logout", post(handlers::auth::logout))
        .route("/auth/me", get(handlers::auth::me))
        .route(
            "/auth/password/forgot",
            post(handlers::auth::forgot_password),
        )
        .route("/auth/password/reset", post(handlers::auth::reset_password))
        .route(
            "/auth/password/change",
            post(handlers::auth::change_password),
        )
        .route(
            "/auth/two-factor/setup",
            post(handlers::auth::two_factor_setup),
        )
        .route(
            "/auth/two-factor/enable",
            post(handlers::auth::two_factor_enable),
        )
        .route(
            "/auth/two-factor/disable",
            post(handlers::auth::two_factor_disable),
        )
        .route("/auth/sessions", get(handlers::auth::list_sessions))
        .route(
            "/auth/sessions/revoke",
            post(handlers::auth::revoke_sessions),
        )
        // Items
        .route(
            "/items",
            get(handlers::items::list).post(handlers::items::create),
        )
        .route(
            "/items/{id}",
            get(handlers::items::get)
                .patch(handlers::items::update)
                .delete(handlers::items::delete),
        )
        // Documents
        .route(
            "/documents",
            get(handlers::documents::list).post(handlers::documents::create),
        )
        .route(
            "/documents/{id}",
            get(handlers::documents::get)
                .patch(handlers::documents::update)
                .delete(handlers::documents::delete),
        )
        .route(
            "/documents/{id}/content",
            get(handlers::documents::download_content).put(handlers::documents::upload_content),
        )
        .route("/documents/{id}/status", get(handlers::documents::status))
        // Warranties
        .route(
            "/warranties",
            get(handlers::warranties::list).post(handlers::warranties::create),
        )
        .route(
            "/warranties/{id}",
            get(handlers::warranties::get)
                .patch(handlers::warranties::update)
                .delete(handlers::warranties::delete),
        )
        .route(
            "/warranties/{id}/documents",
            post(handlers::warranties::link_document).delete(handlers::warranties::unlink_document),
        )
        // Reminders
        .route("/reminders", get(handlers::reminders::list))
        .route("/reminders/{id}/read", post(handlers::reminders::mark_read))
        // Dashboard
        .route("/dashboard", get(handlers::privacy::dashboard))
        // Privacy
        .route(
            "/privacy/export",
            get(handlers::privacy::list_exports).post(handlers::privacy::request_export),
        )
        .route("/privacy/export/{id}", get(handlers::privacy::get_export))
        .route(
            "/privacy/export/{id}/download",
            get(handlers::privacy::download_export),
        )
        .route(
            "/privacy/delete-account",
            post(handlers::privacy::delete_account),
        )
        .fallback(handlers::fallback)
        .layer(DefaultBodyLimit::max(JSON_BODY_LIMIT));

    Router::new()
        .nest("/api/v1", api)
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            middleware::guard,
        ))
        .with_state(state)
}
