//! Attacks and data-loss cases found by the December 2026 security audit and
//! threat model; each must keep failing.

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use keepsafe_application::ports::{MalwareScanner, ScanError, ScanOutcome};
use keepsafe_application::worker::run_reconcile;
use serde_json::json;
use uuid::Uuid;

use crate::common::{
    ORIGIN, Opts, PASSWORD_A, PASSWORD_B, TestApp, WORKER_LOCK, build_test_app, create_user,
    database_url, latest_mail_token, login, mail_count, minimal_pdf, register, reserve_document,
    run_worker_until_quiet, send, upload_pdf, verify, verify_latest,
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

/// Create a document, upload a PDF, and return its id and storage key.
async fn upload_scanned_document(t: &TestApp, cookie: &str) -> (Uuid, String) {
    let key = format!("berkas-{}", Uuid::new_v4().simple());
    let reserved = reserve_document(&t.app, cookie, "Nota", &key, None).await;
    let id = reserved.body_json()["id"].as_str().unwrap().to_string();
    let uploaded = upload_pdf(&t.app, cookie, &id, "nota.pdf", &minimal_pdf()).await;
    assert_eq!(uploaded.status, StatusCode::ACCEPTED);
    for _ in 0..20 {
        keepsafe_application::worker::run_once(&t.services)
            .await
            .unwrap();
    }
    let id: Uuid = id.parse().unwrap();
    let object_key = sqlx::query_scalar(
        "SELECT f.object_key FROM documents d JOIN file_objects f ON f.id = d.file_id WHERE d.id = $1",
    )
    .bind(id)
    .fetch_one(&t.pool)
    .await
    .unwrap();
    (id, object_key)
}

async fn download_status(t: &TestApp, cookie: &str, id: Uuid) -> StatusCode {
    let path = format!("/api/v1/documents/{id}/content");
    send(&t.app, Method::GET, &path, Opts::new().cookie(cookie))
        .await
        .status
}

#[tokio::test]
async fn a_mismatched_database_and_bucket_never_lose_user_files() {
    let Some(_) = database_url() else {
        eprintln!("SKIP a_mismatched_database_and_bucket: TEST_DATABASE_URL is not set");
        return;
    };
    let _worker = WORKER_LOCK.lock().await;
    let t = build_test_app(256 * 1024, |_| {}).await;
    let email = format!("pasangan-{}@example.test", Uuid::new_v4().simple());
    let (_, cookie) = create_user(&t, &email, PASSWORD_A).await;
    let (id, object_key) = upload_scanned_document(&t, &cookie).await;
    assert_eq!(download_status(&t, &cookie, id).await, StatusCode::OK);

    // A file the restored, older database does not know about yet.
    let unknown = format!("clean/{}", Uuid::new_v4());
    let pdf = bytes::Bytes::from(minimal_pdf());
    t.services
        .storage
        .put(&unknown, pdf.clone(), "application/pdf")
        .await
        .unwrap();
    std::fs::File::options()
        .write(true)
        .open(t.base_dir.join("storage").join(&unknown))
        .unwrap()
        .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(7200))
        .unwrap();
    assert_eq!(run_reconcile(&t.services).await.unwrap().unknown_files, 1);
    assert!(t.services.storage.get(&unknown).await.is_ok());

    // The wrong bucket hides the file; the right one brings it back.
    t.services.storage.delete(&object_key).await.unwrap();
    run_reconcile(&t.services).await.unwrap();
    assert_ne!(download_status(&t, &cookie, id).await, StatusCode::OK);
    t.services
        .storage
        .put(&object_key, pdf, "application/pdf")
        .await
        .unwrap();
    run_reconcile(&t.services).await.unwrap();
    assert_eq!(download_status(&t, &cookie, id).await, StatusCode::OK);
}

/// Behaves as if a second worker completed the same scan during ours.
struct SecondWorkerWins(sqlx::PgPool, Uuid);

#[async_trait::async_trait]
impl MalwareScanner for SecondWorkerWins {
    async fn scan(&self, _: &str, _: &[u8]) -> Result<ScanOutcome, ScanError> {
        sqlx::query(
            "UPDATE file_objects SET status = 'available', scan_result = 'clean' \
             WHERE owner_user_id = $1 AND status = 'scanning'",
        )
        .bind(self.1)
        .execute(&self.0)
        .await
        .unwrap();
        Ok(ScanOutcome::Clean)
    }

    fn engine_name(&self) -> &'static str {
        "second-worker"
    }
}

#[tokio::test]
async fn a_slower_second_worker_keeps_the_scanned_file() {
    let Some(_) = database_url() else {
        eprintln!("SKIP a_slower_second_worker: TEST_DATABASE_URL is not set");
        return;
    };
    let _worker = WORKER_LOCK.lock().await;
    let mut t = build_test_app(256 * 1024, |_| {}).await;
    let email = format!("balapan-{}@example.test", Uuid::new_v4().simple());
    let (user_id, cookie) = create_user(&t, &email, PASSWORD_A).await;
    t.services.scanner = Arc::new(SecondWorkerWins(t.pool.clone(), user_id));
    let (id, _) = upload_scanned_document(&t, &cookie).await;
    assert_eq!(download_status(&t, &cookie, id).await, StatusCode::OK);
}

#[tokio::test]
async fn an_unknown_document_is_refused_before_the_upload_is_read() {
    let Some(_) = database_url() else {
        eprintln!("SKIP an_unknown_document_is_refused: TEST_DATABASE_URL is not set");
        return;
    };
    let t = build_test_app(256 * 1024, |_| {}).await;
    let email = format!("awal-{}@example.test", Uuid::new_v4().simple());
    let (_, cookie) = create_user(&t, &email, PASSWORD_A).await;
    // This body never ends, so any answer proves that nobody waited for it.
    let (_writer, reader) = tokio::io::duplex(16);
    let endless = tokio_util::io::ReaderStream::new(reader);
    let request = axum::http::Request::put(format!("/api/v1/documents/{}/content", Uuid::new_v4()))
        .header("origin", ORIGIN)
        .header("cookie", &cookie)
        .body(axum::body::Body::from_stream(endless))
        .unwrap();
    let answer = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        tower::ServiceExt::oneshot(t.app.clone(), request),
    )
    .await
    .expect("answered without the body")
    .unwrap();
    assert_eq!(answer.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn closed_registration_refuses_new_accounts() {
    let Some(_) = database_url() else {
        eprintln!("SKIP closed_registration: TEST_DATABASE_URL is not set");
        return;
    };
    let t = build_test_app(256 * 1024, |settings| settings.allow_registration = false).await;
    let email = format!("tutup-{}@example.test", Uuid::new_v4().simple());
    let refused = register(&t.app, &email, PASSWORD_A).await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);
    assert_eq!(mail_count(&t).await, 0);
}
