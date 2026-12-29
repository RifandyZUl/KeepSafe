//! Argon2id password hashing.
//!
//! Parameters follow the OWASP baseline (`Argon2id`, 19 MiB, t=2, p=1) and must
//! be re-benchmarked on the deployment hardware before launch. Hashing runs on
//! Tokio's blocking pool so it never stalls an async worker thread, a few at a
//! time so a burst of sign-ins cannot exhaust memory.

use std::sync::Arc;

use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher as _, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use async_trait::async_trait;
use keepsafe_application::ports::{HashError, PasswordHasher};
use tokio::sync::Semaphore;

/// Every running hash holds 19 MiB; the rest wait their turn.
const MAX_CONCURRENT_HASHES: usize = 4;

#[derive(Clone)]
pub struct Argon2Hasher {
    algorithm: Algorithm,
    version: Version,
    params: Params,
    slots: Arc<Semaphore>,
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
            slots: Arc::new(Semaphore::new(MAX_CONCURRENT_HASHES)),
        }
    }

    fn argon2(&self) -> Argon2<'_> {
        Argon2::new(self.algorithm, self.version, self.params.clone())
    }

    async fn run<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Self) -> Result<T, HashError> + Send + 'static,
    ) -> Result<T, HashError> {
        let slot = self.slots.clone().acquire_owned().await;
        let slot = slot.map_err(|_| HashError::Busy)?;
        let hasher = self.clone();
        tokio::task::spawn_blocking(move || {
            // Held here, not by the caller: a dropped request does not stop its hash.
            let _slot = slot;
            work(&hasher)
        })
        .await
        .map_err(|_| HashError::Busy)?
    }
}

#[async_trait]
impl PasswordHasher for Argon2Hasher {
    async fn hash(&self, password: String) -> Result<String, HashError> {
        self.run(move |hasher| {
            let salt = SaltString::generate(&mut OsRng);
            hasher
                .argon2()
                .hash_password(password.as_bytes(), &salt)
                .map(|hash| hash.to_string())
                .map_err(|_| HashError::Hash)
        })
        .await
    }

    async fn verify(&self, password: String, encoded_hash: String) -> Result<bool, HashError> {
        self.run(move |hasher| {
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
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use super::*;

    #[tokio::test]
    async fn hashes_beyond_the_limit_wait_their_turn() {
        let hasher = Argon2Hasher::new();
        let running = Arc::new(AtomicUsize::new(0));
        let jobs: Vec<_> = (0..MAX_CONCURRENT_HASHES * 3)
            .map(|_| {
                let (hasher, running) = (hasher.clone(), running.clone());
                tokio::spawn(async move {
                    let work = move |_: &Argon2Hasher| {
                        let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                        std::thread::sleep(Duration::from_millis(20));
                        running.fetch_sub(1, Ordering::SeqCst);
                        Ok(now)
                    };
                    hasher.run(work).await
                })
            })
            .collect();
        for job in jobs {
            let running = job.await.expect("join").expect("every job finishes");
            assert!(running <= MAX_CONCURRENT_HASHES);
        }
    }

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
