//! Structured tracing initialization.
//!
//! Logs are JSON in production and human-readable in development. Request
//! bodies, cookies, tokens, emails, and filenames are never logged by design.

use tracing_subscriber::EnvFilter;

pub fn init_tracing(service: &'static str, app_env: &str) {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| {
        EnvFilter::new("info,keepsafe_api=info,keepsafe_worker=info,tower_http=warn")
    });
    let json = app_env == "production";
    let builder = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(true);
    if json {
        let _ = builder
            .json()
            .with_current_span(false)
            .with_span_list(false)
            .try_init();
    } else {
        let _ = builder.try_init();
    }
    tracing::info!(service, app_env, "tracing initialized");
}
