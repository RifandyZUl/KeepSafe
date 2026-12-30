//! Runtime configuration loaded from environment variables.
//!
//! Validation is fail-closed. Production refuses insecure cookies, non-HTTPS
//! public URLs, local storage, the built-in scanner, the file mailer, or a
//! process-local rate limiter.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::Duration;

use keepsafe_application::{AppConfig, Services};
use keepsafe_domain::file::MAX_FILE_BYTES;
use sqlx::postgres::{PgConnectOptions, PgSslMode};

#[derive(Debug, Clone)]
pub enum StorageSettings {
    Local {
        path: PathBuf,
    },
    S3 {
        bucket: String,
        region: String,
        endpoint: Option<String>,
        access_key_id: String,
        secret_access_key: String,
        force_path_style: bool,
    },
}

impl StorageSettings {
    pub fn driver(&self) -> &'static str {
        match self {
            Self::Local { .. } => "local",
            Self::S3 { .. } => "s3",
        }
    }
}

#[derive(Debug, Clone)]
pub enum ScannerSettings {
    Builtin,
    ClamAv { addr: String },
}

impl ScannerSettings {
    pub fn mode(&self) -> &'static str {
        match self {
            Self::Builtin => "builtin",
            Self::ClamAv { .. } => "clamav",
        }
    }
}

#[derive(Clone)]
pub enum MailSettings {
    File {
        dir: PathBuf,
    },
    Resend {
        api_key: String,
        from: String,
        base_url: String,
    },
}

impl std::fmt::Debug for MailSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::File { dir } => f.debug_struct("File").field("dir", dir).finish(),
            Self::Resend { from, base_url, .. } => f
                .debug_struct("Resend")
                .field("api_key", &"[REDACTED]")
                .field("from", from)
                .field("base_url", base_url)
                .finish(),
        }
    }
}

impl MailSettings {
    pub fn driver(&self) -> &'static str {
        match self {
            Self::File { .. } => "file",
            Self::Resend { .. } => "resend",
        }
    }
}

/// Where rate-limit counters live. `Memory` is process-local; `Postgres` is
/// shared by every API instance. Production requires `Postgres`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RateLimitDriver {
    Memory,
    Postgres,
}

impl RateLimitDriver {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Memory => "memory",
            Self::Postgres => "postgres",
        }
    }
}

#[derive(Clone)]
pub struct Settings {
    pub app_env: String,
    pub bind_addr: SocketAddr,
    pub database_url: String,
    pub public_base_url: String,
    pub cookie_secure: bool,
    pub cookie_name: String,
    pub session_idle_minutes: i64,
    pub session_absolute_hours: i64,
    pub upload_max_bytes: u64,
    pub storage_quota_bytes: u64,
    pub export_ttl_hours: i64,
    pub allow_registration: bool,
    pub alert_email: Option<String>,
    pub max_login_attempts_per_email: u32,
    pub max_login_attempts_per_ip: u32,
    pub run_migrations: bool,
    pub storage: StorageSettings,
    pub scanner: ScannerSettings,
    pub mail: MailSettings,
    /// Have I Been Pwned range API base URL; `None` disables the lookup.
    pub hibp_base_url: Option<String>,
    /// Rate limiter backend (`RATE_LIMIT_DRIVER`). Production requires
    /// `postgres` so limits hold across multiple API instances.
    pub rate_limit_driver: RateLimitDriver,
    /// Retention windows enforced by the worker cleanup job (`run_retention`).
    pub audit_retention_days: i64,
    pub export_metadata_retention_days: i64,
    pub deletion_request_retention_days: i64,
    /// API database pool ceiling. Worker uses a smaller pool.
    pub db_max_connections: u32,
    pub worker_poll_interval: Duration,
    pub worker_reconcile_every: u64,
    /// Number of trusted reverse proxies that append `X-Forwarded-For`.
    /// Zero (default) ignores forwarded headers entirely.
    pub trust_proxy_hops: usize,
}

