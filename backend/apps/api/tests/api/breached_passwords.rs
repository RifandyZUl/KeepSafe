use axum::Router;
use axum::http::{Method, StatusCode};
use serde_json::json;
use uuid::Uuid;

use crate::common::{
    Opts, PASSWORD_A, PASSWORD_A2, Resp, build_test_app, create_user, database_url,
    latest_mail_token, mail_count, register, send,
};

/// SHA-1 of `BREACHED_PASSWORD`, split the way the range API splits it.
const BREACHED_PASSWORD: &str = "frasa sandi yang sudah pernah bocor";
const BREACHED_PREFIX: &str = "57401";
const BREACHED_SUFFIX: &str = "983331E0A00A4FBA7AA69A7C1B7C51BFC32";

#[tokio::test]
async fn breached_passwords_are_rejected_and_provider_outage_fails_open() {
    let Some(_) = database_url() else {
        eprintln!(
            "SKIP breached_passwords_are_rejected_and_provider_outage_fails_open: TEST_DATABASE_URL is not set"
        );
        return;
    };
    // Mock range API: knows one breached password and records every request.
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let log = seen.clone();
    let mock = Router::new().fallback(move |uri: axum::http::Uri| {
        log.lock().unwrap().push(uri.to_string());
        async { format!("0000000000000000000000000000000000A:0\r\n{BREACHED_SUFFIX}:42\r\n") }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind mock");
    let base_url = format!("http://{}", listener.local_addr().expect("addr"));
    tokio::spawn(async move { axum::serve(listener, mock).await });
    let t = build_test_app(256 * 1024, |settings| {
        settings.hibp_base_url = Some(base_url);
    })
    .await;
    let unique = Uuid::new_v4().simple().to_string();
    let email = format!("hibp-{unique}@example.test");

    let assert_rejected = |response: Resp, field: &str| {
        assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
        let issue = &response.body_json()["error"]["fields"][0];
        assert_eq!(issue["field"], field);
        assert!(issue["message"].as_str().unwrap().contains("kebocoran"));
    };

    // Register: rejected, no account; the provider only saw the 5-char prefix.
    assert_rejected(
        register(&t.app, &email, BREACHED_PASSWORD).await,
        "password",
    );
    assert_eq!(mail_count(&t.mail_dir), 0);
    assert_eq!(
        *seen.lock().unwrap(),
        vec![format!("/range/{BREACHED_PREFIX}")]
    );

    // Change password.
    let (_, cookie) = create_user(&t, &email, PASSWORD_A).await;
    let change = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/password/change",
        Opts::new().cookie(&cookie).json(&json!({
            "current_password": PASSWORD_A, "new_password": BREACHED_PASSWORD
        })),
    )
    .await;
    assert_rejected(change, "new_password");

    // Reset: an unknown token never reaches the provider; a rejected password
    // must not burn a valid token.
    let reset = async |token: &str, password: &str| {
        send(
            &t.app,
            Method::POST,
            "/api/v1/auth/password/reset",
            Opts::new().json(&json!({ "token": token, "new_password": password })),
        )
        .await
    };
    let lookups = seen.lock().unwrap().len();
    let bogus = reset(&"0".repeat(64), BREACHED_PASSWORD).await;
    assert_eq!(bogus.error_code(), "invalid_token");
    assert_eq!(seen.lock().unwrap().len(), lookups);
    let mails = mail_count(&t.mail_dir);
    send(
        &t.app,
        Method::POST,
        "/api/v1/auth/password/forgot",
        Opts::new().json(&json!({ "email": email })),
    )
    .await;
    assert_eq!(mail_count(&t.mail_dir), mails + 1);
    let (_, token) = latest_mail_token(&t.mail_dir);
    assert_rejected(reset(&token, BREACHED_PASSWORD).await, "new_password");
    assert_eq!(
        reset(&token, PASSWORD_A2).await.status,
        StatusCode::NO_CONTENT
    );

    // Provider down: registration still works.
    let down = build_test_app(256 * 1024, |settings| {
        settings.hibp_base_url = Some("http://127.0.0.1:1".to_string());
    })
    .await;
    let response = register(
        &down.app,
        &format!("hibp-down-{unique}@example.test"),
        BREACHED_PASSWORD,
    )
    .await;
    assert_eq!(response.status, StatusCode::ACCEPTED);
}
