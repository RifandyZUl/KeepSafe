use axum::http::{Method, StatusCode};
use keepsafe_application::ports::RateLimiter;
use keepsafe_infra::db;
use keepsafe_infra::rate_limit::PostgresRateLimiter;
use keepsafe_infra::settings::{RateLimitDriver, Settings};
use serde_json::json;
use uuid::Uuid;

use crate::common::{MIGRATED, Opts, build_test_app, database_url, send};

#[tokio::test]
async fn login_rate_limit_returns_429_with_retry_after() {
    let Some(_) = database_url() else {
        eprintln!(
            "SKIP login_rate_limit_returns_429_with_retry_after: TEST_DATABASE_URL is not set"
        );
        return;
    };
    let t = build_test_app(256 * 1024, |settings| {
        settings.max_login_attempts_per_email = 2;
        settings.max_login_attempts_per_ip = 100;
    })
    .await;
    let email = format!("rate-{}@example.test", Uuid::new_v4().simple());
    let body = json!({ "email": email, "password": "kata sandi yang cukup panjang sekali" });
    let first = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/login",
        Opts::new().json(&body),
    )
    .await;
    assert_eq!(first.status, StatusCode::UNAUTHORIZED);
    let second = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/login",
        Opts::new().json(&body),
    )
    .await;
    assert_eq!(second.status, StatusCode::UNAUTHORIZED);
    let third = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/login",
        Opts::new().json(&body),
    )
    .await;
    assert_eq!(third.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(third.error_code(), "rate_limited");
    let retry_after = third.header("retry-after").expect("Retry-After header");
    assert!(retry_after.parse::<u64>().unwrap() >= 1);
    // Another email is still allowed: the limit is keyed per account.
    let other_email = format!("rate2-{}@example.test", Uuid::new_v4().simple());
    let other = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/login",
        Opts::new().json(
            &json!({ "email": other_email, "password": "kata sandi yang cukup panjang sekali" }),
        ),
    )
    .await;
    assert_eq!(other.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn postgres_rate_limit_is_shared_across_api_instances() {
    let Some(_) = database_url() else {
        eprintln!(
            "SKIP postgres_rate_limit_is_shared_across_api_instances: TEST_DATABASE_URL is not set"
        );
        return;
    };
    let configure = |settings: &mut Settings| {
        settings.rate_limit_driver = RateLimitDriver::Postgres;
        settings.max_login_attempts_per_email = 2;
        settings.max_login_attempts_per_ip = 100;
    };
    let instance_a = build_test_app(256 * 1024, configure).await;
    let instance_b = build_test_app(256 * 1024, configure).await;
    let email = format!("shared-rate-{}@example.test", Uuid::new_v4().simple());
    let body = json!({ "email": email, "password": "kata sandi yang cukup panjang sekali" });

    // Two failed attempts on instance A exhaust the per-email bucket.
    for _ in 0..2 {
        let res = send(
            &instance_a.app,
            Method::POST,
            "/api/v1/auth/login",
            Opts::new().json(&body),
        )
        .await;
        assert_eq!(res.status, StatusCode::UNAUTHORIZED);
    }
    // Instance B has its own memory but shares the PostgreSQL bucket, so the
    // third attempt is denied without touching instance A.
    let third = send(
        &instance_b.app,
        Method::POST,
        "/api/v1/auth/login",
        Opts::new().json(&body),
    )
    .await;
    assert_eq!(third.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(third.error_code(), "rate_limited");
    let retry_after = third.header("retry-after").expect("Retry-After header");
    let retry_secs: u64 = retry_after.parse().expect("numeric Retry-After");
    assert!((1..=900).contains(&retry_secs), "retry-after {retry_secs}");

    // Only a pseudonymous digest is persisted: the raw email never reaches the table.
    let leaked: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM rate_limit_buckets \
         WHERE bucket_key ILIKE '%' || $1 || '%' OR scope ILIKE '%' || $1 || '%'",
    )
    .bind(&email)
    .fetch_one(&instance_a.pool)
    .await
    .expect("query rate_limit_buckets");
    assert_eq!(leaked, 0);
    let stored: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM rate_limit_buckets \
         WHERE scope = 'login:email' AND char_length(bucket_key) = 64",
    )
    .fetch_one(&instance_a.pool)
    .await
    .expect("count rate_limit_buckets");
    assert!(stored >= 1);

    // A different account is unaffected.
    let other_email = format!("shared-rate2-{}@example.test", Uuid::new_v4().simple());
    let other = send(
        &instance_b.app,
        Method::POST,
        "/api/v1/auth/login",
        Opts::new().json(
            &json!({ "email": other_email, "password": "kata sandi yang cukup panjang sekali" }),
        ),
    )
    .await;
    assert_eq!(other.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn postgres_rate_limiter_enforces_limit_under_concurrency() {
    let Some(url) = database_url() else {
        eprintln!(
            "SKIP postgres_rate_limiter_enforces_limit_under_concurrency: TEST_DATABASE_URL is not set"
        );
        return;
    };
    let pool = db::connect(&url, 20).await.expect("connect db");
    MIGRATED
        .get_or_init(|| async {
            db::migrate(&pool).await.expect("apply migrations");
        })
        .await;
    let limiter = std::sync::Arc::new(PostgresRateLimiter::new(pool.clone(), 5, 5));
    let key = format!("concurrent-{}", Uuid::new_v4());
    let checks = 40usize;
    let started = std::time::Instant::now();
    let mut tasks = tokio::task::JoinSet::new();
    for _ in 0..checks {
        let limiter = limiter.clone();
        let key = key.clone();
        tasks.spawn(async move { limiter.check("login:email", &key).await });
    }
    let (mut allowed, mut denied, mut max_retry) = (0usize, 0usize, 0u64);
    while let Some(result) = tasks.join_next().await {
        let decision = result.expect("limiter task");
        if decision.allowed {
            allowed += 1;
        } else {
            denied += 1;
            max_retry = max_retry.max(decision.retry_after_secs);
        }
    }
    let elapsed = started.elapsed();
    assert_eq!(allowed, 5, "exactly the configured limit may pass");
    assert_eq!(denied, checks - 5);
    assert!(
        (1..=900).contains(&max_retry),
        "retry-after {max_retry} outside the 15-minute window"
    );
    assert!(
        elapsed.as_secs() < 15,
        "40 concurrent limiter checks took {elapsed:?}"
    );
    eprintln!(
        "postgres limiter: {checks} concurrent checks -> allowed={allowed} denied={denied} \
         elapsed={elapsed:?} avg={:?}",
        elapsed / checks as u32
    );
}
