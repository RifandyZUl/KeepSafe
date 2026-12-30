//! Identity, session, and credential-recovery use cases.

use chrono::{Duration, NaiveDate, Utc};
use keepsafe_domain::user::{
    DEFAULT_TIMEZONE, normalize_email, validate_email, validate_password, validate_timezone,
};
use sqlx::PgPool;
use uuid::Uuid;

use crate::audit;
use crate::context::Services;
use crate::dto::{
    ChangePasswordInput, ForgotPasswordInput, LoginInput, LoginOutcome, RegisterInput,
    ResetPasswordInput, RevokeSessionsInput, SessionView, UserView, VerifyEmailInput,
};
use crate::error::AppError;
use crate::two_factor;
use crate::util::{generate_token, sha256_bytes};
use crate::worker::mail::{self, AccountMail};

const INVITE_TOKEN_TTL_DAYS: i64 = 3;

/// Authenticated request context derived from a server-side session.
#[derive(Debug, Clone)]
pub struct AuthContext {
    pub user_id: Uuid,
    pub session_id: Uuid,
    pub email: String,
    pub timezone: String,
    pub expires_at: chrono::DateTime<Utc>,
}

#[derive(Debug, sqlx::FromRow)]
struct UserRow {
    id: Uuid,
    email: String,
    password_hash: String,
    email_verified_at: Option<chrono::DateTime<Utc>>,
    timezone: String,
    last_login_at: Option<chrono::DateTime<Utc>>,
    created_at: chrono::DateTime<Utc>,
    totp_enabled_at: Option<chrono::DateTime<Utc>>,
}

