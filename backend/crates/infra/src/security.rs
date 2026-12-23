//! Argon2id password hashing.
//!
//! Parameters follow the OWASP baseline (`Argon2id`, 19 MiB, t=2, p=1) and must
//! be re-benchmarked on the deployment hardware before launch. Hashing runs on
//! Tokio's blocking pool so it never stalls an async worker thread.

use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher as _, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use async_trait::async_trait;
use keepsafe_application::ports::{HashError, PasswordHasher};

#[derive(Clone)]
pub struct Argon2Hasher {
    algorithm: Algorithm,
    version: Version,
    params: Params,
}

impl Default for Argon2Hasher {
    fn default() -> Self {
        Self::new()
    }
}

impl Argon2Hasher {
    pub fn new() -> Self {
        // 19 MiB = 19456 KiB, 2 iterations, 1 lane.
        let params = Params::new(19_456, 2, 1, None).expect("valid Argon2id parameters");
        Self {
            algorithm: Algorithm::Argon2id,
            version: Version::V0x13,
            params,
        }
    }

    fn argon2(&self) -> Argon2<'_> {
        Argon2::new(self.algorithm, self.version, self.params.clone())
    }
}

#[async_trait]
impl PasswordHasher for Argon2Hasher {
    async fn hash(&self, password: String) -> Result<String, HashError> {
        let hasher = Argon2Hasher {
            algorithm: self.algorithm,
            version: self.version,
            params: self.params.clone(),
        };
        tokio::task::spawn_blocking(move || {
            let salt = SaltString::generate(&mut OsRng);
            hasher
                .argon2()
                .hash_password(password.as_bytes(), &salt)
                .map(|hash| hash.to_string())
                .map_err(|_| HashError::Hash)
        })
        .await
        .map_err(|_| HashError::Busy)?
    }

    async fn verify(&self, password: String, encoded_hash: String) -> Result<bool, HashError> {
        let hasher = Argon2Hasher {
            algorithm: self.algorithm,
            version: self.version,
            params: self.params.clone(),
        };
        tokio::task::spawn_blocking(move || {
            let parsed = PasswordHash::new(&encoded_hash).map_err(|_| HashError::Hash)?;
            match hasher
                .argon2()
                .verify_password(password.as_bytes(), &parsed)
            {
                Ok(()) => Ok(true),
                Err(argon2::password_hash::Error::Password) => Ok(false),
                Err(_) => Err(HashError::Hash),
            }
        })
        .await
        .map_err(|_| HashError::Busy)?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn hash_and_verify_round_trip() {
        let hasher = Argon2Hasher::new();
        let hash = hasher
            .hash("frasa sandi yang panjang".to_string())
            .await
            .expect("hash");
        assert!(hash.starts_with("$argon2id$"));
        assert!(!hash.contains("frasa sandi"));
        assert!(
            hasher
                .verify("frasa sandi yang panjang".to_string(), hash.clone())
                .await
                .expect("verify")
        );
        assert!(
            !hasher
                .verify("frasa lain yang juga panjang".to_string(), hash)
                .await
                .expect("verify mismatch")
        );
    }

    #[tokio::test]
    async fn invalid_hash_is_an_error_not_a_match() {
        let hasher = Argon2Hasher::new();
        assert!(
            hasher
                .verify(
                    "apa saja yang panjang".to_string(),
                    "disabled:abc".to_string()
                )
                .await
                .is_err()
        );
    }
}