impl std::fmt::Debug for Settings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Settings")
            .field("app_env", &self.app_env)
            .field("bind_addr", &self.bind_addr)
            .field("database_url", &"[REDACTED]")
            .field("public_base_url", &self.public_base_url)
            .field("cookie_secure", &self.cookie_secure)
            .field("cookie_name", &self.cookie_name)
            .field("session_idle_minutes", &self.session_idle_minutes)
            .field("session_absolute_hours", &self.session_absolute_hours)
            .field("upload_max_bytes", &self.upload_max_bytes)
            .field("storage_quota_bytes", &self.storage_quota_bytes)
            .field("export_ttl_hours", &self.export_ttl_hours)
            .field("allow_registration", &self.allow_registration)
            .field("run_migrations", &self.run_migrations)
            .field("trust_proxy_hops", &self.trust_proxy_hops)
            .field("storage", &format_args!("{}", self.storage.driver()))
            .field("scanner", &format_args!("{}", self.scanner.mode()))
            .field("mail", &self.mail)
            .field("hibp_base_url", &self.hibp_base_url)
            .field("rate_limit_driver", &self.rate_limit_driver.name())
            .finish()
    }
}

fn env_opt(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn env_parse<T: FromStr>(name: &str, default: T) -> Result<T, String> {
    match env_opt(name) {
        Some(raw) => raw
            .parse::<T>()
            .map_err(|_| format!("{name} memiliki nilai yang tidak valid")),
        None => Ok(default),
    }
}

fn env_bool(name: &str, default: bool) -> Result<bool, String> {
    match env_opt(name).as_deref() {
        None => Ok(default),
        Some(value) if matches!(value.to_ascii_lowercase().as_str(), "1" | "true" | "yes") => {
            Ok(true)
        }
        Some(value) if matches!(value.to_ascii_lowercase().as_str(), "0" | "false" | "no") => {
            Ok(false)
        }
        Some(_) => Err(format!("{name} harus bernilai true atau false")),
    }
}

impl Settings {
    pub fn from_env() -> Result<Self, String> {
        let app_env = env_opt("APP_ENV")
            .unwrap_or_else(|| "development".to_string())
            .to_lowercase();
        if !matches!(app_env.as_str(), "development" | "test" | "production") {
            return Err("APP_ENV harus development, test, atau production".to_string());
        }
        let database_url =
            env_opt("DATABASE_URL").ok_or_else(|| "DATABASE_URL wajib diisi".to_string())?;
        let bind_addr: SocketAddr = env_parse(
            "BIND_ADDR",
            "127.0.0.1:8080".parse().expect("valid default"),
        )?;
        let public_base_url = env_opt("PUBLIC_BASE_URL")
            .unwrap_or_else(|| "http://localhost:5173".to_string())
            .trim_end_matches('/')
            .to_string();
        if !(public_base_url.starts_with("http://") || public_base_url.starts_with("https://")) {
            return Err("PUBLIC_BASE_URL harus diawali http:// atau https://".to_string());
        }
        let cookie_secure = env_bool("COOKIE_SECURE", app_env == "production")?;
        let default_cookie = if cookie_secure {
            "__Host-keepsafe_session"
        } else {
            "keepsafe_session"
        };
        let cookie_name = env_opt("COOKIE_NAME").unwrap_or_else(|| default_cookie.to_string());
        if cookie_secure && !cookie_name.starts_with("__Host-") {
            return Err(
                "COOKIE_NAME dengan COOKIE_SECURE=true wajib memakai prefiks __Host-".to_string(),
            );
        }

        let session_idle_minutes: i64 = env_parse("SESSION_IDLE_MINUTES", 30)?;
        let session_absolute_hours: i64 = env_parse("SESSION_ABSOLUTE_HOURS", 24)?;
        if !(5..=240).contains(&session_idle_minutes) {
            return Err("SESSION_IDLE_MINUTES harus 5–240".to_string());
        }
        if !(1..=168).contains(&session_absolute_hours) {
            return Err("SESSION_ABSOLUTE_HOURS harus 1–168".to_string());
        }

        let upload_max_bytes: u64 = env_parse("UPLOAD_MAX_BYTES", MAX_FILE_BYTES)?;
        if upload_max_bytes == 0 || upload_max_bytes > MAX_FILE_BYTES {
            return Err(format!("UPLOAD_MAX_BYTES harus 1–{MAX_FILE_BYTES}"));
        }
        let storage_quota_bytes: u64 = env_parse("STORAGE_QUOTA_BYTES", 1024 * 1024 * 1024)?;
        if storage_quota_bytes < upload_max_bytes {
            return Err(
                "STORAGE_QUOTA_BYTES tidak boleh lebih kecil dari UPLOAD_MAX_BYTES".to_string(),
            );
        }
        let export_ttl_hours: i64 = env_parse("EXPORT_TTL_HOURS", 1)?;
        if !(1..=24).contains(&export_ttl_hours) {
            return Err("EXPORT_TTL_HOURS harus 1–24".to_string());
        }

        let max_login_attempts_per_email: u32 = env_parse("MAX_LOGIN_ATTEMPTS_PER_EMAIL", 10)?;
        let max_login_attempts_per_ip: u32 = env_parse("MAX_LOGIN_ATTEMPTS_PER_IP", 30)?;
        if max_login_attempts_per_email == 0 || max_login_attempts_per_ip == 0 {
            return Err("Batas percobaan login harus lebih dari 0".to_string());
        }

        let storage = match env_opt("STORAGE_DRIVER")
            .unwrap_or_else(|| "local".to_string())
            .to_lowercase()
            .as_str()
        {
            "local" => StorageSettings::Local {
                path: PathBuf::from(
                    env_opt("STORAGE_LOCAL_PATH").unwrap_or_else(|| "./var/storage".to_string()),
                ),
            },
            "s3" => StorageSettings::S3 {
                bucket: env_opt("S3_BUCKET")
                    .ok_or_else(|| "S3_BUCKET wajib untuk STORAGE_DRIVER=s3".to_string())?,
                region: env_opt("S3_REGION")
                    .ok_or_else(|| "S3_REGION wajib untuk STORAGE_DRIVER=s3".to_string())?,
                endpoint: env_opt("S3_ENDPOINT"),
                access_key_id: env_opt("S3_ACCESS_KEY_ID")
                    .ok_or_else(|| "S3_ACCESS_KEY_ID wajib untuk STORAGE_DRIVER=s3".to_string())?,
                secret_access_key: env_opt("S3_SECRET_ACCESS_KEY").ok_or_else(|| {
                    "S3_SECRET_ACCESS_KEY wajib untuk STORAGE_DRIVER=s3".to_string()
                })?,
                force_path_style: env_bool("S3_FORCE_PATH_STYLE", false)?,
            },
            _ => return Err("STORAGE_DRIVER harus 'local' atau 's3'".to_string()),
        };

        let scanner = match env_opt("SCANNER_MODE")
            .unwrap_or_else(|| "builtin".to_string())
            .to_lowercase()
            .as_str()
        {
            "builtin" => ScannerSettings::Builtin,
            "clamav" => ScannerSettings::ClamAv {
                addr: env_opt("CLAMAV_ADDR").unwrap_or_else(|| "127.0.0.1:3310".to_string()),
            },
            _ => return Err("SCANNER_MODE harus 'builtin' atau 'clamav'".to_string()),
        };

        let mail = match env_opt("MAIL_DRIVER")
            .unwrap_or_else(|| "file".to_string())
            .to_lowercase()
            .as_str()
        {
            "file" => MailSettings::File {
                dir: PathBuf::from(
                    env_opt("MAIL_FILE_DIR").unwrap_or_else(|| "./var/mail".to_string()),
                ),
            },
            "resend" => MailSettings::Resend {
                api_key: env_opt("RESEND_API_KEY")
                    .ok_or_else(|| "RESEND_API_KEY wajib untuk MAIL_DRIVER=resend".to_string())?,
                from: env_opt("MAIL_FROM")
                    .ok_or_else(|| "MAIL_FROM wajib untuk MAIL_DRIVER=resend".to_string())?,
                base_url: env_opt("RESEND_BASE_URL")
                    .unwrap_or_else(|| "https://api.resend.com".to_string()),
            },
            _ => return Err("MAIL_DRIVER harus 'file' atau 'resend'".to_string()),
        };

        let hibp_base_url = env_bool("HIBP_ENABLED", app_env == "production")?.then(|| {
            env_opt("HIBP_BASE_URL").unwrap_or_else(|| "https://api.pwnedpasswords.com".to_string())
        });

        let rate_limit_driver = match env_opt("RATE_LIMIT_DRIVER")
            .unwrap_or_else(|| "memory".to_string())
            .to_lowercase()
            .as_str()
        {
            "memory" => RateLimitDriver::Memory,
            "postgres" => RateLimitDriver::Postgres,
            _ => return Err("RATE_LIMIT_DRIVER harus 'memory' atau 'postgres'".to_string()),
        };

        let audit_retention_days: i64 = env_parse("AUDIT_RETENTION_DAYS", 90)?;
        let export_metadata_retention_days: i64 = env_parse("EXPORT_METADATA_RETENTION_DAYS", 90)?;
        let deletion_request_retention_days: i64 =
            env_parse("DELETION_REQUEST_RETENTION_DAYS", 365)?;

        let worker_poll_seconds: u64 = env_parse("WORKER_POLL_SECONDS", 2)?;
        let worker_reconcile_every: u64 = env_parse("WORKER_RECONCILE_EVERY", 15)?;
        let trust_proxy_hops: usize = env_parse("TRUST_PROXY_HOPS", 0usize)?;
        if trust_proxy_hops > 10 {
            return Err("TRUST_PROXY_HOPS tidak boleh lebih dari 10".to_string());
        }

        let settings = Self {
            app_env,
            bind_addr,
            database_url,
            public_base_url,
            cookie_secure,
            cookie_name,
            session_idle_minutes,
            session_absolute_hours,
            upload_max_bytes,
            storage_quota_bytes,
            export_ttl_hours,
            allow_registration: env_bool("ALLOW_REGISTRATION", false)?,
            alert_email: env_opt("ALERT_EMAIL"),
            max_login_attempts_per_email,
            max_login_attempts_per_ip,
            run_migrations: env_bool("RUN_MIGRATIONS", false)?,
            storage,
            scanner,
            mail,
            hibp_base_url,
            rate_limit_driver,
            audit_retention_days,
            export_metadata_retention_days,
            deletion_request_retention_days,
            db_max_connections: env_parse("DB_MAX_CONNECTIONS", 10)?,
            worker_poll_interval: Duration::from_secs(worker_poll_seconds.max(1)),
            worker_reconcile_every: worker_reconcile_every.max(1),
            trust_proxy_hops,
        };
        settings.validate()?;
        Ok(settings)
    }

    /// Fail-closed checks for production. Returns a list of human-readable
    /// configuration problems without echoing secret values.
    pub fn validate(&self) -> Result<(), String> {
        if self.database_url.trim().is_empty() {
            return Err("DATABASE_URL wajib diisi".to_string());
        }
        if self.cookie_name.is_empty()
            || self.cookie_name.contains(' ')
            || self.cookie_name.contains(';')
        {
            return Err("COOKIE_NAME tidak valid".to_string());
        }
        for (name, value) in [
            ("AUDIT_RETENTION_DAYS", self.audit_retention_days),
            (
                "EXPORT_METADATA_RETENTION_DAYS",
                self.export_metadata_retention_days,
            ),
            (
                "DELETION_REQUEST_RETENTION_DAYS",
                self.deletion_request_retention_days,
            ),
        ] {
            if !(7..=3650).contains(&value) {
                return Err(format!("{name} harus 7–3650"));
            }
        }
        if self.app_env == "production" {
            if !self.cookie_secure {
                return Err("Produksi membutuhkan COOKIE_SECURE=true".to_string());
            }
            if !self.cookie_name.starts_with("__Host-") {
                return Err("Produksi membutuhkan cookie __Host-".to_string());
            }
            if !self.public_base_url.starts_with("https://") {
                return Err("Produksi membutuhkan PUBLIC_BASE_URL berawalan https://".to_string());
            }
            if !matches!(self.storage, StorageSettings::S3 { .. }) {
                return Err("Produksi membutuhkan STORAGE_DRIVER=s3".to_string());
            }
            if !matches!(self.scanner, ScannerSettings::ClamAv { .. }) {
                return Err("Produksi membutuhkan SCANNER_MODE=clamav".to_string());
            }
            if !matches!(self.mail, MailSettings::Resend { .. }) {
                return Err("Produksi membutuhkan MAIL_DRIVER=resend".to_string());
            }
            if self.rate_limit_driver != RateLimitDriver::Postgres {
                return Err("Produksi membutuhkan RATE_LIMIT_DRIVER=postgres".to_string());
            }
            if self.database_url.contains("localhost") || self.database_url.contains("127.0.0.1") {
                return Err("Produksi tidak boleh memakai database lokal default".to_string());
            }
            // A name without a dot is a container on the same private network.
            let database: PgConnectOptions = self
                .database_url
                .parse()
                .map_err(|_| "DATABASE_URL tidak valid".to_string())?;
            if database.get_host().contains(['.', ':'])
                && !matches!(database.get_ssl_mode(), PgSslMode::VerifyFull)
            {
                return Err(
                    "Produksi membutuhkan sslmode=verify-full di DATABASE_URL untuk database di jaringan lain"
                        .to_string(),
                );
            }
        }
        Ok(())
    }

    pub fn is_production(&self) -> bool {
        self.app_env == "production"
    }

    pub fn app_config(&self) -> AppConfig {
        AppConfig {
            public_base_url: self.public_base_url.clone(),
            cookie_secure: self.cookie_secure,
            session_idle_minutes: self.session_idle_minutes,
            session_absolute_hours: self.session_absolute_hours,
            upload_max_bytes: self.upload_max_bytes,
            storage_quota_bytes: self.storage_quota_bytes,
            export_ttl_hours: self.export_ttl_hours,
            allow_registration: self.allow_registration,
            alert_email: self.alert_email.clone(),
            max_login_attempts_per_email: self.max_login_attempts_per_email,
            max_login_attempts_per_ip: self.max_login_attempts_per_ip,
            audit_retention_days: self.audit_retention_days,
            export_metadata_retention_days: self.export_metadata_retention_days,
            deletion_request_retention_days: self.deletion_request_retention_days,
        }
    }

    /// Deterministic settings for integration tests. High rate limits keep
    /// unrelated tests from tripping the limiter; tests that exercise limits
    /// build their own limiter.
    pub fn for_tests(database_url: String, base_dir: &Path) -> Self {
        Self {
            app_env: "test".to_string(),
            bind_addr: "127.0.0.1:0".parse().expect("valid bind addr"),
            database_url,
            public_base_url: "http://localhost:5173".to_string(),
            cookie_secure: false,
            cookie_name: "keepsafe_session".to_string(),
            session_idle_minutes: 30,
            session_absolute_hours: 24,
            upload_max_bytes: MAX_FILE_BYTES,
            storage_quota_bytes: 64 * 1024 * 1024,
            export_ttl_hours: 1,
            allow_registration: true,
            alert_email: None,
            max_login_attempts_per_email: 100_000,
            max_login_attempts_per_ip: 100_000,
            run_migrations: false,
            storage: StorageSettings::Local {
                path: base_dir.join("storage"),
            },
            scanner: ScannerSettings::Builtin,
            mail: MailSettings::File {
                dir: base_dir.join("mail"),
            },
            hibp_base_url: None,
            rate_limit_driver: RateLimitDriver::Memory,
            audit_retention_days: 90,
            export_metadata_retention_days: 90,
            deletion_request_retention_days: 365,
            db_max_connections: 5,
            worker_poll_interval: Duration::from_millis(50),
            worker_reconcile_every: 1,
            trust_proxy_hops: 0,
        }
    }

    /// Assemble all external adapters and the shared service container.
    pub async fn build_services(&self, pool: sqlx::PgPool) -> Result<Services, String> {
        let storage = crate::storage::build_storage(&self.storage).await?;
        let scanner = crate::scanner::build_scanner(&self.scanner);
        let mailer = crate::mail::build_mailer(&self.mail)?;
        let hasher = std::sync::Arc::new(crate::security::Argon2Hasher::new());
        let rate_limiter: std::sync::Arc<dyn keepsafe_application::ports::RateLimiter> =
            match self.rate_limit_driver {
                RateLimitDriver::Memory => {
                    std::sync::Arc::new(crate::rate_limit::InMemoryRateLimiter::new(
                        self.max_login_attempts_per_email,
                        self.max_login_attempts_per_ip,
                    ))
                }
                RateLimitDriver::Postgres => {
                    std::sync::Arc::new(crate::rate_limit::PostgresRateLimiter::new(
                        pool.clone(),
                        self.max_login_attempts_per_email,
                        self.max_login_attempts_per_ip,
                    ))
                }
            };
        let breach_checker = match &self.hibp_base_url {
            Some(base_url) => {
                let checker = crate::breach::HibpChecker::new(base_url)?;
                Some(std::sync::Arc::new(checker)
                    as std::sync::Arc<
                        dyn keepsafe_application::ports::BreachedPasswordChecker,
                    >)
            }
            None => None,
        };
        Ok(Services {
            pool,
            storage,
            scanner,
            mailer,
            hasher,
            background: Default::default(),
            rate_limiter,
            breach_checker,
            config: std::sync::Arc::new(self.app_config()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn production_settings() -> Settings {
        let mut settings = Settings::for_tests(
            "postgres://keepsafe:secret@db.internal:5432/keepsafe?sslmode=verify-full".to_string(),
            &std::env::temp_dir(),
        );
        settings.app_env = "production".to_string();
        settings.public_base_url = "https://keepsafe.example".to_string();
        settings.cookie_secure = true;
        settings.cookie_name = "__Host-keepsafe_session".to_string();
        settings.storage = StorageSettings::S3 {
            bucket: "keepsafe-private".to_string(),
            region: "ap-southeast-3".to_string(),
            endpoint: None,
            access_key_id: "AKIAEXAMPLE".to_string(),
            secret_access_key: "secret-example".to_string(),
            force_path_style: false,
        };
        settings.scanner = ScannerSettings::ClamAv {
            addr: "clamav:3310".to_string(),
        };
        settings.mail = MailSettings::Resend {
            api_key: "re_example".to_string(),
            from: "KeepSafe <no-reply@example.test>".to_string(),
            base_url: "https://api.resend.com".to_string(),
        };
        settings.rate_limit_driver = RateLimitDriver::Postgres;
        settings
    }

    #[test]
    fn production_accepts_hardened_settings_with_shared_rate_limiter() {
        assert_eq!(production_settings().validate(), Ok(()));
    }

    #[test]
    fn production_rejects_process_local_rate_limiter() {
        let mut settings = production_settings();
        settings.rate_limit_driver = RateLimitDriver::Memory;
        let error = settings.validate().expect_err("memory limiter must fail");
        assert!(error.contains("RATE_LIMIT_DRIVER=postgres"), "{error}");
    }

    #[test]
    fn production_rejects_each_insecure_dependency() {
        let mut settings = production_settings();
        settings.cookie_secure = false;
        assert!(settings.validate().is_err());
        let mut settings = production_settings();
        settings.public_base_url = "http://keepsafe.example".to_string();
        assert!(settings.validate().is_err());
        let mut settings = production_settings();
        settings.storage = StorageSettings::Local {
            path: std::env::temp_dir(),
        };
        assert!(settings.validate().is_err());
        let mut settings = production_settings();
        settings.scanner = ScannerSettings::Builtin;
        assert!(settings.validate().is_err());
        let mut settings = production_settings();
        settings.mail = MailSettings::File {
            dir: std::env::temp_dir(),
        };
        assert!(settings.validate().is_err());
        let mut settings = production_settings();
        settings.database_url = "postgres://keepsafe:keepsafe@localhost:5432/keepsafe".to_string();
        assert!(settings.validate().is_err());
        let mut settings = production_settings();
        settings.database_url = "postgres://keepsafe:secret@db.internal/keepsafe".to_string();
        assert!(settings.validate().is_err());
        settings.database_url = "postgres://keepsafe:secret@postgres:5432/keepsafe".to_string();
        assert_eq!(settings.validate(), Ok(()));
    }

    #[test]
    fn retention_windows_must_stay_within_bounds() {
        for mutate in [
            (|s: &mut Settings| s.audit_retention_days = 6) as fn(&mut Settings),
            |s: &mut Settings| s.export_metadata_retention_days = 3651,
            |s: &mut Settings| s.deletion_request_retention_days = 0,
        ] {
            let mut settings = production_settings();
            mutate(&mut settings);
            let error = settings.validate().expect_err("out-of-range retention");
            assert!(error.contains("harus 7–3650"), "{error}");
        }
    }
}