impl UserRow {
    fn into_view(self) -> UserView {
        UserView {
            id: self.id,
            email: self.email,
            timezone: self.timezone,
            email_verified_at: self.email_verified_at,
            last_login_at: self.last_login_at,
            created_at: self.created_at,
            two_factor: self.totp_enabled_at.is_some(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevocationResult {
    Specific { revoked_current: bool },
    All,
}

/// Evaluate today's calendar date in an IANA time zone using PostgreSQL's
/// timezone database, avoiding a second timezone crate in the API binary.
pub async fn today_in_timezone(pool: &PgPool, timezone: &str) -> Result<NaiveDate, AppError> {
    let today: NaiveDate = sqlx::query_scalar("SELECT (now() AT TIME ZONE $1)::date")
        .bind(timezone)
        .fetch_one(pool)
        .await?;
    Ok(today)
}

/// Register a new account.
///
/// The public response is always generic. Existing verified emails are not
/// re-registered and no email is sent to them. Unverified accounts receive a
/// fresh one-time token. The worker retries the mail when the first attempt fails.
pub async fn register(
    services: &Services,
    input: RegisterInput,
    client_ip: &str,
    request_id: &str,
) -> Result<(), AppError> {
    if !services.config.allow_registration {
        return Err(AppError::forbidden(
            "Pendaftaran akun baru sedang ditutup oleh pengelola.",
        ));
    }
    let email = normalize_email(&input.email);
    let timezone = input
        .timezone
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(DEFAULT_TIMEZONE)
        .to_string();

    let mut issues = Vec::new();
    if let Err(issue) = validate_email(&email) {
        issues.push(issue);
    }
    if let Err(issue) = validate_password(&input.password) {
        issues.push(issue);
    }
    if let Err(issue) = validate_timezone(&timezone) {
        issues.push(issue);
    }
    if !issues.is_empty() {
        return Err(AppError::validation(issues));
    }

    services
        .enforce_rate_limit("register:ip", client_ip)
        .await?;
    services
        .enforce_rate_limit("register:email", &email)
        .await?;
    // Before the account lookup, so the answer never depends on whether the
    // email is already registered.
    services
        .reject_breached_password("password", &input.password)
        .await?;

    // Hashing and everything after it are the same for every address, and the
    // rest runs after the response, so its timing cannot reveal an account.
    let password_hash = services
        .hasher
        .hash(input.password)
        .await
        .map_err(|error| AppError::internal("password hash", error))?;
    let task_services = services.clone();
    let request_id = request_id.to_string();
    services.background.spawn(async move {
        // Failures are logged where the `AppError` is built.
        let _ = finish_registration(
            &task_services,
            &email,
            &password_hash,
            &timezone,
            &request_id,
        )
        .await;
    });
    Ok(())
}

async fn finish_registration(
    services: &Services,
    email: &str,
    password_hash: &str,
    timezone: &str,
    request_id: &str,
) -> Result<(), AppError> {
    let existing: Option<(Uuid, Option<chrono::DateTime<Utc>>)> =
        sqlx::query_as("SELECT id, email_verified_at FROM users WHERE email = $1")
            .bind(email)
            .fetch_optional(&services.pool)
            .await?;
    let mut tx = services.pool.begin().await?;
    let user_id = match existing {
        // Never send a verification link to an already-verified address.
        Some((_, Some(_))) => return Ok(()),
        Some((user_id, None)) => {
            mail::revoke_tokens(&mut tx, user_id, "email_verify").await?;
            // The latest registration wins: a stranger who registered this
            // address first must not keep their password on it.
            let updated = sqlx::query(
                "UPDATE users SET password_hash = $2, timezone = $3, updated_at = now() \
                 WHERE id = $1 AND email_verified_at IS NULL AND deleted_at IS NULL",
            )
            .bind(user_id)
            .bind(password_hash)
            .bind(timezone)
            .execute(&mut *tx)
            .await?;
            if updated.rows_affected() == 0 {
                return Ok(());
            }
            user_id
        }
        None => sqlx::query_scalar(
            "INSERT INTO users (email, password_hash, timezone) VALUES ($1, $2, $3) RETURNING id",
        )
        .bind(email)
        .bind(password_hash)
        .bind(timezone)
        .fetch_one(&mut *tx)
        .await?,
    };
    let event_id = mail::enqueue(&mut tx, user_id, AccountMail::Verify).await?;
    tx.commit().await?;

    if existing.is_none() {
        audit::record(
            &services.pool,
            Some(user_id),
            "auth.register_requested",
            Some("user"),
            Some(user_id),
            Some(request_id),
            "success",
        )
        .await;
    }

    mail::send_now(services, event_id, user_id, AccountMail::Verify).await;
    Ok(())
}

/// Consume a one-time email verification token.
///
/// The password from the latest registration is required too. Otherwise a
/// stranger could register someone else's address and have the owner activate
/// it, with the stranger's password, by opening the link.
pub async fn verify_email(
    services: &Services,
    input: VerifyEmailInput,
    client_ip: &str,
    request_id: &str,
) -> Result<(), AppError> {
    let token = input.token.trim();
    if token.is_empty() || token.len() > 256 {
        return Err(AppError::invalid_token());
    }
    services.enforce_rate_limit("login:ip", client_ip).await?;
    let hash = sha256_bytes(token.as_bytes());
    let password_hash: Option<String> = sqlx::query_scalar(
        "SELECT u.password_hash FROM auth_tokens t JOIN users u ON u.id = t.user_id \
         WHERE t.token_hash = $1 AND t.purpose = 'email_verify' AND t.used_at IS NULL \
           AND t.expires_at > now() AND u.deleted_at IS NULL",
    )
    .bind(&hash)
    .fetch_optional(&services.pool)
    .await?;
    let password_hash = password_hash.ok_or_else(AppError::invalid_token)?;
    // A mistyped password leaves the link usable.
    if !services
        .hasher
        .verify(input.password, password_hash)
        .await
        .map_err(|error| AppError::internal("password verify", error))?
    {
        return Err(AppError::validation_one(
            "password",
            "Kata sandi tidak sama dengan pendaftaran terakhir. Coba lagi atau daftar ulang.",
        ));
    }

    // Re-registering marks the token used, so the password checked above is
    // still the current one when this succeeds.
    let mut tx = services.pool.begin().await?;
    let user_id: Option<Uuid> = sqlx::query_scalar(
        "UPDATE auth_tokens SET used_at = now() \
         WHERE token_hash = $1 AND purpose = 'email_verify' AND used_at IS NULL AND expires_at > now() \
         RETURNING user_id",
    )
    .bind(&hash)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(user_id) = user_id else {
        return Err(AppError::invalid_token());
    };
    let updated = sqlx::query(
        "UPDATE users SET email_verified_at = COALESCE(email_verified_at, now()), updated_at = now() \
         WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(user_id)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(AppError::invalid_token());
    }
    tx.commit().await?;

    audit::record(
        &services.pool,
        Some(user_id),
        "auth.email_verified",
        Some("user"),
        Some(user_id),
        Some(request_id),
        "success",
    )
    .await;
    Ok(())
}

/// Authenticate with email and password and create an opaque server-side session.
pub async fn login(
    services: &Services,
    input: LoginInput,
    client_ip: &str,
    request_id: &str,
) -> Result<LoginOutcome, AppError> {
    services.enforce_rate_limit("login:ip", client_ip).await?;
    let email = normalize_email(&input.email);
    if validate_email(&email).is_err() {
        // Equalize work with the "unknown account" path below.
        let _ = services.hasher.hash(input.password).await;
        return Err(AppError::invalid_credentials());
    }
    services.enforce_rate_limit("login:email", &email).await?;

    let user: Option<UserRow> = sqlx::query_as(
        "SELECT id, email, password_hash, email_verified_at, timezone, last_login_at, created_at, totp_enabled_at \
         FROM users WHERE email = $1 AND deleted_at IS NULL",
    )
    .bind(&email)
    .fetch_optional(&services.pool)
    .await?;

    let Some(user) = user else {
        // Unknown account: perform comparable hashing work, then fail generically.
        let _ = services.hasher.hash(input.password).await;
        audit::record(
            &services.pool,
            None,
            "auth.login",
            Some("user"),
            None,
            Some(request_id),
            "denied",
        )
        .await;
        return Err(AppError::invalid_credentials());
    };

    let verified = services
        .hasher
        .verify(input.password, user.password_hash.clone())
        .await
        .map_err(|error| AppError::internal("password verify", error))?;
    if !verified {
        audit::record(
            &services.pool,
            Some(user.id),
            "auth.login",
            Some("user"),
            Some(user.id),
            Some(request_id),
            "denied",
        )
        .await;
        return Err(AppError::invalid_credentials());
    }
    if user.email_verified_at.is_none() {
        return Err(AppError::new(
            crate::error::ErrorKind::Forbidden,
            "email_not_verified",
            "Verifikasi email Anda terlebih dahulu sebelum masuk.",
        ));
    }
    if user.totp_enabled_at.is_some() {
        let Some(code) = input.code.filter(|code| !code.trim().is_empty()) else {
            return Err(AppError::new(
                crate::error::ErrorKind::Unauthorized,
                "totp_required",
                "Masukkan kode 6 angka dari aplikasi autentikator Anda.",
            ));
        };
        if !two_factor::verify_code(&services.pool, user.id, &code).await? {
            audit::record(
                &services.pool,
                Some(user.id),
                "auth.login",
                Some("user"),
                Some(user.id),
                Some(request_id),
                "denied",
            )
            .await;
            return Err(AppError::new(
                crate::error::ErrorKind::Unauthorized,
                "totp_invalid",
                "Kode salah atau sudah dipakai. Tunggu kode berikutnya, lalu coba lagi.",
            ));
        }
    }

    let (session_token, token_hash) = generate_token();
    let now = Utc::now();
    let expires_at = now + Duration::hours(services.config.session_absolute_hours);
    let mut tx = services.pool.begin().await?;
    sqlx::query(
        "INSERT INTO sessions (user_id, token_hash, created_at, last_seen_at, expires_at) \
         VALUES ($1, $2, $3, $3, $4)",
    )
    .bind(user.id)
    .bind(&token_hash)
    .bind(now)
    .bind(expires_at)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE users SET last_login_at = $2, updated_at = $2 WHERE id = $1")
        .bind(user.id)
        .bind(now)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    audit::record(
        &services.pool,
        Some(user.id),
        "auth.login",
        Some("user"),
        Some(user.id),
        Some(request_id),
        "success",
    )
    .await;

    let mut view = user.into_view();
    view.last_login_at = Some(now);
    Ok(LoginOutcome {
        user: view,
        session_token,
        expires_at,
    })
}

/// Resolve a raw cookie token to a live session, updating `last_seen_at` lazily.
pub async fn authenticate_session(services: &Services, raw_token: &str) -> Option<AuthContext> {
    if raw_token.is_empty() || raw_token.len() > 256 {
        return None;
    }
    let hash = sha256_bytes(raw_token.as_bytes());
    let row: (Uuid, Uuid, String, String, chrono::DateTime<Utc>) = sqlx::query_as(
        "SELECT s.id, u.id, u.email, u.timezone, s.expires_at \
         FROM sessions s JOIN users u ON u.id = s.user_id \
         WHERE s.token_hash = $1 AND s.revoked_at IS NULL AND s.expires_at > now() \
           AND s.last_seen_at + make_interval(mins => $2::int) > now() \
           AND u.deleted_at IS NULL",
    )
    .bind(&hash)
    .bind(services.config.session_idle_minutes as i32)
    .fetch_optional(&services.pool)
    .await
    .ok()??;

    let (session_id, user_id, email, timezone, expires_at) = row;
    // Throttle writes: at most once per minute per session.
    let _ = sqlx::query(
        "UPDATE sessions SET last_seen_at = now() \
         WHERE id = $1 AND last_seen_at < now() - interval '60 seconds'",
    )
    .bind(session_id)
    .execute(&services.pool)
    .await;

    Some(AuthContext {
        user_id,
        session_id,
        email,
        timezone,
        expires_at,
    })
}

/// Revoke the session identified by a raw cookie token. Idempotent.
pub async fn logout(
    services: &Services,
    raw_token: Option<&str>,
    request_id: &str,
) -> Result<(), AppError> {
    let Some(raw_token) = raw_token.filter(|token| !token.is_empty() && token.len() <= 256) else {
        return Ok(());
    };
    let hash = sha256_bytes(raw_token.as_bytes());
    let user_id: Option<Uuid> = sqlx::query_scalar(
        "UPDATE sessions SET revoked_at = now() WHERE token_hash = $1 AND revoked_at IS NULL \
         RETURNING user_id",
    )
    .bind(&hash)
    .fetch_optional(&services.pool)
    .await?;
    if user_id.is_some() {
        audit::record(
            &services.pool,
            user_id,
            "auth.logout",
            Some("user"),
            user_id,
            Some(request_id),
            "success",
        )
        .await;
    }
    Ok(())
}

pub async fn me(services: &Services, auth: &AuthContext) -> Result<UserView, AppError> {
    let user: Option<UserRow> = sqlx::query_as(
        "SELECT id, email, password_hash, email_verified_at, timezone, last_login_at, created_at, totp_enabled_at \
         FROM users WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(auth.user_id)
    .fetch_optional(&services.pool)
    .await?;
    user.map(UserRow::into_view)
        .ok_or_else(AppError::unauthorized)
}

/// Request a password reset. Always returns `Ok(())` for valid requests so the
/// endpoint cannot be used to enumerate accounts.
pub async fn forgot_password(
    services: &Services,
    input: ForgotPasswordInput,
    client_ip: &str,
    request_id: &str,
) -> Result<(), AppError> {
    services.enforce_rate_limit("forgot:ip", client_ip).await?;
    let email = normalize_email(&input.email);
    if validate_email(&email).is_err() {
        return Ok(());
    }
    services.enforce_rate_limit("forgot:email", &email).await?;

    // After the response, so its timing cannot reveal whether the account exists.
    let task_services = services.clone();
    let request_id = request_id.to_string();
    services.background.spawn(async move {
        let _ = send_password_reset(&task_services, &email, &request_id).await;
    });
    Ok(())
}

async fn send_password_reset(
    services: &Services,
    email: &str,
    request_id: &str,
) -> Result<(), AppError> {
    let user: Option<(Uuid,)> = sqlx::query_as(
        "SELECT id FROM users WHERE email = $1 AND email_verified_at IS NOT NULL AND deleted_at IS NULL",
    )
    .bind(email)
    .fetch_optional(&services.pool)
    .await?;
    let Some((user_id,)) = user else {
        return Ok(());
    };

    let mut tx = services.pool.begin().await?;
    let event_id = mail::enqueue(&mut tx, user_id, AccountMail::Reset).await?;
    tx.commit().await?;

    audit::record(
        &services.pool,
        Some(user_id),
        "auth.password_reset_requested",
        Some("user"),
        Some(user_id),
        Some(request_id),
        "success",
    )
    .await;

    mail::send_now(services, event_id, user_id, AccountMail::Reset).await;
    Ok(())
}

/// Create an account for somebody (or find the one they have) and return a link
/// where they choose a password. For the person who runs the server, who hands the
/// link over personally; that replaces the check of the email address.
pub async fn invite(services: &Services, email: &str) -> Result<String, AppError> {
    let email = normalize_email(email);
    validate_email(&email).map_err(|issue| AppError::validation_one("email", issue.message))?;
    // Nobody knows this password, so only the link opens the account.
    let password_hash = services
        .hasher
        .hash(generate_token().0)
        .await
        .map_err(|error| AppError::internal("password hash", error))?;
    let mut tx = services.pool.begin().await?;
    let user_id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (email, password_hash) VALUES ($1, $2) \
         ON CONFLICT (email) DO UPDATE SET updated_at = now() RETURNING id",
    )
    .bind(&email)
    .bind(&password_hash)
    .fetch_one(&mut *tx)
    .await?;
    let token = mail::issue_token(
        &mut tx,
        user_id,
        "password_reset",
        Duration::days(INVITE_TOKEN_TTL_DAYS),
    )
    .await?;
    tx.commit().await?;
    audit::record(
        &services.pool,
        Some(user_id),
        "auth.invited",
        Some("user"),
        Some(user_id),
        Some("operator"),
        "success",
    )
    .await;
    Ok(services.link(&format!("/reset-password?token={token}")))
}

/// Password policy for forms whose input is named `new_password`.
fn validate_new_password(password: &str) -> Result<(), AppError> {
    validate_password(password)
        .map_err(|issue| AppError::validation_one("new_password", issue.message))
}

/// Consume a reset token, set a new password, and revoke every existing session.
pub async fn reset_password(
    services: &Services,
    input: ResetPasswordInput,
    request_id: &str,
) -> Result<(), AppError> {
    validate_new_password(&input.new_password)?;
    let token = input.token.trim();
    if token.is_empty() || token.len() > 256 {
        return Err(AppError::invalid_token());
    }
    let hash = sha256_bytes(token.as_bytes());
    // Only a live token may trigger the outbound breach lookup; it is consumed
    // atomically further down.
    let token_live: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM auth_tokens \
         WHERE token_hash = $1 AND purpose = 'password_reset' AND used_at IS NULL AND expires_at > now())",
    )
    .bind(&hash)
    .fetch_one(&services.pool)
    .await?;
    if !token_live {
        return Err(AppError::invalid_token());
    }
    services
        .reject_breached_password("new_password", &input.new_password)
        .await?;
    let new_hash = services
        .hasher
        .hash(input.new_password)
        .await
        .map_err(|error| AppError::internal("password hash", error))?;

    let mut tx = services.pool.begin().await?;
    let user_id: Option<Uuid> = sqlx::query_scalar(
        "UPDATE auth_tokens SET used_at = now() \
         WHERE token_hash = $1 AND purpose = 'password_reset' AND used_at IS NULL AND expires_at > now() \
         RETURNING user_id",
    )
    .bind(&hash)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(user_id) = user_id else {
        return Err(AppError::invalid_token());
    };
    let updated = sqlx::query(
        // The link reached the owner of the address, or the operator handed it over.
        "UPDATE users SET password_hash = $2, email_verified_at = COALESCE(email_verified_at, now()), \
             updated_at = now() \
         WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(user_id)
    .bind(&new_hash)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(AppError::invalid_token());
    }
    sqlx::query("UPDATE sessions SET revoked_at = now() WHERE user_id = $1 AND revoked_at IS NULL")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "UPDATE auth_tokens SET used_at = now() \
         WHERE user_id = $1 AND purpose = 'password_reset' AND used_at IS NULL",
    )
    .bind(user_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    audit::record(
        &services.pool,
        Some(user_id),
        "auth.password_reset",
        Some("user"),
        Some(user_id),
        Some(request_id),
        "success",
    )
    .await;
    Ok(())
}

/// Change password after verifying the current one; revoke all other sessions.
pub async fn change_password(
    services: &Services,
    auth: &AuthContext,
    input: ChangePasswordInput,
    request_id: &str,
) -> Result<(), AppError> {
    services
        .enforce_rate_limit("change_password:user", &auth.user_id.to_string())
        .await?;
    validate_new_password(&input.new_password)?;

    let current_hash: Option<String> =
        sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1 AND deleted_at IS NULL")
            .bind(auth.user_id)
            .fetch_optional(&services.pool)
            .await?;
    let Some(current_hash) = current_hash else {
        return Err(AppError::unauthorized());
    };
    let verified = services
        .hasher
        .verify(input.current_password, current_hash.clone())
        .await
        .map_err(|error| AppError::internal("password verify", error))?;
    if !verified {
        return Err(AppError::validation_one(
            "current_password",
            "Kata sandi saat ini tidak sesuai.",
        ));
    }
    let same = services
        .hasher
        .verify(input.new_password.clone(), current_hash)
        .await
        .map_err(|error| AppError::internal("password verify", error))?;
    if same {
        return Err(AppError::validation_one(
            "new_password",
            "Kata sandi baru harus berbeda dari kata sandi saat ini.",
        ));
    }
    services
        .reject_breached_password("new_password", &input.new_password)
        .await?;

    let new_hash = services
        .hasher
        .hash(input.new_password)
        .await
        .map_err(|error| AppError::internal("password hash", error))?;
    let mut tx = services.pool.begin().await?;
    sqlx::query("UPDATE users SET password_hash = $2, updated_at = now() WHERE id = $1")
        .bind(auth.user_id)
        .bind(&new_hash)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "UPDATE sessions SET revoked_at = now() \
         WHERE user_id = $1 AND id <> $2 AND revoked_at IS NULL",
    )
    .bind(auth.user_id)
    .bind(auth.session_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    audit::record(
        &services.pool,
        Some(auth.user_id),
        "auth.password_changed",
        Some("user"),
        Some(auth.user_id),
        Some(request_id),
        "success",
    )
    .await;
    Ok(())
}

type SessionRow = (
    Uuid,
    chrono::DateTime<Utc>,
    chrono::DateTime<Utc>,
    chrono::DateTime<Utc>,
);

/// List live sessions (not revoked, not expired, not idle) for the current user.
pub async fn list_sessions(
    services: &Services,
    auth: &AuthContext,
) -> Result<Vec<SessionView>, AppError> {
    let rows: Vec<SessionRow> = sqlx::query_as(
        "SELECT id, created_at, last_seen_at, expires_at FROM sessions \
             WHERE user_id = $1 AND revoked_at IS NULL AND expires_at > now() \
               AND last_seen_at + make_interval(mins => $2::int) > now() \
             ORDER BY last_seen_at DESC",
    )
    .bind(auth.user_id)
    .bind(services.config.session_idle_minutes as i32)
    .fetch_all(&services.pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, created_at, last_seen_at, expires_at)| SessionView {
            id,
            created_at,
            last_seen_at,
            expires_at,
            current: id == auth.session_id,
        })
        .collect())
}

