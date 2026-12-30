//! Shared service context assembled once at process startup.

use std::sync::Arc;

use sqlx::PgPool;
use tokio_util::task::TaskTracker;

use crate::error::AppError;
use crate::ports::{
    BreachedPasswordChecker, Mailer, MalwareScanner, ObjectStorage, PasswordHasher, RateLimiter,
};

/// Application-facing subset of runtime settings.
#[derive(Debug, Clone)]
pub struct AppConfig {
    pub public_base_url: String,
    pub cookie_secure: bool,
    pub session_idle_minutes: i64,
    pub session_absolute_hours: i64,
    pub upload_max_bytes: u64,
    pub storage_quota_bytes: u64,
    pub export_ttl_hours: i64,
    /// `false` closes sign-up; existing accounts keep working.
    pub allow_registration: bool,
    /// Where the worker reports problems; `None` keeps them in the logs only.
    pub alert_email: Option<String>,
    pub max_login_attempts_per_email: u32,
    pub max_login_attempts_per_ip: u32,
    /// Retention windows enforced by the worker's cleanup job.
    pub audit_retention_days: i64,
    pub export_metadata_retention_days: i64,
    pub deletion_request_retention_days: i64,
}

/// Dependency container passed to every use case.
#[derive(Clone)]
pub struct Services {
    pub pool: PgPool,
    pub storage: Arc<dyn ObjectStorage>,
    pub scanner: Arc<dyn MalwareScanner>,
    pub mailer: Arc<dyn Mailer>,
    pub hasher: Arc<dyn PasswordHasher>,
    pub rate_limiter: Arc<dyn RateLimiter>,
    /// `None` when `HIBP_ENABLED=false`; the offline blocklist always applies.
    pub breach_checker: Option<Arc<dyn BreachedPasswordChecker>>,
    pub config: Arc<AppConfig>,
    /// Work that finishes after the response, so its duration reveals nothing.
    /// The API waits for it on shutdown.
    pub background: TaskTracker,
}

impl Services {
    pub fn link(&self, path: &str) -> String {
        let base = self.config.public_base_url.trim_end_matches('/');
        let path = path.trim_start_matches('/');
        format!("{base}/{path}")
    }

    /// Reject passwords found in a breach corpus. Fails open: an outage at the
    /// provider must not block sign-up or account recovery.
    pub async fn reject_breached_password(
        &self,
        field: &'static str,
        password: &str,
    ) -> Result<(), AppError> {
        let Some(checker) = &self.breach_checker else {
            return Ok(());
        };
        match checker.is_breached(password).await {
            Ok(false) => Ok(()),
            Ok(true) => Err(AppError::validation_one(
                field,
                "Kata sandi ini pernah muncul dalam kebocoran data. Gunakan frasa lain yang unik.",
            )),
            Err(error) => {
                tracing::warn!(%error, "breached-password check skipped");
                Ok(())
            }
        }
    }

    /// Enforce a named rate limit, mapping a denial to the public 429 error.
    pub async fn enforce_rate_limit(&self, scope: &str, key: &str) -> Result<(), AppError> {
        let decision = self.rate_limiter.check(scope, key).await;
        if decision.allowed {
            Ok(())
        } else {
            Err(AppError::too_many(decision.retry_after_secs))
        }
    }
}
