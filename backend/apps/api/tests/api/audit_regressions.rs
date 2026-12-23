//! Attacks found by the December 2026 security audit; each must keep failing.

use axum::http::StatusCode;
use serde_json::json;
use uuid::Uuid;

use crate::common::{
    Opts, PASSWORD_A, PASSWORD_B, WORKER_LOCK, build_test_app, create_user, database_url,
    latest_mail_token, login, minimal_pdf, register, reserve_document, run_worker_until_quiet,
    send, upload_pdf, verify, verify_latest,
};

#[tokio::test]
async fn registering_someone_elses_email_first_never_yields_their_account() {
    let Some(_) = database_url() else {
        eprintln!("SKIP registering_someone_elses_email_first: TEST_DATABASE_URL is not set");
        return;
    };
    let t = build_test_app(256 * 1024, |_| {}).await;
    let email = format!("prereg-{}@example.test", Uuid::new_v4().simple());
    let (attacker, owner) = (PASSWORD_A, PASSWORD_B);

    // The owner opens a link caused by the attacker's registration.
    register(&t.app, &email, attacker).await;
    let (_, token) = latest_mail_token(&t).await;
    let refused = verify(&t.app, &token, owner).await;
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        refused.body_json()["error"]["fields"][0]["field"],
        "password"
    );

    // The owner registers; their password replaces the attacker's.
    register(&t.app, &email, owner).await;
    verify_latest(&t, owner).await;
    assert_eq!(
        login(&t.app, &email, attacker).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(login(&t.app, &email, owner).await.status, StatusCode::OK);
}

#[tokio::test]
async fn parallel_uploads_cannot_exceed_the_quota() {
    let Some(_) = database_url() else {
        eprintln!("SKIP parallel_uploads_cannot_exceed_the_quota: TEST_DATABASE_URL is not set");
        return;
    };
    let mut pdf = minimal_pdf();
    let tail = pdf.split_off(pdf.len() - 6);
    pdf.resize(200 * 1024 - tail.len(), b' ');
    pdf.extend(tail);
    // Room for two of the five files.
    let t = build_test_app(256 * 1024, |settings| {
        settings.storage_quota_bytes = 450 * 1024;
    })
    .await;
    let email = format!("quota-{}@example.test", Uuid::new_v4().simple());
    let (user_id, cookie) = create_user(&t, &email, PASSWORD_A).await;
    let mut uploads = tokio::task::JoinSet::new();
    for index in 0..5 {
        let key = format!("kuota-{index}-{}", Uuid::new_v4().simple());
        let reserved = reserve_document(&t.app, &cookie, "Kuota", &key, None).await;
        let id = reserved.body_json()["id"].as_str().unwrap().to_string();
        let (app, cookie, pdf) = (t.app.clone(), cookie.clone(), pdf.clone());
        uploads.spawn(async move { upload_pdf(&app, &cookie, &id, "a.pdf", &pdf).await.status });
    }
    let statuses = uploads.join_all().await;
    let count = |wanted| statuses.iter().filter(|status| **status == wanted).count();
    assert_eq!(count(StatusCode::ACCEPTED), 2, "{statuses:?}");
    assert_eq!(count(StatusCode::PAYLOAD_TOO_LARGE), 3, "{statuses:?}");
    // The refused uploads left nothing behind.
    let kept: Vec<String> = sqlx::query_scalar(
        "SELECT quarantine_key FROM file_objects WHERE owner_user_id = $1 AND status = 'scanning'",
    )
    .bind(user_id)
    .fetch_all(&t.pool)
    .await
    .unwrap();
    let stored = t.services.storage.list("quarantine/").await.unwrap();
    assert_eq!((kept.len(), stored.len()), (2, 2));
}

#[tokio::test]
async fn a_job_that_keeps_killing_the_worker_is_abandoned() {
    let Some(_) = database_url() else {
        eprintln!("SKIP a_job_that_keeps_killing_the_worker: TEST_DATABASE_URL is not set");
        return;
    };
    let _worker = WORKER_LOCK.lock().await;
    let t = build_test_app(256 * 1024, |_| {}).await;
    let email = format!("poison-{}@example.test", Uuid::new_v4().simple());
    let (user_id, cookie) = create_user(&t, &email, PASSWORD_A).await;
    let requested = send(
        &t.app,
        axum::http::Method::POST,
        "/api/v1/privacy/export",
        Opts::new()
            .cookie(&cookie)
            .json(&json!({ "password": PASSWORD_A })),
    )
    .await;
    assert_eq!(requested.status, StatusCode::ACCEPTED);
    // Every allowed attempt was claimed, but the process died before recording it.
    sqlx::query(
        "UPDATE outbox_events SET attempts = max_attempts WHERE event_type = 'export.requested' \
         AND aggregate_id = (SELECT id FROM export_requests WHERE user_id = $1)",
    )
    .bind(user_id)
    .execute(&t.pool)
    .await
    .unwrap();
    run_worker_until_quiet(&t, 20).await;
    let row: (String, Option<String>) =
        sqlx::query_as("SELECT status, error_code FROM export_requests WHERE user_id = $1")
            .bind(user_id)
            .fetch_one(&t.pool)
            .await
            .unwrap();
    assert_eq!(row, ("failed".into(), Some("attempts_exhausted".into())));
}
