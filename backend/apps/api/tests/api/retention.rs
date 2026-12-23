use uuid::Uuid;

use crate::common::{PASSWORD_A, build_test_app, create_user, database_url};

#[tokio::test]
async fn retention_job_prunes_aged_rows_and_keeps_active_ones() {
    let Some(_) = database_url() else {
        eprintln!(
            "SKIP retention_job_prunes_aged_rows_and_keeps_active_ones: TEST_DATABASE_URL is not set"
        );
        return;
    };
    let t = build_test_app(256 * 1024, |_| {}).await;
    let email = format!("retention-{}@example.test", Uuid::new_v4().simple());
    let (user_id, _cookie) = create_user(&t, &email, PASSWORD_A).await;
    let random_bytes = || Uuid::new_v4().as_bytes().to_vec();
    let random_key = || format!("ret-{}", Uuid::new_v4().simple());

    // Sessions: expired long ago vs. active.
    let old_session: Uuid = sqlx::query_scalar(
        "INSERT INTO sessions (user_id, token_hash, expires_at) \
         VALUES ($1, $2, now() - interval '3 days') RETURNING id",
    )
    .bind(user_id)
    .bind(random_bytes())
    .fetch_one(&t.pool)
    .await
    .expect("insert old session");
    let active_session: Uuid = sqlx::query_scalar(
        "INSERT INTO sessions (user_id, token_hash, expires_at) \
         VALUES ($1, $2, now() + interval '1 hour') RETURNING id",
    )
    .bind(user_id)
    .bind(random_bytes())
    .fetch_one(&t.pool)
    .await
    .expect("insert active session");

    // Auth tokens: expired vs. still valid.
    let old_token: Uuid = sqlx::query_scalar(
        "INSERT INTO auth_tokens (user_id, purpose, token_hash, expires_at) \
         VALUES ($1, 'email_verify', $2, now() - interval '2 days') RETURNING id",
    )
    .bind(user_id)
    .bind(random_bytes())
    .fetch_one(&t.pool)
    .await
    .expect("insert old token");
    let active_token: Uuid = sqlx::query_scalar(
        "INSERT INTO auth_tokens (user_id, purpose, token_hash, expires_at) \
         VALUES ($1, 'password_reset', $2, now() + interval '1 hour') RETURNING id",
    )
    .bind(user_id)
    .bind(random_bytes())
    .fetch_one(&t.pool)
    .await
    .expect("insert active token");

    // Idempotency keys: expired vs. still valid.
    let old_idem = random_key();
    sqlx::query(
        "INSERT INTO idempotency_keys (user_id, endpoint, key, request_hash, expires_at) \
         VALUES ($1, 'POST /items', $2, $3, now() - interval '1 hour')",
    )
    .bind(user_id)
    .bind(&old_idem)
    .bind(random_bytes())
    .execute(&t.pool)
    .await
    .expect("insert old idempotency key");
    let active_idem = random_key();
    sqlx::query(
        "INSERT INTO idempotency_keys (user_id, endpoint, key, request_hash, expires_at) \
         VALUES ($1, 'POST /items', $2, $3, now() + interval '1 hour')",
    )
    .bind(user_id)
    .bind(&active_idem)
    .bind(random_bytes())
    .execute(&t.pool)
    .await
    .expect("insert active idempotency key");

    // Outbox: old processed (delete), recent processed (keep), old dead
    // (delete), recent dead (keep), pending (keep).
    let outbox = |processed: &'static str, dead: &'static str| {
        let pool = t.pool.clone();
        async move {
            sqlx::query_scalar::<_, Uuid>(
                "INSERT INTO outbox_events \
                 (aggregate_type, aggregate_id, event_type, payload, processed_at, dead_at) \
                 VALUES ('test', $1, 'test.retention', '{}'::jsonb, \
                         CASE WHEN $2 = '' THEN NULL ELSE now() - $2::interval END, \
                         CASE WHEN $3 = '' THEN NULL ELSE now() - $3::interval END) \
                 RETURNING id",
            )
            .bind(user_id)
            .bind(processed)
            .bind(dead)
            .fetch_one(&pool)
            .await
            .expect("insert outbox event")
        }
    };
    let outbox_old_processed = outbox("40 days", "").await;
    let outbox_recent_processed = outbox("5 days", "").await;
    let outbox_old_dead = outbox("", "100 days").await;
    let outbox_recent_dead = outbox("", "10 days").await;
    let outbox_pending = outbox("", "").await;

    // Audit events: older than 90 days (delete) vs. recent (keep).
    let old_audit: i64 = sqlx::query_scalar(
        "INSERT INTO audit_events (actor_user_id, event_type, outcome, occurred_at) \
         VALUES ($1, 'test.retention', 'success', now() - interval '100 days') RETURNING id",
    )
    .bind(user_id)
    .fetch_one(&t.pool)
    .await
    .expect("insert old audit");
    let recent_audit: i64 = sqlx::query_scalar(
        "INSERT INTO audit_events (actor_user_id, event_type, outcome, occurred_at) \
         VALUES ($1, 'test.retention', 'success', now() - interval '10 days') RETURNING id",
    )
    .bind(user_id)
    .fetch_one(&t.pool)
    .await
    .expect("insert recent audit");

    // Export metadata: old terminal rows go, recent and in-flight rows stay.
    let export_row = |status: &'static str, age: &'static str| {
        let pool = t.pool.clone();
        async move {
            sqlx::query_scalar::<_, Uuid>(
                "INSERT INTO export_requests (user_id, status, created_at, completed_at) \
                 VALUES ($1, $2, now() - $3::interval, \
                         CASE WHEN $2 = 'queued' THEN NULL ELSE now() - $3::interval END) \
                 RETURNING id",
            )
            .bind(user_id)
            .bind(status)
            .bind(age)
            .fetch_one(&pool)
            .await
            .expect("insert export request")
        }
    };
    let old_export = export_row("expired", "100 days").await;
    let old_ready_export = export_row("ready", "100 days").await;
    let recent_export = export_row("expired", "10 days").await;
    let old_queued_export = export_row("queued", "100 days").await;

    // Deletion requests: old terminal rows go, recent and open rows stay.
    let deletion_row = |status: &'static str, age: &'static str| {
        let pool = t.pool.clone();
        async move {
            sqlx::query_scalar::<_, Uuid>(
                "INSERT INTO deletion_requests (user_id, scope, status, requested_at, completed_at) \
                 VALUES ($1, 'account_delete', $2, now() - $3::interval, \
                         CASE WHEN $2 IN ('completed', 'failed') THEN now() - $3::interval ELSE NULL END) \
                 RETURNING id",
            )
            .bind(user_id)
            .bind(status)
            .bind(age)
            .fetch_one(&pool)
            .await
            .expect("insert deletion request")
        }
    };
    let old_deletion = deletion_row("completed", "400 days").await;
    let recent_deletion = deletion_row("completed", "10 days").await;
    let open_deletion = deletion_row("processing", "400 days").await;

    // Rate-limit buckets: stale vs. current window.
    let old_bucket = format!("{:064x}", Uuid::new_v4().as_u128());
    let fresh_bucket = format!("{:064x}", Uuid::new_v4().as_u128());
    sqlx::query(
        "INSERT INTO rate_limit_buckets (scope, bucket_key, window_start, count) \
         VALUES ('test:retention', $1, now() - interval '3 hours', 1), \
                ('test:retention', $2, now(), 1)",
    )
    .bind(&old_bucket)
    .bind(&fresh_bucket)
    .execute(&t.pool)
    .await
    .expect("insert rate limit buckets");

    let report = keepsafe_application::worker::run_retention(&t.services)
        .await
        .expect("retention job");
    assert!(report.sessions_deleted >= 1, "{report:?}");
    assert!(report.auth_tokens_deleted >= 1, "{report:?}");
    assert!(report.idempotency_keys_deleted >= 1, "{report:?}");
    assert!(report.outbox_events_deleted >= 2, "{report:?}");
    assert!(report.audit_events_deleted >= 1, "{report:?}");
    assert!(report.export_requests_deleted >= 2, "{report:?}");
    assert!(report.deletion_requests_deleted >= 1, "{report:?}");
    assert!(report.rate_limit_buckets_deleted >= 1, "{report:?}");

    let count = |sql: &'static str, id: Uuid| {
        let pool = t.pool.clone();
        async move {
            sqlx::query_scalar::<_, i64>(sql)
                .bind(id)
                .fetch_one(&pool)
                .await
                .expect("count row")
        }
    };
    assert_eq!(
        count("SELECT count(*) FROM sessions WHERE id = $1", old_session).await,
        0
    );
    assert_eq!(
        count(
            "SELECT count(*) FROM sessions WHERE id = $1",
            active_session
        )
        .await,
        1
    );
    assert_eq!(
        count("SELECT count(*) FROM auth_tokens WHERE id = $1", old_token).await,
        0
    );
    assert_eq!(
        count(
            "SELECT count(*) FROM auth_tokens WHERE id = $1",
            active_token
        )
        .await,
        1
    );
    let idem_count = |key: String| {
        let pool = t.pool.clone();
        async move {
            sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM idempotency_keys WHERE endpoint = 'POST /items' AND key = $1",
            )
            .bind(key)
            .fetch_one(&pool)
            .await
            .expect("count idempotency key")
        }
    };
    assert_eq!(idem_count(old_idem).await, 0);
    assert_eq!(idem_count(active_idem).await, 1);
    assert_eq!(
        count(
            "SELECT count(*) FROM outbox_events WHERE id = $1",
            outbox_old_processed
        )
        .await,
        0
    );
    assert_eq!(
        count(
            "SELECT count(*) FROM outbox_events WHERE id = $1",
            outbox_recent_processed
        )
        .await,
        1
    );
    assert_eq!(
        count(
            "SELECT count(*) FROM outbox_events WHERE id = $1",
            outbox_old_dead
        )
        .await,
        0
    );
    assert_eq!(
        count(
            "SELECT count(*) FROM outbox_events WHERE id = $1",
            outbox_recent_dead
        )
        .await,
        1
    );
    assert_eq!(
        count(
            "SELECT count(*) FROM outbox_events WHERE id = $1",
            outbox_pending
        )
        .await,
        1
    );
    let audit_count = |id: i64| {
        let pool = t.pool.clone();
        async move {
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM audit_events WHERE id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .expect("count audit event")
        }
    };
    assert_eq!(audit_count(old_audit).await, 0);
    assert_eq!(audit_count(recent_audit).await, 1);
    assert_eq!(
        count(
            "SELECT count(*) FROM export_requests WHERE id = $1",
            old_export
        )
        .await,
        0
    );
    assert_eq!(
        count(
            "SELECT count(*) FROM export_requests WHERE id = $1",
            old_ready_export
        )
        .await,
        0
    );
    assert_eq!(
        count(
            "SELECT count(*) FROM export_requests WHERE id = $1",
            recent_export
        )
        .await,
        1
    );
    assert_eq!(
        count(
            "SELECT count(*) FROM export_requests WHERE id = $1",
            old_queued_export
        )
        .await,
        1
    );
    assert_eq!(
        count(
            "SELECT count(*) FROM deletion_requests WHERE id = $1",
            old_deletion
        )
        .await,
        0
    );
    assert_eq!(
        count(
            "SELECT count(*) FROM deletion_requests WHERE id = $1",
            recent_deletion
        )
        .await,
        1
    );
    assert_eq!(
        count(
            "SELECT count(*) FROM deletion_requests WHERE id = $1",
            open_deletion
        )
        .await,
        1
    );
    let bucket_count = |key: String| {
        let pool = t.pool.clone();
        async move {
            sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM rate_limit_buckets WHERE scope = 'test:retention' AND bucket_key = $1",
            )
            .bind(key)
            .fetch_one(&pool)
            .await
            .expect("count bucket")
        }
    };
    assert_eq!(bucket_count(old_bucket).await, 0);
    assert_eq!(bucket_count(fresh_bucket).await, 1);
}
