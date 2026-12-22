//! Account identity rules: email normalization and password policy.

use crate::ValidationIssue;

/// Minimum length for a single-factor password (NIST SP 800-63B-4).
pub const PASSWORD_MIN_CHARS: usize = 15;
/// Upper bound that keeps Argon2 work and request parsing bounded.
pub const PASSWORD_MAX_CHARS: usize = 256;
pub const EMAIL_MAX_CHARS: usize = 254;

/// Common passwords and phrases long enough to pass the length check.
/// The list is deliberately small and offline; production should supplement it
/// with a breached-password blocklist at registration/reset time.
const BLOCKED_PASSWORDS: &[&str] = &[
    "123456789012345",
    "1234567890123456",
    "12345678901234567890",
    "qwertyuiopasdfg",
    "qwertyuiopasdfgh",
    "qwertyuiopasdfghjkl",
    "asdfghjklzxcvbnm",
    "passwordpassword",
    "password12345678",
    "password123456789",
    "iloveyouiloveyou",
    "letmeinletmein",
    "welcomewelcomewelcome",
    "adminadminadminadmin",
    "keepsafekeepsafe",
    "keepsafe12345678",
    "sayangku12345678",
    "bismillah12345678",
    "indonesiaindonesia",
    "rahasia123456789",
    "akunbaru12345678",
    "superman12345678",
    "trustno1trustno1",
    "correcthorsebatterystaple",
];

/// Normalize an email for storage and uniqueness checks.
///
/// KeepSafe lowercases and trims only. It does not remove dots or `+suffix`
/// because those are provider-specific and naive normalization can merge two
/// different mailboxes.
pub fn normalize_email(input: &str) -> String {
    input.trim().to_lowercase()
}

pub fn validate_email(email: &str) -> Result<(), ValidationIssue> {
    let invalid = || ValidationIssue::new("email", "Masukkan alamat email yang valid.");
    if email.is_empty() || email.chars().count() > EMAIL_MAX_CHARS {
        return Err(invalid());
    }
    if email.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(invalid());
    }
    let mut parts = email.split('@');
    let (Some(local), Some(domain), None) = (parts.next(), parts.next(), parts.next()) else {
        return Err(invalid());
    };
    if local.is_empty() || local.len() > 64 || domain.is_empty() || domain.len() > 253 {
        return Err(invalid());
    }
    if local.starts_with('.') || local.ends_with('.') || local.contains("..") {
        return Err(invalid());
    }
    let local_ok = local
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "!#$%&'*+/=?^_`{|}~.-".contains(c));
    if !local_ok {
        return Err(invalid());
    }
    let labels: Vec<&str> = domain.split('.').collect();
    if labels.len() < 2 {
        return Err(invalid());
    }
    for label in &labels {
        if label.is_empty() || label.len() > 63 {
            return Err(invalid());
        }
        if label.starts_with('-') || label.ends_with('-') {
            return Err(invalid());
        }
        if !label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err(invalid());
        }
    }
    let tld = labels.last().copied().unwrap_or_default();
    if tld.len() < 2 || !tld.chars().all(|c| c.is_ascii_alphabetic()) {
        return Err(invalid());
    }
    Ok(())
}

/// Enforce the single-factor password baseline.
///
/// - 15 to 256 characters (spaces are accepted and count).
/// - No mandatory character-class composition.
/// - Rejects known common passwords and trivial single-character repetition.
pub fn validate_password(password: &str) -> Result<(), ValidationIssue> {
    let length = password.chars().count();
    if length < PASSWORD_MIN_CHARS {
        return Err(ValidationIssue::new(
            "password",
            format!(
                "Kata sandi minimal {PASSWORD_MIN_CHARS} karakter. Frasa panjang lebih mudah diingat."
            ),
        ));
    }
    if length > PASSWORD_MAX_CHARS {
        return Err(ValidationIssue::new(
            "password",
            format!("Kata sandi maksimal {PASSWORD_MAX_CHARS} karakter."),
        ));
    }
    if password.trim().is_empty() {
        return Err(ValidationIssue::new(
            "password",
            "Kata sandi tidak boleh hanya berisi spasi.",
        ));
    }
    let normalized = password.trim().to_lowercase();
    let collapsed: String = normalized.chars().filter(|c| !c.is_whitespace()).collect();
    if BLOCKED_PASSWORDS.contains(&normalized.as_str())
        || BLOCKED_PASSWORDS.contains(&collapsed.as_str())
        || collapsed
            .chars()
            .all(|c| c == collapsed.chars().next().unwrap_or_default())
    {
        return Err(ValidationIssue::new(
            "password",
            "Kata sandi ini terlalu mudah ditebak. Gunakan frasa unik yang tidak umum.",
        ));
    }
    Ok(())
}

/// Validate an IANA timezone name against the embedded chrono-tz-free allowlist.
///
/// KeepSafe supports a practical set of zones for its initial Indonesian and
/// regional audience. Unknown zones are rejected instead of being stored and
/// causing a database error during reminder evaluation.
pub fn validate_timezone(timezone: &str) -> Result<(), ValidationIssue> {
    if SUPPORTED_TIMEZONES.contains(&timezone) {
        Ok(())
    } else {
        Err(ValidationIssue::new(
            "timezone",
            "Zona waktu tidak didukung.",
        ))
    }
}

pub const DEFAULT_TIMEZONE: &str = "Asia/Jakarta";

pub const SUPPORTED_TIMEZONES: &[&str] = &[
    "Asia/Jakarta",
    "Asia/Makassar",
    "Asia/Jayapura",
    "Asia/Singapore",
    "Asia/Kuala_Lumpur",
    "Asia/Bangkok",
    "Asia/Tokyo",
    "Asia/Seoul",
    "Asia/Shanghai",
    "Asia/Kolkata",
    "Asia/Dubai",
    "Europe/London",
    "Europe/Amsterdam",
    "Europe/Berlin",
    "America/New_York",
    "America/Chicago",
    "America/Denver",
    "America/Los_Angeles",
    "Australia/Sydney",
    "Pacific/Auckland",
    "UTC",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn email_normalization_is_trim_and_lowercase_only() {
        assert_eq!(
            normalize_email("  User.Name+tag@Example.COM "),
            "user.name+tag@example.com"
        );
    }

    #[test]
    fn valid_emails_pass() {
        for email in ["a@example.com", "user.name+tag@sub.example.co.id", "x@y.io"] {
            assert!(validate_email(email).is_ok(), "{email} should be valid");
        }
    }

    #[test]
    fn invalid_emails_fail() {
        for email in [
            "",
            "plain",
            "a@b",
            "a@-b.com",
            "a..b@example.com",
            "a@example.c",
            "a b@example.com",
        ] {
            assert!(validate_email(email).is_err(), "{email} should be invalid");
        }
    }

    #[test]
    fn password_policy_accepts_long_passphrases_with_spaces() {
        assert!(validate_password("nota laptop biru di meja").is_ok());
        assert!(validate_password("correct horse battery staple!").is_ok());
    }

    #[test]
    fn password_policy_rejects_short_common_and_repeated_values() {
        assert!(validate_password("terlalu-pendek").is_err());
        assert!(validate_password("password123456789").is_err());
        assert!(validate_password("aaaaaaaaaaaaaaaa").is_err());
        assert!(validate_password(&"a".repeat(PASSWORD_MAX_CHARS + 1)).is_err());
    }

    #[test]
    fn timezone_validation_uses_supported_list() {
        assert!(validate_timezone("Asia/Jakarta").is_ok());
        assert!(validate_timezone("Mars/Olympus").is_err());
    }
}
