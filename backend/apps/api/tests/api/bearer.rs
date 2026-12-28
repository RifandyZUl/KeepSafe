//! Session of the mobile app: a bearer token instead of a cookie.

use axum::http::{Method, StatusCode};
use serde_json::json;
use uuid::Uuid;

use crate::common::*;

#[tokio::test]
async fn bearer_token_reads_writes_and_logs_out_without_origin() {
    if database_url().is_none() {
        eprintln!("TEST_DATABASE_URL not set; skipping");
        return;
    }
    let t = build_test_app(1024 * 1024, |_| {}).await;
    let email = format!("bearer-{}@example.com", Uuid::new_v4());
    let (_, cookie) = create_user(&t, &email, PASSWORD_A).await;
    let credentials = json!({ "email": email, "password": PASSWORD_A });
    let new_item = json!({ "name": "Kamera" });

    let response = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/token",
        Opts::new().no_origin().json(&credentials),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{:?}", response.json);
    assert!(response.set_cookie().is_none());
    let bearer = format!("Bearer {}", response.body_json()["token"].as_str().unwrap());
    let app_request = || {
        Opts::new()
            .no_origin()
            .header("authorization", bearer.as_str())
    };

    let response = send(
        &t.app,
        Method::POST,
        "/api/v1/items",
        app_request().json(&new_item),
    )
    .await;
    assert_eq!(response.status, StatusCode::CREATED);

    // A browser's cookie keeps its CSRF protection, with or without a bearer.
    for opts in [Opts::new().no_origin(), app_request()] {
        let response = send(
            &t.app,
            Method::POST,
            "/api/v1/items",
            opts.cookie(&cookie).json(&new_item),
        )
        .await;
        assert_eq!(response.status, StatusCode::FORBIDDEN);
        assert_eq!(response.error_code(), "csrf_failed");
    }

    let response = send(&t.app, Method::POST, "/api/v1/auth/logout", app_request()).await;
    assert_eq!(response.status, StatusCode::NO_CONTENT);
    let response = send(&t.app, Method::GET, "/api/v1/items", app_request()).await;
    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
}
