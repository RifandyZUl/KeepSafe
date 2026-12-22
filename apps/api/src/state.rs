//! Shared HTTP state.

use keepsafe_application::Services;
use keepsafe_infra::settings::Settings;

#[derive(Clone)]
pub struct AppState {
    pub services: Services,
    /// Session cookie name (`__Host-...` in production).
    pub cookie_name: String,
    /// Adds `Secure` to cookies and enables HSTS on HTTPS responses.
    pub cookie_secure: bool,
    /// Single allowed browser origin for CSRF checks (no trailing slash).
    pub allowed_origin: String,
    /// Number of reverse proxies in front of the API that append to
    /// `X-Forwarded-For`. Zero means use the TCP peer address only.
    pub trust_proxy_hops: usize,
}

impl AppState {
    pub fn from_settings(settings: &Settings, services: Services) -> Self {
        Self {
            services,
            cookie_name: settings.cookie_name.clone(),
            cookie_secure: settings.cookie_secure,
            allowed_origin: settings.public_base_url.trim_end_matches('/').to_string(),
            trust_proxy_hops: settings.trust_proxy_hops,
        }
    }
}
