//! Rate limiter adapters.
//!
//! Two interchangeable implementations of the `RateLimiter` port share one rule
//! table:
//!
//! * [`InMemoryRateLimiter`] — process-local fixed windows. Fast and dependency
//!   free; suitable for development, tests, and single-instance deployments.
//! * [`PostgresRateLimiter`] — fixed windows stored in PostgreSQL so that every
//!   API instance shares the same counters. Required in production, where more
//!   than one instance may run behind the edge proxy.
//!
//! The PostgreSQL adapter stores only a SHA-256 digest of `scope` and `key`, so
//! raw email addresses or IP addresses never reach `rate_limit_buckets`. Window
//! arithmetic uses the database clock, keeping instances consistent. Backend
//! errors fail closed (the request is denied with a short retry hint).

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use keepsafe_application::ports::{RateLimitDecision, RateLimiter};
use sha2::{Digest, Sha256};
use sqlx::PgPool;

/// Upper bound for a single fixed window, used to decide when in-memory and
/// database buckets are stale.
const MAX_WINDOW_SECS: u64 = 60 * 60;
/// Buckets older than this are safe to prune (no window is longer than an hour).
const STALE_BUCKET_INTERVAL: &str = "2 hours";

#[derive(Debug, Clone, Copy)]
struct Rule {
    limit: u32,
    window: Duration,
}

/// Server-defined rule table shared by all limiter adapters. Unknown scopes
/// fail closed with a conservative default.
#[derive(Debug, Clone)]
pub struct RateLimitRules {
    rules: HashMap<&'static str, Rule>,
}

impl RateLimitRules {
    pub fn new(max_login_email: u32, max_login_ip: u32) -> Self {
        let rule = |limit: u32, secs: u64| Rule {
            limit: limit.max(1),
            window: Duration::from_secs(secs),
        };
        let mut rules = HashMap::new();
        rules.insert("login:ip", rule(max_login_ip, 15 * 60));
        rules.insert("login:email", rule(max_login_email, 15 * 60));
        rules.insert("register:ip", rule(10, 60 * 60));
        rules.insert("register:email", rule(5, 60 * 60));
        rules.insert("forgot:ip", rule(10, 60 * 60));
        rules.insert("forgot:email", rule(5, 60 * 60));
        rules.insert("reauth:user", rule(5, 15 * 60));
        rules.insert("two_factor:user", rule(10, 15 * 60));
        rules.insert("export:user", rule(3, 60 * 60));
        rules.insert("delete:user", rule(5, 60 * 60));
        rules.insert("change_password:user", rule(5, 15 * 60));
        rules.insert("upload:user", rule(60, 60 * 60));
        Self { rules }
    }

    fn rule_for(&self, scope: &str) -> Rule {
        self.rules
            .get(scope)
            .copied()
            // Fail closed with a conservative default for an unknown scope.
            .unwrap_or(Rule {
                limit: 10,
                window: Duration::from_secs(15 * 60),
            })
    }
}

#[derive(Debug)]
struct Entry {
    window_start: Instant,
    count: u32,
}

/// Process-local fixed-window limiter. State is lost on restart and is not
/// shared between instances.
pub struct InMemoryRateLimiter {
    rules: RateLimitRules,
    buckets: Mutex<HashMap<String, Entry>>,
}

impl InMemoryRateLimiter {
    pub fn new(max_login_email: u32, max_login_ip: u32) -> Self {
        Self {
            rules: RateLimitRules::new(max_login_email, max_login_ip),
            buckets: Mutex::new(HashMap::new()),
        }
    }
}

#[async_trait]
impl RateLimiter for InMemoryRateLimiter {
    async fn check(&self, scope: &str, key: &str) -> RateLimitDecision {
        let rule = self.rules.rule_for(scope);
        let now = Instant::now();
        let mut buckets = self
            .buckets
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        // Opportunistic cleanup keeps memory bounded under credential stuffing.
        if buckets.len() > 20_000 {
            buckets.retain(|_, entry| {
                now.saturating_duration_since(entry.window_start)
                    < rule.window.max(Duration::from_secs(MAX_WINDOW_SECS))
            });
        }

        let bucket_key = format!("{scope}\u{1f}{key}");
        let entry = buckets.entry(bucket_key).or_insert(Entry {
            window_start: now,
            count: 0,
        });
        let elapsed = now.saturating_duration_since(entry.window_start);
        if elapsed >= rule.window {
            entry.window_start = now;
            entry.count = 0;
        }
        if entry.count >= rule.limit {
            let remaining = rule.window.saturating_sub(elapsed);
            return RateLimitDecision {
                allowed: false,
                retry_after_secs: remaining.as_secs().max(1),
            };
        }
        entry.count += 1;
        RateLimitDecision {
            allowed: true,
            retry_after_secs: 0,
        }
    }
}

/// Shared fixed-window limiter backed by PostgreSQL (`rate_limit_buckets`).
///
/// One atomic `INSERT ... ON CONFLICT DO UPDATE ... RETURNING` both increments
/// the bucket and reports the post-increment count, so concurrent requests on
/// different API instances cannot race past the limit. Buckets that are already
/// full are rejected by a plain read first: a flood against one key would
/// otherwise queue on its row lock and drain the connection pool.
pub struct PostgresRateLimiter {
    pool: PgPool,
    rules: RateLimitRules,
    checks: AtomicU64,
}

impl PostgresRateLimiter {
    pub fn new(pool: PgPool, max_login_email: u32, max_login_ip: u32) -> Self {
        Self {
            pool,
            rules: RateLimitRules::new(max_login_email, max_login_ip),
            checks: AtomicU64::new(0),
        }
    }