/// Revoke one owned session or all sessions of the current user.
pub async fn revoke_sessions(
    services: &Services,
    auth: &AuthContext,
    input: RevokeSessionsInput,
    request_id: &str,
) -> Result<RevocationResult, AppError> {
    if input.all == Some(true) {
        sqlx::query(
            "UPDATE sessions SET revoked_at = now() WHERE user_id = $1 AND revoked_at IS NULL",
        )
        .bind(auth.user_id)
        .execute(&services.pool)
        .await?;
        audit::record(
            &services.pool,
            Some(auth.user_id),
            "auth.sessions_revoked_all",
            Some("user"),
            Some(auth.user_id),
            Some(request_id),
            "success",
        )
        .await;
        return Ok(RevocationResult::All);
    }

    let Some(session_id) = input.session_id else {
        return Err(AppError::validation_one(
            "session_id",
            "Sertakan session_id atau all=true.",
        ));
    };
    // Owner-scoped update: another user's session ID affects zero rows and is
    // reported as a generic 404, never as a distinguishable permission error.
    let result = sqlx::query(
        "UPDATE sessions SET revoked_at = now() \
         WHERE id = $1 AND user_id = $2 AND revoked_at IS NULL",
    )
    .bind(session_id)
    .bind(auth.user_id)
    .execute(&services.pool)
    .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::not_found());
    }
    audit::record(
        &services.pool,
        Some(auth.user_id),
        "auth.session_revoked",
        Some("session"),
        Some(session_id),
        Some(request_id),
        "success",
    )
    .await;
    Ok(RevocationResult::Specific {
        revoked_current: session_id == auth.session_id,
    })
}

/// Re-authenticate the current user for sensitive operations (export, delete).
pub async fn reauthenticate(
    services: &Services,
    auth: &AuthContext,
    password: String,
    scope: &str,
) -> Result<(), AppError> {
    services
        .enforce_rate_limit(scope, &auth.user_id.to_string())
        .await?;
    let hash: Option<String> =
        sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1 AND deleted_at IS NULL")
            .bind(auth.user_id)
            .fetch_optional(&services.pool)
            .await?;
    let Some(hash) = hash else {
        return Err(AppError::unauthorized());
    };
    let verified = services
        .hasher
        .verify(password, hash)
        .await
        .map_err(|error| AppError::internal("password verify", error))?;
    if verified {
        Ok(())
    } else {
        Err(AppError::validation_one(
            "password",
            "Kata sandi tidak sesuai.",
        ))
    }
}
