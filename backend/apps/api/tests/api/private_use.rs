//! Accounts by invitation, two-step verification, mail that is retried, and limits.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use axum::http::{Method, StatusCode};
use keepsafe_application::ports::{MailError, Mailer};
use keepsafe_application::{auth, two_factor, worker};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::common::{
    Opts, PASSWORD_A, PASSWORD_A2, Resp, TestApp, WORKER_LOCK, build_test_app, create_user,
    database_url, hex_token_in, login, mail_count, register, send,
};

async fn post(t: &TestApp, path: &str, cookie: &str, body: &Value) -> Resp {
    send(
        &t.app,
        Method::POST,
        &format!("/api/v1{path}"),
        Opts::new().cookie(cookie).json(body),
    )
    .await
}

async fn login_with(t: &TestApp, email: &str, password: &str, code: &str) -> Resp {
    post(
        t,
        "/auth/login",
        "",
        &json!({ "email": email, "password": password, "code": code }),
    )
    .await
}

#[tokio::test]
async fn an_invited_person_chooses_a_password_while_registration_is_closed() {
    let Some(_) = database_url() else {
        eprintln!("SKIP invitation: TEST_DATABASE_URL is not set");
        return;
    };
    let t = build_test_app(256 * 1024, |settings| settings.allow_registration = false).await;
    let email = format!("undangan-{}@example.test", Uuid::new_v4().simple());
    let choose = async |link: &str, password: &str| {
        let token = hex_token_in(link).expect("token in link");
        let body = json!({ "token": token, "new_password": password });
        post(&t, "/auth/password/reset", "", &body).await.status
    };

    let old = auth::invite(&t.services, &email).await.expect("invite");
    // Asking again replaces the first link instead of adding a second one.
    let link = auth::invite(&t.services, &email).await.expect("invite");
    assert_eq!(choose(&old, PASSWORD_A).await, StatusCode::BAD_REQUEST);
    assert_eq!(choose(&link, PASSWORD_A).await, StatusCode::NO_CONTENT);
    assert_eq!(choose(&link, PASSWORD_A2).await, StatusCode::BAD_REQUEST);
    assert_eq!(
        login(&t.app, &email, PASSWORD_A).await.status,
        StatusCode::OK
    );

    // For an existing account the same command is the way back in; until it is
    // used the current password keeps working.
    let link = auth::invite(&t.services, &email).await.expect("invite");
    assert_eq!(
        login(&t.app, &email, PASSWORD_A).await.status,
        StatusCode::OK
    );
    assert_eq!(choose(&link, PASSWORD_A2).await, StatusCode::NO_CONTENT);
    assert_eq!(
        login(&t.app, &email, PASSWORD_A).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert!(auth::invite(&t.services, "bukan email").await.is_err());
}

#[tokio::test]
async fn two_step_verification_guards_login_and_its_own_removal() {
    let Some(_) = database_url() else {
        eprintln!("SKIP two-step: TEST_DATABASE_URL is not set");
        return;
    };
    let t = build_test_app(256 * 1024, |_| {}).await;
    let email = format!("dua-{}@example.test", Uuid::new_v4().simple());
    let (user_id, cookie) = create_user(&t, &email, PASSWORD_A).await;
    let other = login(&t.app, &email, PASSWORD_A).await;
    let other = other.set_cookie().expect("cookie");

    let wrong = post(
        &t,
        "/auth/two-factor/setup",
        &cookie,
        &json!({ "password": PASSWORD_A2 }),
    )
    .await;
    assert_eq!(wrong.status, StatusCode::UNPROCESSABLE_ENTITY);
    let setup = post(
        &t,
        "/auth/two-factor/setup",
        &cookie,
        &json!({ "password": PASSWORD_A }),
    )
    .await;
    assert_eq!(setup.status, StatusCode::OK);
    let secret: Vec<u8> = sqlx::query_scalar("SELECT totp_secret FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_one(&t.pool)
        .await
        .expect("secret");
    let code = |offset| two_factor::code_for_tests(&secret, offset);

    // A setup that was never confirmed must not lock anybody out.
    assert_eq!(
        login(&t.app, &email, PASSWORD_A).await.status,
        StatusCode::OK
    );
    let enable = async |code: String| {
        post(
            &t,
            "/auth/two-factor/enable",
            &cookie,
            &json!({ "code": code }),
        )
        .await
        .status
    };
    assert_eq!(enable(code(50)).await, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(enable(code(-1)).await, StatusCode::NO_CONTENT);
    let me = async |cookie: &str| {
        send(
            &t.app,
            Method::GET,
            "/api/v1/auth/me",
            Opts::new().cookie(cookie),
        )
        .await
    };
    assert_eq!(me(&other).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(me(&cookie).await.body_json()["two_factor"], true);

    let missing = login(&t.app, &email, PASSWORD_A).await;
    assert_eq!(missing.status, StatusCode::UNAUTHORIZED);
    assert_eq!(missing.error_code(), "totp_required");
    // The code step must not reveal anything without the right password.
    let guess = login_with(&t, &email, PASSWORD_A2, &code(0)).await;
    assert_eq!(guess.error_code(), "invalid_credentials");
    let used = code(0);
    assert_eq!(
        login_with(&t, &email, PASSWORD_A, &used).await.status,
        StatusCode::OK
    );
    let replay = login_with(&t, &email, PASSWORD_A, &used).await;
    assert_eq!(replay.error_code(), "totp_invalid");

    let disable = async |code: String| {
        post(
            &t,
            "/auth/two-factor/disable",
            &cookie,
            &json!({ "password": PASSWORD_A, "code": code }),
        )
        .await
        .status
    };
    assert_eq!(disable(code(50)).await, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(disable(code(1)).await, StatusCode::NO_CONTENT);
    assert_eq!(
        login(&t.app, &email, PASSWORD_A).await.status,
        StatusCode::OK
    );
}

struct FlakyMailer {
    down: AtomicBool,
    sent: std::sync::Mutex<Vec<String>>,
}

#[async_trait::async_trait]
impl Mailer for FlakyMailer {
    async fn send(&self, to: &str, _subject: &str, body: &str) -> Result<(), MailError> {
        if self.down.load(Ordering::SeqCst) {
            return Err(MailError::Delivery("down".to_string()));
        }
        self.sent
            .lock()
            .expect("lock")
            .push(format!("{to}\n{body}"));
        Ok(())
    }
}

#[tokio::test]
async fn mail_lost_by_the_provider_is_sent_again_and_problems_reach_the_operator() {
    let Some(_) = database_url() else {
        eprintln!("SKIP mail retry: TEST_DATABASE_URL is not set");
        return;
    };
    let _worker = WORKER_LOCK.lock().await;
    let mut t = build_test_app(256 * 1024, |settings| {
        settings.alert_email = Some("pengelola@example.test".to_string());
    })
    .await;
    let mailer = Arc::new(FlakyMailer {
        down: AtomicBool::new(true),
        sent: Default::default(),
    });
    t.services.mailer = mailer.clone();
    let settings =
        keepsafe_infra::settings::Settings::for_tests(database_url().expect("url"), &t.base_dir);
    t.app = keepsafe_api::router(keepsafe_api::AppState::from_settings(
        &settings,
        t.services.clone(),
    ));

    let email = format!("surat-{}@example.test", Uuid::new_v4().simple());
    assert_eq!(
        register(&t.app, &email, PASSWORD_A).await.status,
        StatusCode::ACCEPTED
    );
    mail_count(&t).await; // waits for the first, failing attempt
    let due = async || {
        sqlx::query(
            "UPDATE outbox_events SET available_at = now() \
             WHERE processed_at IS NULL AND aggregate_id = (SELECT id FROM users WHERE email = $1)",
        )
        .bind(&email)
        .execute(&t.pool)
        .await
        .expect("make due");
        worker::run_once(&t.services).await.expect("tick");
    };
    due().await;
    assert!(mailer.sent.lock().expect("lock").is_empty());
    mailer.down.store(false, Ordering::SeqCst);
    due().await;
    due().await;
    let sent = std::mem::take(&mut *mailer.sent.lock().expect("lock"));
    let mine: Vec<&String> = sent.iter().filter(|m| m.starts_with(&email)).collect();
    assert_eq!(mine.len(), 1);
    let token = hex_token_in(mine[0]).expect("token");
    let verified = crate::common::verify(&t.app, &token, PASSWORD_A).await;
    assert_eq!(verified.status, StatusCode::NO_CONTENT);

    // A job that gave up raises one alert, not one per check.
    sqlx::query("DELETE FROM outbox_events WHERE event_type = 'mail.alert'")
        .execute(&t.pool)
        .await
        .expect("clean");
    let dead: Uuid = sqlx::query_scalar(
        "INSERT INTO outbox_events (aggregate_type, aggregate_id, event_type, dead_at) \
         VALUES ('test', gen_random_uuid(), 'test.dead', now()) RETURNING id",
    )
    .fetch_one(&t.pool)
    .await
    .expect("dead job");
    assert!(worker::raise_alert(&t.services).await.expect("alert"));
    assert!(!worker::raise_alert(&t.services).await.expect("alert"));
    worker::run_once(&t.services).await.expect("tick");
    let sent = std::mem::take(&mut *mailer.sent.lock().expect("lock"));
    assert!(
        sent.iter()
            .any(|m| m.starts_with("pengelola@example.test") && m.contains("latar yang gagal"))
    );
    sqlx::query("DELETE FROM outbox_events WHERE id = $1 OR event_type = 'mail.alert'")
        .bind(dead)
        .execute(&t.pool)
        .await
        .expect("clean");
}

#[tokio::test]
async fn one_account_cannot_fill_the_database() {
    let Some(_) = database_url() else {
        eprintln!("SKIP account limit: TEST_DATABASE_URL is not set");
        return;
    };
    let t = build_test_app(256 * 1024, |_| {}).await;
    let email = format!("penuh-{}@example.test", Uuid::new_v4().simple());
    let (user_id, cookie) = create_user(&t, &email, PASSWORD_A).await;
    let fill = async |rows: i32| {
        sqlx::query(
            "INSERT INTO items (owner_user_id, name) SELECT $1, 'x' FROM generate_series(1, $2)",
        )
        .bind(user_id)
        .bind(rows)
        .execute(&t.pool)
        .await
        .expect("fill");
    };
    fill(4_999).await;
    let item = json!({ "name": "Kulkas" });
    assert_eq!(
        post(&t, "/items", &cookie, &item).await.status,
        StatusCode::CREATED
    );
    let refused = post(&t, "/items", &cookie, &item).await;
    assert_eq!(refused.status, StatusCode::CONFLICT);
    assert_eq!(refused.error_code(), "account_limit");
}
