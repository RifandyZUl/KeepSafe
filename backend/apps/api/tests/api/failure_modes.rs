use axum::http::{Method, StatusCode};
use keepsafe_infra::settings::ScannerSettings;
use uuid::Uuid;

use crate::common::{
    Opts, PASSWORD_A, WORKER_LOCK, build_test_app, create_user, database_url, minimal_pdf,
    reserve_document, send, upload_pdf,
};

#[tokio::test]
async fn scanner_outage_fails_closed_and_never_serves_the_file() {
    let Some(_) = database_url() else {
        eprintln!(
            "SKIP scanner_outage_fails_closed_and_never_serves_the_file: TEST_DATABASE_URL is not set"
        );
        return;
    };
    let _worker = WORKER_LOCK.lock().await;
    // Point the ClamAV adapter at a port that refuses connections.
    let t = build_test_app(256 * 1024, |settings| {
        settings.scanner = ScannerSettings::ClamAv {
            addr: "127.0.0.1:1".to_string(),
        };
    })
    .await;
    let email = format!("scanner-down-{}@example.test", Uuid::new_v4().simple());
    let (_user_id, cookie) = create_user(&t, &email, PASSWORD_A).await;
    let key = format!("idem-{}", Uuid::new_v4().simple());
    let reserve = reserve_document(&t.app, &cookie, "Pemindai mati", &key, None).await;
    assert_eq!(reserve.status, StatusCode::ACCEPTED, "{:?}", reserve.json);
    let doc_id = reserve.body_json()["id"].as_str().unwrap().to_string();
    let file_id = reserve.body_json()["file_id"]
        .as_str()
        .unwrap()
        .parse::<Uuid>()
        .unwrap();
    let upload = upload_pdf(&t.app, &cookie, &doc_id, "pindai.pdf", &minimal_pdf()).await;
    assert_eq!(upload.status, StatusCode::ACCEPTED, "{:?}", upload.json);
    assert_eq!(upload.body_json()["status"], "scanning");

    // Fast-forward the outbox retry backoff so the dead-letter transition
    // happens within the test instead of waiting ~75 seconds of real time.
    let mut dead = false;
    for _ in 0..12 {
        keepsafe_application::worker::run_once(&t.services)
            .await
            .expect("worker tick");
        let dead_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM outbox_events \
             WHERE aggregate_id = $1 AND event_type = 'scan.requested' AND dead_at IS NOT NULL",
        )
        .bind(file_id)
        .fetch_one(&t.pool)
        .await
        .expect("count dead scan events");
        if dead_count > 0 {
            dead = true;
            break;
        }
        sqlx::query(
            "UPDATE outbox_events SET available_at = now() \
             WHERE processed_at IS NULL AND dead_at IS NULL",
        )
        .execute(&t.pool)
        .await
        .expect("fast-forward outbox");
    }
    assert!(dead, "scan job was never dead-lettered");

    let status = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/documents/{doc_id}/status"),
        Opts::new().cookie(&cookie),
    )
    .await;
    assert_eq!(status.status, StatusCode::OK);
    assert_eq!(status.body_json()["status"], "failed", "{:?}", status.json);
    assert_eq!(
        status.body_json()["scan_result"],
        "scan_unavailable",
        "{:?}",
        status.json
    );

    let download = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/documents/{doc_id}/content"),
        Opts::new().cookie(&cookie),
    )
    .await;
    assert_eq!(download.status, StatusCode::CONFLICT);
    assert_eq!(download.error_code(), "file_not_available");

    let row: (String, Option<String>) =
        sqlx::query_as("SELECT status, scan_result FROM file_objects WHERE id = $1")
            .bind(file_id)
            .fetch_one(&t.pool)
            .await
            .expect("file row");
    assert_eq!(row.0, "failed");
    assert_eq!(row.1.as_deref(), Some("scan_unavailable"));
    let clean_objects = t.services.storage.list("clean/").await.expect("list clean");
    assert!(
        !clean_objects
            .iter()
            .any(|object| object.key == format!("clean/{file_id}")),
        "a file that was never scanned must not appear under clean/"
    );
}

#[tokio::test]
async fn malformed_requests_use_the_error_envelope() {
    let Some(_) = database_url() else {
        eprintln!("SKIP malformed_requests_use_the_error_envelope: TEST_DATABASE_URL is not set");
        return;
    };
    let t = build_test_app(256 * 1024, |_| {}).await;

    let syntax = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/login",
        Opts::new().raw(b"{not json".to_vec(), "application/json"),
    )
    .await;
    assert_eq!(syntax.status, StatusCode::BAD_REQUEST);
    assert_eq!(syntax.error_code(), "bad_request");
    assert!(syntax.body_json()["error"]["request_id"].is_string());

    let no_content_type = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/login",
        Opts::new().raw(b"{}".to_vec(), "text/plain"),
    )
    .await;
    assert_eq!(no_content_type.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert_eq!(no_content_type.error_code(), "unsupported_media_type");

    let too_large = vec![b'x'; 1024 * 1024 + 64];
    let big = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/login",
        Opts::new().raw(too_large, "application/json"),
    )
    .await;
    assert_eq!(big.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(big.error_code(), "payload_too_large");

    let missing_me = send(&t.app, Method::GET, "/api/v1/auth/me", Opts::new()).await;
    assert_eq!(missing_me.status, StatusCode::UNAUTHORIZED);
    assert_eq!(missing_me.error_code(), "unauthorized");
    assert_eq!(
        missing_me.header("cache-control"),
        Some("private, no-store")
    );
}