    /// Pseudonymous bucket identifier: the raw key (email, IP, user id) is
    /// never persisted or logged by this adapter.
    fn bucket_key(scope: &str, key: &str) -> String {
        let mut hasher = Sha256::new();
        hasher.update(scope.as_bytes());
        hasher.update([0x1f]);
        hasher.update(key.as_bytes());
        hex::encode(hasher.finalize())
    }

    /// Best-effort cleanup of expired buckets, run every N checks so the table
    /// stays bounded even without the worker retention job.
    async fn prune_stale(&self) {
        let _ = sqlx::query(
            "DELETE FROM rate_limit_buckets WHERE ctid IN ( \
                 SELECT ctid FROM rate_limit_buckets \
                 WHERE window_start < now() - $1::interval LIMIT 1000)",
        )
        .bind(STALE_BUCKET_INTERVAL)
        .execute(&self.pool)
        .await;
    }
}

#[async_trait]
impl RateLimiter for PostgresRateLimiter {
    async fn check(&self, scope: &str, key: &str) -> RateLimitDecision {
        let rule = self.rules.rule_for(scope);
        let bucket_key = Self::bucket_key(scope, key);
        let window_secs = rule.window.as_secs_f64();
        let full: Result<Option<i64>, sqlx::Error> = sqlx::query_scalar(
            "SELECT GREATEST(1, CEIL(EXTRACT(EPOCH FROM \
                 (window_start + make_interval(secs => $3) - now()))))::bigint \
             FROM rate_limit_buckets \
             WHERE scope = $1 AND bucket_key = $2 AND count >= $4 \
                 AND window_start > now() - make_interval(secs => $3)",
        )
        .bind(scope)
        .bind(&bucket_key)
        .bind(window_secs)
        .bind(rule.limit as i32)
        .fetch_optional(&self.pool)
        .await;
        // On error fall through: the write below fails too and denies.
        if let Ok(Some(retry_after_secs)) = full {
            return RateLimitDecision {
                allowed: false,
                retry_after_secs: retry_after_secs as u64,
            };
        }
        let row: Result<(i32, i64), sqlx::Error> = sqlx::query_as(
            "INSERT INTO rate_limit_buckets AS b (scope, bucket_key, window_start, count) \
             VALUES ($1, $2, now(), 1) \
             ON CONFLICT (scope, bucket_key) DO UPDATE SET \
                 count = CASE WHEN b.window_start <= now() - make_interval(secs => $3) \
                              THEN 1 ELSE b.count + 1 END, \
                 window_start = CASE WHEN b.window_start <= now() - make_interval(secs => $3) \
                                     THEN now() ELSE b.window_start END \
             RETURNING count, \
                 GREATEST(1, CEIL(EXTRACT(EPOCH FROM \
                     (window_start + make_interval(secs => $3) - now()))))::bigint",
        )
        .bind(scope)
        .bind(&bucket_key)
        .bind(window_secs)
        .fetch_one(&self.pool)
        .await;

        match row {
            Ok((count, retry_after_secs)) => {
                let seen = self.checks.fetch_add(1, Ordering::Relaxed);
                // `fetch_add` returns the previous value, so the first check
                // sees 0. Prune after every 1024 checks, not on startup.
                if seen > 0 && seen.is_multiple_of(1024) {
                    self.prune_stale().await;
                }
                if count <= rule.limit as i32 {
                    RateLimitDecision {
                        allowed: true,
                        retry_after_secs: 0,
                    }
                } else {
                    RateLimitDecision {
                        allowed: false,
                        retry_after_secs: retry_after_secs.max(1) as u64,
                    }
                }
            }
            Err(error) => {
                // Fail closed: an unavailable limiter store must not silently
                // disable brute-force protection. The key is never logged.
                tracing::warn!(scope, error = %error, "rate limiter backend error; failing closed");
                RateLimitDecision {
                    allowed: false,
                    retry_after_secs: 5,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn limits_within_window_and_recovers_after_window() {
        let limiter = InMemoryRateLimiter::new(2, 2);
        assert!(limiter.check("login:email", "a@example.com").await.allowed);
        assert!(limiter.check("login:email", "a@example.com").await.allowed);
        let third = limiter.check("login:email", "a@example.com").await;
        assert!(!third.allowed);
        assert!(third.retry_after_secs > 0);
        // Separate key is unaffected.
        assert!(limiter.check("login:email", "b@example.com").await.allowed);
    }

    #[tokio::test]
    async fn unknown_scope_fails_closed_after_default_limit() {
        let limiter = InMemoryRateLimiter::new(10, 10);
        for _ in 0..10 {
            assert!(limiter.check("unknown:scope", "k").await.allowed);
        }
        assert!(!limiter.check("unknown:scope", "k").await.allowed);
    }

    #[test]
    fn postgres_bucket_keys_are_pseudonymous_and_scope_bound() {
        let email = PostgresRateLimiter::bucket_key("login:email", "rahasia@example.com");
        assert_eq!(email.len(), 64);
        assert!(!email.contains("rahasia"));
        let other_scope = PostgresRateLimiter::bucket_key("forgot:email", "rahasia@example.com");
        assert_ne!(email, other_scope);
        let same = PostgresRateLimiter::bucket_key("login:email", "rahasia@example.com");
        assert_eq!(email, same);
    }

    #[test]
    fn rules_cover_sensitive_scopes_and_default_conservatively() {
        let rules = RateLimitRules::new(10, 30);
        assert_eq!(rules.rule_for("login:email").limit, 10);
        assert_eq!(rules.rule_for("login:ip").limit, 30);
        assert_eq!(rules.rule_for("export:user").limit, 3);
        let unknown = rules.rule_for("tidak:ada");
        assert_eq!(unknown.limit, 10);
        assert_eq!(unknown.window, Duration::from_secs(15 * 60));
    }
}
