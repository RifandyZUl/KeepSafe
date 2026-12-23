//! Breached-password lookup via the Have I Been Pwned range API.
//!
//! k-anonymity: only the first five hex characters of the SHA-1 digest leave the
//! process; the suffix is compared locally. SHA-1 is the API's lookup key, not a
//! storage hash (passwords are stored with Argon2id).

use std::time::Duration;

use async_trait::async_trait;
use keepsafe_application::ports::{BreachCheckError, BreachedPasswordChecker};
use sha1::{Digest, Sha1};

pub struct HibpChecker {
    client: reqwest::Client,
    base_url: String,
}

impl HibpChecker {
    pub fn new(base_url: &str) -> Result<Self, String> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(3))
            .user_agent("password-breach-check")
            .build()
            .map_err(|_| "tidak dapat membuat HTTP client HIBP".to_string())?;
        Ok(Self {
            client,
            base_url: base_url.trim_end_matches('/').to_string(),
        })
    }
}

#[async_trait]
impl BreachedPasswordChecker for HibpChecker {
    async fn is_breached(&self, password: &str) -> Result<bool, BreachCheckError> {
        let digest = hex::encode_upper(Sha1::digest(password.as_bytes()));
        let (prefix, suffix) = digest.split_at(5);
        // `without_url`: the hash prefix must not reach the logs.
        let failed = |error: reqwest::Error| BreachCheckError(error.without_url().to_string());
        let body = self
            .client
            .get(format!("{}/range/{prefix}", self.base_url))
            // Pads the response so its size does not reveal the prefix.
            .header("Add-Padding", "true")
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(failed)?
            .text()
            .await
            .map_err(failed)?;
        Ok(contains_suffix(&body, suffix))
    }
}

/// Lines are `SUFFIX:COUNT`; padding entries carry a count of zero.
fn contains_suffix(body: &str, suffix: &str) -> bool {
    body.lines()
        .filter_map(|line| line.trim().split_once(':'))
        .any(|(candidate, count)| candidate.eq_ignore_ascii_case(suffix) && count != "0")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_suffix_and_ignores_padding() {
        let body = "AAAA:3\r\nBBBB:0\r\n";
        assert!(contains_suffix(body, "AAAA"));
        assert!(!contains_suffix(body, "BBBB"));
        assert!(!contains_suffix(body, "CCCC"));
    }
}
