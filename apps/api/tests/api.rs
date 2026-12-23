//! End-to-end integration tests against a real PostgreSQL instance, local
//! private storage, the built-in fail-closed scanner, and the file mail sink.
//!
//! Set `TEST_DATABASE_URL` to run them, for example:
//! `postgres://keepsafe:keepsafe@127.0.0.1:55432/keepsafe` (port bebas).
//! Without it the tests report that they were skipped.

use std::path::{Path, PathBuf};

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use chrono::{Duration, NaiveDate};
use http_body_util::BodyExt;
use keepsafe_api::{AppState, router};
use keepsafe_application::Services;
use keepsafe_application::ports::RateLimiter;
use keepsafe_infra::db;
use keepsafe_infra::rate_limit::PostgresRateLimiter;
use keepsafe_infra::settings::{RateLimitDriver, ScannerSettings, Settings};
use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::sync::OnceCell;
use tower::ServiceExt;
use uuid::Uuid;

const ORIGIN: &str = "http://localhost:5173";
const PASSWORD_A: &str = "frasa sandi panjang untuk akun pertama";
const PASSWORD_A2: &str = "frasa sandi panjang pengganti kedua";
const PASSWORD_B: &str = "frasa sandi panjang untuk akun kedua";

static MIGRATED: OnceCell<()> = OnceCell::const_new();

fn database_url() -> Option<String> {
    std::env::var("TEST_DATABASE_URL")
        .ok()
        .filter(|value| !value.is_empty())
}

struct TestApp {
    app: Router,
    services: Services,
    pool: PgPool,
    base_dir: PathBuf,
    mail_dir: PathBuf,
    upload_max: usize,
}

impl Drop for TestApp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base_dir);
    }
}

async fn build_test_app(upload_max_bytes: u64, configure: impl FnOnce(&mut Settings)) -> TestApp {
    static INIT_TRACING: std::sync::Once = std::sync::Once::new();
    INIT_TRACING.call_once(|| {
        let _ = tracing_subscriber::fmt()
            .with_env_filter("keepsafe_application=debug,keepsafe_api=warn,keepsafe_infra=warn")
            .with_test_writer()
            .try_init();
    });
    let url = database_url().expect("TEST_DATABASE_URL");
    let base_dir = std::env::temp_dir().join(format!("keepsafe-it-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&base_dir).expect("temp dir");
    let mut settings = Settings::for_tests(url.clone(), &base_dir);
    settings.upload_max_bytes = upload_max_bytes;
    configure(&mut settings);
    let pool = db::connect(&url, settings.db_max_connections)
        .await
        .expect("connect db");
    MIGRATED
        .get_or_init(|| async {
            db::migrate(&pool).await.expect("apply migrations");
        })
        .await;
    let services = settings
        .build_services(pool.clone())
        .await
        .expect("services");
    let state = AppState::from_settings(&settings, services.clone());
    let mail_dir = base_dir.join("mail");
    TestApp {
        app: router(state),
        services,
        pool,
        base_dir,
        mail_dir,
        upload_max: upload_max_bytes as usize,
    }
}

struct Opts<'a> {
    cookie: Option<&'a str>,
    origin: Option<&'a str>,
    body: Option<Vec<u8>>,
    content_type: Option<&'a str>,
    headers: Vec<(&'a str, &'a str)>,
}

impl<'a> Opts<'a> {
    fn new() -> Self {
        Self {
            cookie: None,
            origin: Some(ORIGIN),
            body: None,
            content_type: None,
            headers: Vec::new(),
        }
    }

    fn cookie(mut self, cookie: &'a str) -> Self {
        self.cookie = Some(cookie);
        self
    }

    fn no_origin(mut self) -> Self {
        self.origin = None;
        self
    }

    fn origin(mut self, origin: &'a str) -> Self {
        self.origin = Some(origin);
        self
    }

    fn json(mut self, value: &Value) -> Self {
        self.body = Some(serde_json::to_vec(value).expect("json"));
        self.content_type = Some("application/json");
        self
    }

    fn raw(mut self, bytes: Vec<u8>, content_type: &'a str) -> Self {
        self.body = Some(bytes);
        self.content_type = Some(content_type);
        self
    }

    fn header(mut self, name: &'a str, value: &'a str) -> Self {
        self.headers.push((name, value));
        self
    }
}

struct Resp {
    status: StatusCode,
    headers: axum::http::HeaderMap,
    bytes: Vec<u8>,
    json: Option<Value>,
}

impl Resp {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|value| value.to_str().ok())
    }

    fn body_json(&self) -> &Value {
        self.json.as_ref().expect("response has a JSON body")
    }

    fn error_code(&self) -> &str {
        self.body_json()["error"]["code"].as_str().unwrap_or("")
    }

    fn set_cookie(&self) -> Option<String> {
        self.header("set-cookie")
            .map(|value| value.split(';').next().unwrap_or(value).to_string())
    }
}

async fn send(app: &Router, method: Method, path: &str, opts: Opts<'_>) -> Resp {
    let mut builder = Request::builder().method(method).uri(path);
    if let Some(cookie) = opts.cookie {
        builder = builder.header(header::COOKIE, cookie);
    }
    if let Some(origin) = opts.origin {
        builder = builder.header(header::ORIGIN, origin);
    }
    if let Some(content_type) = opts.content_type {
        builder = builder.header(header::CONTENT_TYPE, content_type);
    }
    for (name, value) in &opts.headers {
        builder = builder.header(*name, *value);
    }
    let body = opts.body.map(Body::from).unwrap_or_else(Body::empty);
    let request = builder.body(body).expect("valid request");
    let response = app.clone().oneshot(request).await.expect("response");
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes()
        .to_vec();
    let json = serde_json::from_slice(&bytes).ok();
    Resp {
        status,
        headers,
        bytes,
        json,
    }
}

fn hex_token_in(text: &str) -> Option<String> {
    let (_, rest) = text.split_once("token=")?;
    let token: String = rest.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
    (token.len() >= 32).then_some(token)
}

fn latest_mail_token(mail_dir: &Path) -> (PathBuf, String) {
    let mut entries: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(mail_dir)
        .expect("mail dir")
        .filter_map(|entry| entry.ok())
        .map(|entry| {
            let modified = entry
                .metadata()
                .and_then(|meta| meta.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            (modified, entry.path())
        })
        .collect();
    entries.sort_by_key(|(time, _)| *time);
    let (_, path) = entries.pop().expect("at least one mail");
    let text = std::fs::read_to_string(&path).expect("read mail");
    let token = hex_token_in(&text).expect("token in mail");
    (path, token)
}

fn mail_count(mail_dir: &Path) -> usize {
    std::fs::read_dir(mail_dir)
        .map(|entries| entries.count())
        .unwrap_or(0)
}

async fn register(app: &Router, email: &str, password: &str) -> Resp {
    send(
        app,
        Method::POST,
        "/api/v1/auth/register",
        Opts::new().json(&json!({ "email": email, "password": password })),
    )
    .await
}

async fn verify_latest(app: &Router, mail_dir: &Path) -> String {
    let (_, token) = latest_mail_token(mail_dir);
    let response = send(
        app,
        Method::POST,
        "/api/v1/auth/verify-email",
        Opts::new().json(&json!({ "token": token })),
    )
    .await;
    assert_eq!(
        response.status,
        StatusCode::NO_CONTENT,
        "verify: {:?}",
        response.json
    );
    token
}

async fn login(app: &Router, email: &str, password: &str) -> Resp {
    send(
        app,
        Method::POST,
        "/api/v1/auth/login",
        Opts::new().json(&json!({ "email": email, "password": password })),
    )
    .await
}

/// Register, verify, and log in a fresh user. Returns (user_id, cookie).
async fn create_user(t: &TestApp, email: &str, password: &str) -> (Uuid, String) {
    let response = register(&t.app, email, password).await;
    assert_eq!(response.status, StatusCode::ACCEPTED);
    verify_latest(&t.app, &t.mail_dir).await;
    let response = login(&t.app, email, password).await;
    assert_eq!(
        response.status,
        StatusCode::OK,
        "login: {:?}",
        response.json
    );
    let cookie = response.set_cookie().expect("session cookie");
    let user_id = response.body_json()["id"]
        .as_str()
        .expect("user id")
        .parse()
        .expect("uuid");
    (user_id, cookie)
}

fn minimal_pdf() -> Vec<u8> {
    let mut pdf =
        b"%PDF-1.7\n1 0 obj\n<< /Type /Catalog >>\nendobj\ntrailer\n<< /Root 1 0 R >>\n".to_vec();
    pdf.extend_from_slice(&[b' '; 64]);
    pdf.extend_from_slice(b"%%EOF\n");
    pdf
}

async fn create_item(app: &Router, cookie: &str, name: &str) -> Uuid {
    let response = send(
        app,
        Method::POST,
        "/api/v1/items",
        Opts::new()
            .cookie(cookie)
            .json(&json!({ "name": name, "price": "1250000.50" })),
    )
    .await;
    assert_eq!(
        response.status,
        StatusCode::CREATED,
        "create item: {:?}",
        response.json
    );
    response.body_json()["id"]
        .as_str()
        .expect("item id")
        .parse()
        .expect("uuid")
}

async fn reserve_document(
    app: &Router,
    cookie: &str,
    title: &str,
    key: &str,
    item_id: Option<Uuid>,
) -> Resp {
    send(
        app,
        Method::POST,
        "/api/v1/documents",
        Opts::new()
            .cookie(cookie)
            .header("idempotency-key", key)
            .json(&json!({
                "title": title,
                "category": "receipt",
                "item_id": item_id,
            })),
    )
    .await
}

async fn upload_pdf(
    app: &Router,
    cookie: &str,
    doc_id: &str,
    filename: &str,
    bytes: &[u8],
) -> Resp {
    let encoded = percent_encode_filename(filename);
    send(
        app,
        Method::PUT,
        &format!("/api/v1/documents/{doc_id}/content"),
        Opts::new()
            .cookie(cookie)
            .header("x-file-name", &encoded)
            .raw(bytes.to_vec(), "application/pdf"),
    )
    .await
}

fn percent_encode_filename(name: &str) -> String {
    let mut out = String::new();
    for byte in name.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_') {
            out.push(*byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

async fn run_worker_until_quiet(t: &TestApp, max_ticks: usize) {
    for _ in 0..max_ticks {
        let report = keepsafe_application::worker::run_once(&t.services)
            .await
            .expect("worker tick");
        if report.completed == 0 && report.retried == 0 && report.dead == 0 {
            break;
        }
    }
    let _ = keepsafe_application::worker::run_reconcile(&t.services)
        .await
        .expect("reconcile");
}

// ---------------------------------------------------------------------------
// Main journey
// ---------------------------------------------------------------------------

#[tokio::test]
async fn full_security_and_privacy_journey() {
    let Some(_) = database_url() else {
        eprintln!("SKIP full_security_and_privacy_journey: TEST_DATABASE_URL is not set");
        return;
    };
    // 256 KiB upload ceiling for the test so the oversize case is cheap.
    let t = build_test_app(256 * 1024, |_| {}).await;
    let unique = Uuid::new_v4().simple().to_string();
    let email_a = format!("akun-a-{unique}@example.test");
    let email_b = format!("akun-b-{unique}@example.test");

    // --- Health & envelope ------------------------------------------------
    let live = send(&t.app, Method::GET, "/api/v1/health/live", Opts::new()).await;
    assert_eq!(live.status, StatusCode::OK);
    let ready = send(&t.app, Method::GET, "/api/v1/health/ready", Opts::new()).await;
    assert_eq!(ready.status, StatusCode::OK, "ready: {:?}", ready.json);
    assert!(ready.header("x-request-id").is_some());
    assert_eq!(ready.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(ready.header("x-frame-options"), Some("DENY"));

    let missing = send(&t.app, Method::GET, "/api/v1/tidak-ada", Opts::new()).await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
    assert_eq!(missing.error_code(), "not_found");
    assert!(missing.body_json()["error"]["request_id"].is_string());

    // --- CSRF -------------------------------------------------------------
    let no_origin = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/register",
        Opts::new().no_origin().json(
            &json!({ "email": format!("csrf-{unique}@example.test"), "password": PASSWORD_A }),
        ),
    )
    .await;
    assert_eq!(no_origin.status, StatusCode::FORBIDDEN);
    assert_eq!(no_origin.error_code(), "csrf_failed");

    let bad_origin = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/register",
        Opts::new().origin("https://evil.example").json(
            &json!({ "email": format!("csrf2-{unique}@example.test"), "password": PASSWORD_A }),
        ),
    )
    .await;
    assert_eq!(bad_origin.status, StatusCode::FORBIDDEN);
    assert_eq!(bad_origin.error_code(), "csrf_failed");

    // Fetch Metadata cross-site / no-cors are rejected even with a valid Origin.
    let cross_site = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/register",
        Opts::new().header("sec-fetch-site", "cross-site").json(
            &json!({ "email": format!("csrf3-{unique}@example.test"), "password": PASSWORD_A }),
        ),
    )
    .await;
    assert_eq!(cross_site.status, StatusCode::FORBIDDEN);
    let no_cors = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/register",
        Opts::new()
            .header("sec-fetch-site", "same-origin")
            .header("sec-fetch-mode", "no-cors")
            .json(
                &json!({ "email": format!("csrf4-{unique}@example.test"), "password": PASSWORD_A }),
            ),
    )
    .await;
    assert_eq!(no_cors.status, StatusCode::FORBIDDEN);
    // A browser-like same-origin request passes.
    let browser_like = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/register",
        Opts::new()
            .header("sec-fetch-site", "same-origin")
            .header("sec-fetch-mode", "cors")
            .json(
                &json!({ "email": format!("csrf5-{unique}@example.test"), "password": PASSWORD_A }),
            ),
    )
    .await;
    assert_eq!(
        browser_like.status,
        StatusCode::ACCEPTED,
        "browser-like register: {:?}",
        browser_like.json
    );
    // Consume the mail from that registration so later token lookups stay deterministic.
    let _ = latest_mail_token(&t.mail_dir);

    // --- Registration & verification --------------------------------------
    let weak = register(&t.app, &email_a, "pendek").await;
    assert_eq!(weak.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(weak.error_code(), "validation_error");
    assert!(
        weak.body_json()["error"]["fields"]
            .as_array()
            .is_some_and(|fields| !fields.is_empty())
    );

    let unknown_field = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/register",
        Opts::new().json(&json!({ "email": email_a, "password": PASSWORD_A, "is_admin": true })),
    )
    .await;
    assert_eq!(unknown_field.status, StatusCode::UNPROCESSABLE_ENTITY);

    let before = mail_count(&t.mail_dir);
    assert_eq!(
        register(&t.app, &email_a, PASSWORD_A).await.status,
        StatusCode::ACCEPTED
    );
    assert_eq!(mail_count(&t.mail_dir), before + 1);
    let first_mail = latest_mail_token(&t.mail_dir).0;
    let email_text = std::fs::read_to_string(&first_mail).expect("mail");
    assert!(email_text.contains("/verify-email?token="));
    assert!(!email_text.contains(PASSWORD_A));

    // Unverified login is refused.
    let unverified = login(&t.app, &email_a, PASSWORD_A).await;
    assert_eq!(unverified.status, StatusCode::FORBIDDEN);
    assert_eq!(unverified.error_code(), "email_not_verified");

    // Re-registering an unverified account rotates the token and invalidates the old one.
    let first_token = latest_mail_token(&t.mail_dir).1;
    assert_eq!(
        register(&t.app, &email_a, PASSWORD_A).await.status,
        StatusCode::ACCEPTED
    );
    let second_token = latest_mail_token(&t.mail_dir).1;
    assert_ne!(first_token, second_token);
    let old_token_resp = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/verify-email",
        Opts::new().json(&json!({ "token": first_token })),
    )
    .await;
    assert_eq!(old_token_resp.status, StatusCode::BAD_REQUEST);
    assert_eq!(old_token_resp.error_code(), "invalid_token");
    verify_latest(&t.app, &t.mail_dir).await;
    // One-time use.
    let replay = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/verify-email",
        Opts::new().json(&json!({ "token": second_token })),
    )
    .await;
    assert_eq!(replay.status, StatusCode::BAD_REQUEST);
    assert_eq!(replay.error_code(), "invalid_token");

    // Verified re-registration is generic and sends no mail.
    let before = mail_count(&t.mail_dir);
    let verified_again = register(&t.app, &email_a, PASSWORD_A).await;
    assert_eq!(verified_again.status, StatusCode::ACCEPTED);
    assert_eq!(mail_count(&t.mail_dir), before);

    // Login sets a hardened cookie and never returns the raw token in JSON.
    let login_a = login(&t.app, &email_a, PASSWORD_A).await;
    assert_eq!(login_a.status, StatusCode::OK);
    let raw_cookie = login_a
        .header("set-cookie")
        .expect("set-cookie")
        .to_string();
    assert!(raw_cookie.contains("HttpOnly"));
    assert!(raw_cookie.contains("SameSite=Lax"));
    assert!(raw_cookie.contains("Path=/"));
    assert!(raw_cookie.contains("Max-Age="));
    assert!(!raw_cookie.contains("Domain="));
    let cookie_a = login_a.set_cookie().expect("cookie");
    let token_value = cookie_a.split_once('=').expect("name=value").1.to_string();
    assert!(
        !login_a
            .bytes
            .windows(token_value.len())
            .any(|w| w == token_value.as_bytes())
    );
    assert_eq!(login_a.body_json()["email"], email_a);
    let (user_a, cookie_a2) = (
        login_a.body_json()["id"]
            .as_str()
            .unwrap()
            .parse::<Uuid>()
            .unwrap(),
        cookie_a.clone(),
    );

    let me = send(
        &t.app,
        Method::GET,
        "/api/v1/auth/me",
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(me.status, StatusCode::OK);
    assert_eq!(me.body_json()["email"], email_a);
    let me_anon = send(&t.app, Method::GET, "/api/v1/auth/me", Opts::new()).await;
    assert_eq!(me_anon.status, StatusCode::UNAUTHORIZED);
    assert!(me_anon.body_json()["error"]["request_id"].is_string());
    // Safe GET is not blocked by an unrelated Origin.
    let me_evil_origin = send(
        &t.app,
        Method::GET,
        "/api/v1/auth/me",
        Opts::new().cookie(&cookie_a).origin("https://evil.example"),
    )
    .await;
    assert_eq!(me_evil_origin.status, StatusCode::OK);

    // Second user.
    let (user_b, cookie_b) = create_user(&t, &email_b, PASSWORD_B).await;
    // Discard the first session cookie for A; keep using cookie_a.
    let _ = cookie_a2;

    // --- Items and IDOR matrix --------------------------------------------
    let item_a = create_item(&t.app, &cookie_a, "Laptop kerja").await;
    let item_a2 = create_item(&t.app, &cookie_a, "Kamera").await;
    assert_ne!(item_a, item_a2);
    let get_item = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/items/{item_a}"),
        Opts::new().cookie(&cookie_b),
    )
    .await;
    assert_eq!(
        get_item.status,
        StatusCode::NOT_FOUND,
        "B must not read A's item"
    );
    let patch_item = send(
        &t.app,
        Method::PATCH,
        &format!("/api/v1/items/{item_a}"),
        Opts::new()
            .cookie(&cookie_b)
            .json(&json!({ "name": "Dibajak" })),
    )
    .await;
    assert_eq!(patch_item.status, StatusCode::NOT_FOUND);
    let delete_item = send(
        &t.app,
        Method::DELETE,
        &format!("/api/v1/items/{item_a}"),
        Opts::new().cookie(&cookie_b),
    )
    .await;
    assert_eq!(delete_item.status, StatusCode::NOT_FOUND);
    let list_b = send(
        &t.app,
        Method::GET,
        "/api/v1/items",
        Opts::new().cookie(&cookie_b),
    )
    .await;
    assert_eq!(list_b.status, StatusCode::OK);
    assert_eq!(list_b.body_json()["items"].as_array().unwrap().len(), 0);
    // PATCH can clear nullable fields with explicit null.
    let patch_own = send(
        &t.app,
        Method::PATCH,
        &format!("/api/v1/items/{item_a2}"),
        Opts::new()
            .cookie(&cookie_a)
            .json(&json!({ "description": "Kamera mirrorless", "merchant": "Toko Resmi" })),
    )
    .await;
    assert_eq!(patch_own.status, StatusCode::OK);
    assert_eq!(patch_own.body_json()["price"], "1250000.50");
    let clear_desc = send(
        &t.app,
        Method::PATCH,
        &format!("/api/v1/items/{item_a2}"),
        Opts::new()
            .cookie(&cookie_a)
            .json(&json!({ "description": null })),
    )
    .await;
    assert_eq!(clear_desc.status, StatusCode::OK);
    assert!(clear_desc.body_json()["description"].is_null());

    // --- Documents: upload, scanning, download, EICAR, oversize -----------
    let no_key = send(
        &t.app,
        Method::POST,
        "/api/v1/documents",
        Opts::new()
            .cookie(&cookie_a)
            .json(&json!({ "title": "Tanpa kunci", "category": "receipt" })),
    )
    .await;
    assert_eq!(no_key.status, StatusCode::UNPROCESSABLE_ENTITY);

    let idem_key = format!("idem-{unique}-1");
    let reserve = reserve_document(&t.app, &cookie_a, "Nota Laptop", &idem_key, Some(item_a)).await;
    assert_eq!(
        reserve.status,
        StatusCode::ACCEPTED,
        "reserve: {:?}",
        reserve.json
    );
    assert_eq!(reserve.body_json()["status"], "pending_upload");
    let doc2_id = reserve.body_json()["id"].as_str().unwrap().to_string();
    let doc2_file_id = reserve.body_json()["file_id"].as_str().unwrap().to_string();
    let upload_url = reserve.body_json()["upload_url"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(upload_url.starts_with("/api/v1/documents/"));
    // Replay with identical payload returns the same document.
    let replay_reserve =
        reserve_document(&t.app, &cookie_a, "Nota Laptop", &idem_key, Some(item_a)).await;
    assert_eq!(replay_reserve.status, StatusCode::ACCEPTED);
    assert_eq!(replay_reserve.body_json()["id"], doc2_id.as_str());
    // Reusing the key with a different payload conflicts.
    let conflict =
        reserve_document(&t.app, &cookie_a, "Judul Berbeda", &idem_key, Some(item_a)).await;
    assert_eq!(conflict.status, StatusCode::CONFLICT);
    assert_eq!(conflict.error_code(), "idempotency_conflict");

    // Cross-user access to A's document.
    let b_get_doc = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/documents/{doc2_id}"),
        Opts::new().cookie(&cookie_b),
    )
    .await;
    assert_eq!(b_get_doc.status, StatusCode::NOT_FOUND);
    let b_status_doc = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/documents/{doc2_id}/status"),
        Opts::new().cookie(&cookie_b),
    )
    .await;
    assert_eq!(b_status_doc.status, StatusCode::NOT_FOUND);
    let b_upload_doc = send(
        &t.app,
        Method::PUT,
        &format!("/api/v1/documents/{doc2_id}/content"),
        Opts::new()
            .cookie(&cookie_b)
            .raw(minimal_pdf(), "application/pdf"),
    )
    .await;
    assert_eq!(b_upload_doc.status, StatusCode::NOT_FOUND);
    let b_download_doc = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/documents/{doc2_id}/content"),
        Opts::new().cookie(&cookie_b),
    )
    .await;
    assert_eq!(b_download_doc.status, StatusCode::NOT_FOUND);
    let b_link_item = reserve_document(
        &t.app,
        &cookie_b,
        "Item orang lain",
        &format!("idem-{unique}-b"),
        Some(item_a),
    )
    .await;
    assert_eq!(b_link_item.status, StatusCode::NOT_FOUND);
    let b_delete_doc = send(
        &t.app,
        Method::DELETE,
        &format!("/api/v1/documents/{doc2_id}"),
        Opts::new().cookie(&cookie_b),
    )
    .await;
    assert_eq!(b_delete_doc.status, StatusCode::NOT_FOUND);

    // Magic-byte spoofing: text/plain bytes with a .pdf filename are rejected.
    let spoof_key = format!("idem-{unique}-spoof");
    let spoof = reserve_document(&t.app, &cookie_a, "Palsu", &spoof_key, None).await;
    assert_eq!(spoof.status, StatusCode::ACCEPTED);
    let spoof_id = spoof.body_json()["id"].as_str().unwrap().to_string();
    let spoof_upload = send(
        &t.app,
        Method::PUT,
        &format!("/api/v1/documents/{spoof_id}/content"),
        Opts::new()
            .cookie(&cookie_a)
            .header("x-file-name", "laporan.pdf")
            .raw(
                b"ini hanya teks biasa, bukan PDF".to_vec(),
                "application/pdf",
            ),
    )
    .await;
    assert_eq!(spoof_upload.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    let spoof_status = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/documents/{spoof_id}/status"),
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(spoof_status.body_json()["status"], "rejected");
    assert_eq!(
        spoof_status.body_json()["scan_result"],
        "content_type_unsupported"
    );
    // Rejected files cannot be retried.
    let retry_rejected = upload_pdf(&t.app, &cookie_a, &spoof_id, "lagi.pdf", &minimal_pdf()).await;
    assert_eq!(retry_rejected.status, StatusCode::CONFLICT);

    // Oversize rejected before storing (Content-Length + body ceiling).
    let big_key = format!("idem-{unique}-big");
    let big = reserve_document(&t.app, &cookie_a, "Besar", &big_key, None).await;
    let big_id = big.body_json()["id"].as_str().unwrap().to_string();
    let oversized = vec![b'%'; t.upload_max + 1];
    let big_upload = send(
        &t.app,
        Method::PUT,
        &format!("/api/v1/documents/{big_id}/content"),
        Opts::new()
            .cookie(&cookie_a)
            .raw(oversized, "application/pdf"),
    )
    .await;
    assert_eq!(big_upload.status, StatusCode::PAYLOAD_TOO_LARGE);
    let big_status = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/documents/{big_id}/status"),
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(big_status.body_json()["status"], "pending_upload");

    // Clean PDF upload: unicode filename, wrapped in its own filename.
    let pdf = minimal_pdf();
    let upload = upload_pdf(&t.app, &cookie_a, &doc2_id, "Nota Laptop Ñ.pdf", &pdf).await;
    assert_eq!(
        upload.status,
        StatusCode::ACCEPTED,
        "upload: {:?}",
        upload.json
    );
    assert_eq!(upload.body_json()["status"], "scanning");
    // Fail closed: not downloadable before the worker marks it available.
    let early_download = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/documents/{doc2_id}/content"),
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(early_download.status, StatusCode::CONFLICT);
    assert_eq!(early_download.error_code(), "file_not_available");

    run_worker_until_quiet(&t, 4).await;
    let doc2_status = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/documents/{doc2_id}/status"),
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(
        doc2_status.body_json()["status"],
        "available",
        "status: {:?}",
        doc2_status.json
    );
    assert_eq!(doc2_status.body_json()["scan_result"], "clean");

    let download = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/documents/{doc2_id}/content"),
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(download.status, StatusCode::OK);
    assert_eq!(download.bytes, pdf);
    assert_eq!(download.header("content-type"), Some("application/pdf"));
    let disposition = download
        .header("content-disposition")
        .expect("content-disposition");
    assert!(disposition.starts_with("attachment;"));
    assert!(disposition.contains("filename=\"Nota Laptop.pdf\""));
    assert!(disposition.contains("filename*=UTF-8''Nota%20Laptop%20%C3%91.pdf"));
    assert_eq!(download.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(download.header("cache-control"), Some("private, no-store"));
    assert_eq!(
        download.header("content-security-policy"),
        Some("default-src 'none'; sandbox")
    );

    let doc2_detail = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/documents/{doc2_id}"),
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(doc2_detail.status, StatusCode::OK);
    assert_eq!(
        doc2_detail.body_json()["original_filename"],
        "Nota Laptop Ñ.pdf"
    );
    assert_eq!(doc2_detail.body_json()["item_name"], "Laptop kerja");
    assert!(doc2_detail.body_json()["sha256_hex"].is_string());
    assert_eq!(doc2_detail.body_json()["category"], "receipt");

    // EICAR test string inside a structurally valid PDF must be rejected and purged.
    let eicar_key = format!("idem-{unique}-eicar");
    let eicar_reserve = reserve_document(&t.app, &cookie_a, "EICAR", &eicar_key, None).await;
    let eicar_id = eicar_reserve.body_json()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let eicar_file_id = eicar_reserve.body_json()["file_id"]
        .as_str()
        .unwrap()
        .to_string();
    let mut eicar_pdf = minimal_pdf();
    eicar_pdf.extend_from_slice(b"\nEICAR-STANDARD-ANTIVIRUS-TEST-FILE\n");
    let eicar_upload = upload_pdf(&t.app, &cookie_a, &eicar_id, "eicar.pdf", &eicar_pdf).await;
    assert_eq!(eicar_upload.status, StatusCode::ACCEPTED);
    run_worker_until_quiet(&t, 4).await;
    let eicar_status = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/documents/{eicar_id}/status"),
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(
        eicar_status.body_json()["status"],
        "rejected",
        "eicar: {:?}",
        eicar_status.json
    );
    assert_eq!(eicar_status.body_json()["scan_result"], "malware_detected");
    let eicar_download = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/documents/{eicar_id}/content"),
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(eicar_download.status, StatusCode::CONFLICT);
    // Neither clean nor quarantine objects remain for the rejected file.
    let clean_after = t.services.storage.list("clean/").await.expect("list clean");
    assert!(
        !clean_after
            .iter()
            .any(|object| object.key == format!("clean/{eicar_file_id}"))
    );
    let quarantine_after = t
        .services
        .storage
        .list("quarantine/")
        .await
        .expect("list quarantine");
    assert!(
        !quarantine_after
            .iter()
            .any(|object| object.key == format!("quarantine/{eicar_file_id}"))
    );

    // --- Warranties, reminders, linking -----------------------------------
    let today: NaiveDate = sqlx::query_scalar("SELECT (now() AT TIME ZONE 'Asia/Jakarta')::date")
        .fetch_one(&t.pool)
        .await
        .expect("today");
    let end_soon = today + Duration::days(10);
    let bad_range = send(
        &t.app,
        Method::POST,
        "/api/v1/warranties",
        Opts::new().cookie(&cookie_a).json(&json!({
            "item_id": item_a, "start_date": end_soon, "end_date": today
        })),
    )
    .await;
    assert_eq!(bad_range.status, StatusCode::UNPROCESSABLE_ENTITY);
    let foreign_item = send(
        &t.app,
        Method::POST,
        "/api/v1/warranties",
        Opts::new()
            .cookie(&cookie_b)
            .json(&json!({ "item_id": item_a, "end_date": end_soon })),
    )
    .await;
    assert_eq!(foreign_item.status, StatusCode::NOT_FOUND);

    let warranty_resp = send(
        &t.app,
        Method::POST,
        "/api/v1/warranties",
        Opts::new().cookie(&cookie_a).json(&json!({
            "item_id": item_a,
            "provider": "PT Garansi Resmi",
            "start_date": today - Duration::days(355),
            "end_date": end_soon,
            "terms": "Garansi resmi 1 tahun."
        })),
    )
    .await;
    assert_eq!(
        warranty_resp.status,
        StatusCode::CREATED,
        "warranty: {:?}",
        warranty_resp.json
    );
    let warranty_id = warranty_resp.body_json()["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(warranty_resp.body_json()["status"], "expiring_soon");
    assert_eq!(warranty_resp.body_json()["days_remaining"], 10);
    assert_eq!(warranty_resp.body_json()["document_ids"], json!([]));

    // Link/unlink, owner-scoped.
    let link = send(
        &t.app,
        Method::POST,
        &format!("/api/v1/warranties/{warranty_id}/documents"),
        Opts::new()
            .cookie(&cookie_a)
            .json(&json!({ "document_id": doc2_id })),
    )
    .await;
    assert_eq!(link.status, StatusCode::NO_CONTENT);
    let link_again = send(
        &t.app,
        Method::POST,
        &format!("/api/v1/warranties/{warranty_id}/documents"),
        Opts::new()
            .cookie(&cookie_a)
            .json(&json!({ "document_id": doc2_id })),
    )
    .await;
    assert_eq!(link_again.status, StatusCode::NO_CONTENT);
    let w_view = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/warranties/{warranty_id}"),
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(w_view.body_json()["document_ids"], json!([doc2_id]));
    let b_link = send(
        &t.app,
        Method::POST,
        &format!("/api/v1/warranties/{warranty_id}/documents"),
        Opts::new()
            .cookie(&cookie_b)
            .json(&json!({ "document_id": doc2_id })),
    )
    .await;
    assert_eq!(b_link.status, StatusCode::NOT_FOUND);
    let b_read_warranty = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/warranties/{warranty_id}"),
        Opts::new().cookie(&cookie_b),
    )
    .await;
    assert_eq!(b_read_warranty.status, StatusCode::NOT_FOUND);
    let b_delete_warranty = send(
        &t.app,
        Method::DELETE,
        &format!("/api/v1/warranties/{warranty_id}"),
        Opts::new().cookie(&cookie_b),
    )
    .await;
    assert_eq!(b_delete_warranty.status, StatusCode::NOT_FOUND);
    let doc_detail = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/documents/{doc2_id}"),
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(
        doc_detail.body_json()["linked_warranties"][0]["id"],
        warranty_id.as_str()
    );
    assert_eq!(
        doc_detail.body_json()["linked_warranties"][0]["status"],
        "expiring_soon"
    );

    // Status filters.
    let filtered = send(
        &t.app,
        Method::GET,
        "/api/v1/warranties?status=expiring_soon",
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(filtered.status, StatusCode::OK);
    assert_eq!(filtered.body_json()["items"].as_array().unwrap().len(), 1);
    let filtered_active = send(
        &t.app,
        Method::GET,
        "/api/v1/warranties?status=active",
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(
        filtered_active.body_json()["items"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    let bad_status = send(
        &t.app,
        Method::GET,
        "/api/v1/warranties?status=nope",
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(bad_status.status, StatusCode::UNPROCESSABLE_ENTITY);

    // Update expiry: stale pending reminders cancelled, new schedule materialized.
    let update_w = send(
        &t.app,
        Method::PATCH,
        &format!("/api/v1/warranties/{warranty_id}"),
        Opts::new()
            .cookie(&cookie_a)
            .json(&json!({ "end_date": today + Duration::days(20) })),
    )
    .await;
    assert_eq!(update_w.status, StatusCode::OK);
    assert_eq!(update_w.body_json()["status"], "expiring_soon");
    let reminder_rows: Vec<(i32, NaiveDate, String)> = sqlx::query_as(
        "SELECT offset_days, scheduled_for, status FROM reminders WHERE warranty_id = $1 ORDER BY scheduled_for, offset_days",
    )
    .bind(warranty_id.parse::<Uuid>().unwrap())
    .fetch_all(&t.pool)
    .await
    .unwrap();
    assert!(
        reminder_rows
            .iter()
            .any(|(offset, date, status)| *offset == 7
                && *date == today + Duration::days(3)
                && status == "cancelled")
    );
    assert!(
        reminder_rows
            .iter()
            .any(|(offset, date, status)| *offset == 14
                && *date == today + Duration::days(6)
                && status == "scheduled")
    );
    assert!(
        reminder_rows
            .iter()
            .any(|(offset, date, status)| *offset == 7
                && *date == today + Duration::days(13)
                && status == "scheduled")
    );
    assert!(
        !reminder_rows
            .iter()
            .any(|(offset, _, status)| *offset == 30 && status == "scheduled")
    );

    // Reverting the expiry reactivates the cancelled slot instead of duplicating it.
    let revert_w = send(
        &t.app,
        Method::PATCH,
        &format!("/api/v1/warranties/{warranty_id}"),
        Opts::new()
            .cookie(&cookie_a)
            .json(&json!({ "end_date": end_soon })),
    )
    .await;
    assert_eq!(revert_w.status, StatusCode::OK);
    let active_rows: Vec<(i32, NaiveDate, String)> = sqlx::query_as(
        "SELECT offset_days, scheduled_for, status FROM reminders WHERE warranty_id = $1 AND status = 'scheduled'",
    )
    .bind(warranty_id.parse::<Uuid>().unwrap())
    .fetch_all(&t.pool)
    .await
    .unwrap();
    assert_eq!(active_rows.len(), 1);
    assert_eq!(active_rows[0].0, 7);
    assert_eq!(active_rows[0].1, today + Duration::days(3));

    // A warranty ending in exactly 30 days schedules its 30-day reminder for today,
    // which the worker then delivers.
    let due_warranty = send(
        &t.app,
        Method::POST,
        "/api/v1/warranties",
        Opts::new().cookie(&cookie_a).json(&json!({
            "item_id": item_a2,
            "provider": "Toko Kamera",
            "end_date": today + Duration::days(30)
        })),
    )
    .await;
    assert_eq!(due_warranty.status, StatusCode::CREATED);
    let due_warranty_id = due_warranty.body_json()["id"].as_str().unwrap().to_string();
    assert_eq!(due_warranty.body_json()["status"], "expiring_soon");
    assert_eq!(due_warranty.body_json()["days_remaining"], 30);
    let due_reminders: Vec<(i32, NaiveDate, String)> = sqlx::query_as(
        "SELECT offset_days, scheduled_for, status FROM reminders WHERE warranty_id = $1",
    )
    .bind(due_warranty_id.parse::<Uuid>().unwrap())
    .fetch_all(&t.pool)
    .await
    .unwrap();
    // Only the 30-day slot for today and the 14/7 slots for the future exist.
    assert_eq!(due_reminders.len(), 3);
    assert!(
        due_reminders
            .iter()
            .any(|(offset, date, status)| *offset == 30 && *date == today && status == "scheduled")
    );

    run_worker_until_quiet(&t, 3).await;
    let reminders_a = send(
        &t.app,
        Method::GET,
        "/api/v1/reminders?filter=unread",
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(reminders_a.status, StatusCode::OK);
    assert_eq!(reminders_a.body_json()["unread_count"], 1);
    let reminder_id = reminders_a.body_json()["items"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(reminders_a.body_json()["items"][0]["status"], "delivered");
    // Delivering again does not duplicate.
    let delivered: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM reminders WHERE warranty_id = $1 AND status = 'delivered'",
    )
    .bind(due_warranty_id.parse::<Uuid>().unwrap())
    .fetch_one(&t.pool)
    .await
    .unwrap();
    assert_eq!(delivered, 1);

    let b_read = send(
        &t.app,
        Method::POST,
        &format!("/api/v1/reminders/{reminder_id}/read"),
        Opts::new().cookie(&cookie_b),
    )
    .await;
    assert_eq!(b_read.status, StatusCode::NOT_FOUND);
    let b_reminders = send(
        &t.app,
        Method::GET,
        "/api/v1/reminders",
        Opts::new().cookie(&cookie_b),
    )
    .await;
    assert_eq!(b_reminders.body_json()["unread_count"], 0);
    assert_eq!(
        b_reminders.body_json()["items"].as_array().unwrap().len(),
        0
    );
    let a_read = send(
        &t.app,
        Method::POST,
        &format!("/api/v1/reminders/{reminder_id}/read"),
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(a_read.status, StatusCode::NO_CONTENT);
    let a_read_again = send(
        &t.app,
        Method::POST,
        &format!("/api/v1/reminders/{reminder_id}/read"),
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(a_read_again.status, StatusCode::NO_CONTENT);
    let reminders_after = send(
        &t.app,
        Method::GET,
        "/api/v1/reminders?filter=unread",
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(reminders_after.body_json()["unread_count"], 0);
    assert_eq!(
        reminders_after.body_json()["items"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    let reminders_all = send(
        &t.app,
        Method::GET,
        "/api/v1/reminders?filter=all",
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert!(
        reminders_all.body_json()["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["id"] == reminder_id.as_str() && item["status"] == "read")
    );
    let bad_filter = send(
        &t.app,
        Method::GET,
        "/api/v1/reminders?filter=masa_lalu",
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(bad_filter.status, StatusCode::UNPROCESSABLE_ENTITY);

    // Dashboard reflects only A's data.
    let dash_a = send(
        &t.app,
        Method::GET,
        "/api/v1/dashboard",
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(
        dash_a.status,
        StatusCode::OK,
        "dashboard: {:?}",
        dash_a.json
    );
    assert_eq!(dash_a.body_json()["total_items"], 2);
    assert_eq!(dash_a.body_json()["available_documents"], 1);
    assert_eq!(dash_a.body_json()["unread_reminders"], 0);
    assert!(dash_a.body_json()["storage_used_bytes"].as_i64().unwrap() >= pdf.len() as i64);
    let dash_b = send(
        &t.app,
        Method::GET,
        "/api/v1/dashboard",
        Opts::new().cookie(&cookie_b),
    )
    .await;
    assert_eq!(dash_b.body_json()["total_items"], 0);
    assert_eq!(dash_b.body_json()["available_documents"], 0);
    assert_eq!(dash_b.body_json()["upcoming"].as_array().unwrap().len(), 0);

    // --- Export -----------------------------------------------------------
    let bad_reauth = send(
        &t.app,
        Method::POST,
        "/api/v1/privacy/export",
        Opts::new()
            .cookie(&cookie_a)
            .json(&json!({ "password": "salah sekali lagi yang panjang" })),
    )
    .await;
    assert_eq!(bad_reauth.status, StatusCode::UNPROCESSABLE_ENTITY);
    let export_req = send(
        &t.app,
        Method::POST,
        "/api/v1/privacy/export",
        Opts::new()
            .cookie(&cookie_a)
            .json(&json!({ "password": PASSWORD_A })),
    )
    .await;
    assert_eq!(
        export_req.status,
        StatusCode::ACCEPTED,
        "export: {:?}",
        export_req.json
    );
    assert_eq!(export_req.body_json()["status"], "queued");
    let export_id = export_req.body_json()["id"].as_str().unwrap().to_string();
    let export_queued_download = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/privacy/export/{export_id}/download"),
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(export_queued_download.status, StatusCode::CONFLICT);
    assert_eq!(export_queued_download.error_code(), "export_not_ready");

    run_worker_until_quiet(&t, 4).await;
    let export_status = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/privacy/export/{export_id}"),
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(export_status.status, StatusCode::OK);
    assert_eq!(
        export_status.body_json()["status"],
        "ready",
        "export status: {:?}",
        export_status.json
    );
    assert!(export_status.body_json()["download_url"].is_string());
    let export_list = send(
        &t.app,
        Method::GET,
        "/api/v1/privacy/export",
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(
        export_list.body_json()["items"][0]["id"],
        export_id.as_str()
    );
    // IDOR on export.
    let b_export_status = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/privacy/export/{export_id}"),
        Opts::new().cookie(&cookie_b),
    )
    .await;
    assert_eq!(b_export_status.status, StatusCode::NOT_FOUND);
    let b_export_download = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/privacy/export/{export_id}/download"),
        Opts::new().cookie(&cookie_b),
    )
    .await;
    assert_eq!(b_export_download.status, StatusCode::NOT_FOUND);

    let export_download = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/privacy/export/{export_id}/download"),
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(
        export_download.status,
        StatusCode::OK,
        "download export: {:?}",
        export_download.json
    );
    assert_eq!(
        export_download.header("content-type"),
        Some("application/zip")
    );
    assert!(
        export_download
            .header("content-disposition")
            .unwrap()
            .starts_with("attachment;")
    );
    assert_eq!(
        export_download.header("cache-control"),
        Some("private, no-store")
    );
    assert!(export_download.bytes.starts_with(b"PK"));
    let zip_text = String::from_utf8_lossy(&export_download.bytes);
    assert!(zip_text.contains("metadata.json"));
    assert!(zip_text.contains("items.csv"));
    assert!(zip_text.contains("documents.csv"));
    assert!(zip_text.contains("warranties.csv"));
    assert!(zip_text.contains(&format!("files/{doc2_id}-Nota Laptop.pdf")));
    let export_object_key = format!("exports/{export_id}.zip");
    let export_objects = t.services.storage.list("exports/").await.unwrap();
    assert!(
        export_objects
            .iter()
            .any(|object| object.key == export_object_key)
    );

    // --- Session management & password lifecycle --------------------------
    let login_second = login(&t.app, &email_a, PASSWORD_A).await;
    assert_eq!(login_second.status, StatusCode::OK);
    let second_cookie = login_second.set_cookie().unwrap();
    let sessions = send(
        &t.app,
        Method::GET,
        "/api/v1/auth/sessions",
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(sessions.status, StatusCode::OK);
    let session_items = sessions.body_json()["items"].as_array().unwrap();
    assert!(session_items.len() >= 2);
    assert_eq!(
        session_items
            .iter()
            .filter(|s| s["current"] == true)
            .count(),
        1
    );
    let other_session_id = session_items
        .iter()
        .find(|s| s["current"] == false)
        .and_then(|s| s["id"].as_str())
        .expect("other session")
        .to_string();
    // B cannot revoke A's session.
    let b_revoke = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/sessions/revoke",
        Opts::new()
            .cookie(&cookie_b)
            .json(&json!({ "session_id": other_session_id })),
    )
    .await;
    assert_eq!(b_revoke.status, StatusCode::NOT_FOUND);
    let revoke = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/sessions/revoke",
        Opts::new()
            .cookie(&cookie_a)
            .json(&json!({ "session_id": other_session_id })),
    )
    .await;
    assert_eq!(revoke.status, StatusCode::NO_CONTENT);
    // The revoked cookie may or may not be the second session; check both and
    // keep one live session for the rest of the journey.
    let second_me = send(
        &t.app,
        Method::GET,
        "/api/v1/auth/me",
        Opts::new().cookie(&second_cookie),
    )
    .await;
    let first_me = send(
        &t.app,
        Method::GET,
        "/api/v1/auth/me",
        Opts::new().cookie(&cookie_a),
    )
    .await;
    let live_cookie = if first_me.status == StatusCode::OK {
        cookie_a.clone()
    } else {
        second_cookie.clone()
    };
    assert!(second_me.status == StatusCode::UNAUTHORIZED || first_me.status == StatusCode::OK);

    // Logout revokes that specific session.
    let logout = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/logout",
        Opts::new().cookie(&live_cookie),
    )
    .await;
    assert_eq!(logout.status, StatusCode::NO_CONTENT);
    assert!(logout.header("set-cookie").unwrap().contains("Max-Age=0"));
    let after_logout = send(
        &t.app,
        Method::GET,
        "/api/v1/auth/me",
        Opts::new().cookie(&live_cookie),
    )
    .await;
    assert_eq!(after_logout.status, StatusCode::UNAUTHORIZED);

    // Fresh login; logout without a cookie is still 204.
    let login_again = login(&t.app, &email_a, PASSWORD_A).await;
    let cookie_live = login_again.set_cookie().unwrap();
    let anon_logout = send(
        &t.app,
        Method::GET,
        "/api/v1/auth/me",
        Opts::new().cookie(&cookie_live),
    )
    .await;
    assert_eq!(anon_logout.status, StatusCode::OK);
    let logout_anon = send(&t.app, Method::POST, "/api/v1/auth/logout", Opts::new()).await;
    assert_eq!(logout_anon.status, StatusCode::NO_CONTENT);

    // Forgot + reset: unknown email is indistinguishable and sends no mail.
    let before = mail_count(&t.mail_dir);
    let unknown_forgot = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/password/forgot",
        Opts::new().json(&json!({ "email": format!("tidak-ada-{unique}@example.test") })),
    )
    .await;
    assert_eq!(unknown_forgot.status, StatusCode::ACCEPTED);
    assert_eq!(mail_count(&t.mail_dir), before);

    let forgot = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/password/forgot",
        Opts::new().json(&json!({ "email": email_a })),
    )
    .await;
    assert_eq!(forgot.status, StatusCode::ACCEPTED);
    assert_eq!(mail_count(&t.mail_dir), before + 1);
    let (_, reset_token) = latest_mail_token(&t.mail_dir);
    let reset_weak = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/password/reset",
        Opts::new().json(&json!({ "token": reset_token, "new_password": "kecil" })),
    )
    .await;
    assert_eq!(reset_weak.status, StatusCode::UNPROCESSABLE_ENTITY);
    let reset_ok = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/password/reset",
        Opts::new().json(&json!({ "token": reset_token, "new_password": PASSWORD_A2 })),
    )
    .await;
    assert_eq!(
        reset_ok.status,
        StatusCode::NO_CONTENT,
        "reset: {:?}",
        reset_ok.json
    );
    let reset_replay = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/password/reset",
        Opts::new().json(&json!({ "token": reset_token, "new_password": PASSWORD_A })),
    )
    .await;
    assert_eq!(reset_replay.status, StatusCode::BAD_REQUEST);
    // All sessions were revoked by the reset.
    let old_session = send(
        &t.app,
        Method::GET,
        "/api/v1/auth/me",
        Opts::new().cookie(&cookie_live),
    )
    .await;
    assert_eq!(old_session.status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        login(&t.app, &email_a, PASSWORD_A).await.status,
        StatusCode::UNAUTHORIZED
    );
    let login_new = login(&t.app, &email_a, PASSWORD_A2).await;
    assert_eq!(login_new.status, StatusCode::OK);
    let cookie_new = login_new.set_cookie().unwrap();
    let other_login = login(&t.app, &email_a, PASSWORD_A2).await;
    let other_cookie = other_login.set_cookie().unwrap();

    // Change password: wrong current rejected, correct revokes other sessions.
    let change_wrong = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/password/change",
        Opts::new()
            .cookie(&cookie_new)
            .json(&json!({ "current_password": PASSWORD_A, "new_password": PASSWORD_B })),
    )
    .await;
    assert_eq!(change_wrong.status, StatusCode::UNPROCESSABLE_ENTITY);
    let change_same = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/password/change",
        Opts::new()
            .cookie(&cookie_new)
            .json(&json!({ "current_password": PASSWORD_A2, "new_password": PASSWORD_A2 })),
    )
    .await;
    assert_eq!(change_same.status, StatusCode::UNPROCESSABLE_ENTITY);
    let change_ok = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/password/change",
        Opts::new()
            .cookie(&cookie_new)
            .json(&json!({ "current_password": PASSWORD_A2, "new_password": PASSWORD_A })),
    )
    .await;
    assert_eq!(
        change_ok.status,
        StatusCode::NO_CONTENT,
        "change: {:?}",
        change_ok.json
    );
    let current_ok = send(
        &t.app,
        Method::GET,
        "/api/v1/auth/me",
        Opts::new().cookie(&cookie_new),
    )
    .await;
    assert_eq!(current_ok.status, StatusCode::OK);
    let other_revoked = send(
        &t.app,
        Method::GET,
        "/api/v1/auth/me",
        Opts::new().cookie(&other_cookie),
    )
    .await;
    assert_eq!(other_revoked.status, StatusCode::UNAUTHORIZED);

    // --- Item deletion side effects ---------------------------------------
    let detach = send(
        &t.app,
        Method::DELETE,
        &format!("/api/v1/items/{item_a}"),
        Opts::new().cookie(&cookie_new),
    )
    .await;
    assert_eq!(detach.status, StatusCode::NO_CONTENT);
    let warranty_gone = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/warranties/{warranty_id}"),
        Opts::new().cookie(&cookie_new),
    )
    .await;
    assert_eq!(warranty_gone.status, StatusCode::NOT_FOUND);
    let doc_detached = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/documents/{doc2_id}"),
        Opts::new().cookie(&cookie_new),
    )
    .await;
    assert_eq!(
        doc_detached.status,
        StatusCode::OK,
        "document survives item deletion"
    );
    assert!(doc_detached.body_json()["item_id"].is_null());
    let cancelled_reminders: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM reminders WHERE warranty_id = $1 AND status = 'scheduled'",
    )
    .bind(warranty_id.parse::<Uuid>().unwrap())
    .fetch_one(&t.pool)
    .await
    .unwrap();
    assert_eq!(cancelled_reminders, 0);

    // --- Fail-closed worker: missing quarantine object dead-letters scan ---
    let stuck_file_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO file_objects (id, owner_user_id, object_key, quarantine_key, status, content_type_verified, original_filename_sanitized, size_bytes) \
         VALUES ($1, $2, $3, $4, 'scanning', 'application/pdf', 'hilang.pdf', 10)",
    )
    .bind(stuck_file_id)
    .bind(user_b)
    .bind(format!("clean/{stuck_file_id}"))
    .bind(format!("quarantine/{stuck_file_id}"))
    .execute(&t.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO outbox_events (aggregate_type, aggregate_id, event_type, payload, max_attempts) \
         VALUES ('file_object', $1, 'scan.requested', jsonb_build_object('file_id', $1::text, 'owner_user_id', $2::text), 1)",
    )
    .bind(stuck_file_id)
    .bind(user_b)
    .execute(&t.pool)
    .await
    .unwrap();
    run_worker_until_quiet(&t, 6).await;
    let stuck_status: (String, Option<String>) =
        sqlx::query_as("SELECT status, scan_result FROM file_objects WHERE id = $1")
            .bind(stuck_file_id)
            .fetch_one(&t.pool)
            .await
            .unwrap();
    assert_eq!(stuck_status.0, "failed");
    assert_eq!(stuck_status.1.as_deref(), Some("scan_unavailable"));
    let dead_event: (Option<chrono::DateTime<chrono::Utc>>, Option<String>) = sqlx::query_as(
        "SELECT dead_at, last_error FROM outbox_events WHERE aggregate_id = $1 AND event_type = 'scan.requested'",
    )
    .bind(stuck_file_id)
    .fetch_one(&t.pool)
    .await
    .unwrap();
    assert!(dead_event.0.is_some());
    assert_eq!(dead_event.1.as_deref(), Some("quarantine_missing"));

    // --- Account deletion -------------------------------------------------
    // Re-login A after the password change (cookie_new is still valid; ensure).
    let still_a = send(
        &t.app,
        Method::GET,
        "/api/v1/auth/me",
        Opts::new().cookie(&cookie_new),
    )
    .await;
    assert_eq!(still_a.status, StatusCode::OK);
    let wrong_confirmation = send(
        &t.app,
        Method::POST,
        "/api/v1/privacy/delete-account",
        Opts::new().cookie(&cookie_new).json(&json!({ "password": "frasa sandi panjang untuk akun pertama", "confirmation": "hapus akun" })),
    )
    .await;
    assert_eq!(wrong_confirmation.status, StatusCode::UNPROCESSABLE_ENTITY);
    let wrong_password = send(
        &t.app,
        Method::POST,
        "/api/v1/privacy/delete-account",
        Opts::new().cookie(&cookie_new).json(
            &json!({ "password": "bukan kata sandi yang benar", "confirmation": "HAPUS AKUN" }),
        ),
    )
    .await;
    assert_eq!(wrong_password.status, StatusCode::UNPROCESSABLE_ENTITY);

    let delete_account = send(
        &t.app,
        Method::POST,
        "/api/v1/privacy/delete-account",
        Opts::new()
            .cookie(&cookie_new)
            .json(&json!({ "password": PASSWORD_A, "confirmation": "HAPUS AKUN" })),
    )
    .await;
    assert_eq!(
        delete_account.status,
        StatusCode::ACCEPTED,
        "delete account: {:?}",
        delete_account.json
    );
    assert_eq!(delete_account.body_json()["status"], "queued");
    assert!(
        delete_account
            .header("set-cookie")
            .unwrap()
            .contains("Max-Age=0")
    );
    let deletion_request_id = delete_account.body_json()["request_id"]
        .as_str()
        .unwrap()
        .to_string();

    // Access is denied immediately, even before the worker runs.
    let after_delete_me = send(
        &t.app,
        Method::GET,
        "/api/v1/auth/me",
        Opts::new().cookie(&cookie_new),
    )
    .await;
    assert_eq!(after_delete_me.status, StatusCode::UNAUTHORIZED);
    let after_delete_doc = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/documents/{doc2_id}/content"),
        Opts::new().cookie(&cookie_new),
    )
    .await;
    assert_eq!(after_delete_doc.status, StatusCode::UNAUTHORIZED);
    // Login with the old credentials fails (anonymized email, disabled hash).
    let deleted_login = login(&t.app, &email_a, PASSWORD_A).await;
    assert_eq!(deleted_login.status, StatusCode::UNAUTHORIZED);
    assert_eq!(deleted_login.error_code(), "invalid_credentials");
    // B's data is untouched.
    let b_still = send(
        &t.app,
        Method::GET,
        "/api/v1/auth/me",
        Opts::new().cookie(&cookie_b),
    )
    .await;
    assert_eq!(b_still.status, StatusCode::OK);

    // Worker purges files and export, then completes the request.
    run_worker_until_quiet(&t, 8).await;
    let (deletion_status, completed_at): (String, Option<chrono::DateTime<chrono::Utc>>) =
        sqlx::query_as("SELECT status, completed_at FROM deletion_requests WHERE id = $1")
            .bind(deletion_request_id.parse::<Uuid>().unwrap())
            .fetch_one(&t.pool)
            .await
            .unwrap();
    assert_eq!(
        deletion_status, "completed",
        "deletion request should complete"
    );
    assert!(completed_at.is_some());

    let file_statuses: Vec<(Uuid, String)> =
        sqlx::query_as("SELECT id, status FROM file_objects WHERE owner_user_id = $1")
            .bind(user_a)
            .fetch_all(&t.pool)
            .await
            .unwrap();
    assert!(!file_statuses.is_empty());
    assert!(
        file_statuses.iter().all(|(_, status)| status == "deleted"),
        "statuses: {file_statuses:?}"
    );
    // Physical objects for A's files and export are gone.
    let clean_objects = t.services.storage.list("clean/").await.unwrap();
    assert!(
        !clean_objects
            .iter()
            .any(|object| object.key == format!("clean/{doc2_file_id}"))
    );
    let export_objects = t.services.storage.list("exports/").await.unwrap();
    assert!(
        !export_objects
            .iter()
            .any(|object| object.key == export_object_key)
    );
    let anon_email: (String, bool) =
        sqlx::query_as("SELECT email, deleted_at IS NOT NULL FROM users WHERE id = $1")
            .bind(user_a)
            .fetch_one(&t.pool)
            .await
            .unwrap();
    assert!(anon_email.0.starts_with("deleted+") && anon_email.0.ends_with("@deleted.invalid"));
    assert!(anon_email.1);

    // Audit log contains event types but no raw email addresses or tokens.
    let audit_rows: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT event_type, resource_type FROM audit_events WHERE actor_user_id = $1 ORDER BY occurred_at",
    )
    .bind(user_b)
    .fetch_all(&t.pool)
    .await
    .unwrap();
    assert!(audit_rows.iter().any(|(event, _)| event == "auth.login"));
    let audit_text: Vec<(Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT event_type::text, resource_type, request_id FROM audit_events LIMIT 200",
    )
    .fetch_all(&t.pool)
    .await
    .unwrap();
    let all_audit = format!("{audit_text:?}");
    assert!(!all_audit.contains(&email_a));
    assert!(!all_audit.contains(PASSWORD_A));

    let _ = &t.base_dir;
}

// ---------------------------------------------------------------------------
// Rate limiting
// ---------------------------------------------------------------------------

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

// ---------------------------------------------------------------------------
// Failure modes that need no pre-populated data
// ---------------------------------------------------------------------------

#[tokio::test]
async fn scanner_outage_fails_closed_and_never_serves_the_file() {
    let Some(_) = database_url() else {
        eprintln!(
            "SKIP scanner_outage_fails_closed_and_never_serves_the_file: TEST_DATABASE_URL is not set"
        );
        return;
    };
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

// ---------------------------------------------------------------------------
// Retention cleanup job
// ---------------------------------------------------------------------------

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

#[tokio::test]
async fn upgrade_from_first_schema_keeps_existing_data_usable() {
    let Some(url) = database_url() else {
        eprintln!(
            "SKIP upgrade_from_first_schema_keeps_existing_data_usable: TEST_DATABASE_URL is not set"
        );
        return;
    };
    let admin = db::connect(&url, 1).await.expect("connect admin");
    let name = format!("keepsafe_upgrade_{}", Uuid::new_v4().simple());
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("CREATE DATABASE {name}")))
        .execute(&admin)
        .await
        .expect("create scratch database");
    let (server, _) = url.rsplit_once('/').expect("database url has a path");
    let old_url = format!("{server}/{name}");
    let pool = db::connect(&old_url, 5).await.expect("connect scratch");

    // Apply only the first released migration, exactly as an old install has it.
    let base_dir = std::env::temp_dir().join(format!("keepsafe-upgrade-{}", Uuid::new_v4()));
    let old_migrations = base_dir.join("migrations");
    std::fs::create_dir_all(&old_migrations).expect("temp dir");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../migrations/0001_init.sql");
    std::fs::copy(source, old_migrations.join("0001_init.sql")).expect("copy migration");
    sqlx::migrate::Migrator::new(old_migrations)
        .await
        .expect("load old schema")
        .run(&pool)
        .await
        .expect("apply old schema");

    let mut settings = Settings::for_tests(old_url, &base_dir);
    settings.rate_limit_driver = RateLimitDriver::Postgres;
    let services = settings
        .build_services(pool.clone())
        .await
        .expect("services");
    let hash = services
        .hasher
        .hash(PASSWORD_A.to_string())
        .await
        .expect("hash");
    let email = "pengguna-lama@example.test";
    let user_id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (email, password_hash, email_verified_at) VALUES ($1, $2, now()) RETURNING id",
    )
    .bind(email)
    .bind(&hash)
    .fetch_one(&pool)
    .await
    .expect("old user");
    sqlx::query(
        "WITH item AS (INSERT INTO items (owner_user_id, name, price, purchased_on) \
             VALUES ($1, 'Kulkas lama', 4500000.50, '2025-01-31') RETURNING id), \
         file AS (INSERT INTO file_objects (owner_user_id, object_key, quarantine_key, status) \
             VALUES ($1, 'clean/lama', 'quarantine/lama', 'available') RETURNING id), \
         doc AS (INSERT INTO documents (owner_user_id, title, category, item_id, file_id) \
             SELECT $1, 'Nota lama', 'receipt', item.id, file.id FROM item, file RETURNING id), \
         warranty AS (INSERT INTO warranties (owner_user_id, item_id, end_date) \
             SELECT $1, item.id, '2027-01-31' FROM item RETURNING id), \
         link AS (INSERT INTO warranty_documents (warranty_id, document_id, owner_user_id) \
             SELECT warranty.id, doc.id, $1 FROM warranty, doc) \
         INSERT INTO reminders (owner_user_id, warranty_id, offset_days, scheduled_for) \
             SELECT $1, warranty.id, 30, '2027-01-01' FROM warranty",
    )
    .bind(user_id)
    .execute(&pool)
    .await
    .expect("old data");

    // Upgrade, then run it again: re-applying must be a no-op.
    db::migrate(&pool).await.expect("upgrade");
    db::migrate(&pool).await.expect("re-run is idempotent");

    // The current code serves the old data (login also uses the new
    // `rate_limit_buckets` table).
    let app = router(AppState::from_settings(&settings, services));
    let response = login(&app, email, PASSWORD_A).await;
    assert_eq!(response.status, StatusCode::OK, "{:?}", response.json);
    let cookie = response.set_cookie().expect("cookie");
    let items = send(
        &app,
        Method::GET,
        "/api/v1/items",
        Opts::new().cookie(&cookie),
    )
    .await;
    assert_eq!(items.body_json()["items"][0]["name"], "Kulkas lama");
    assert_eq!(items.body_json()["items"][0]["price"], "4500000.50");
    assert_eq!(items.body_json()["items"][0]["purchased_on"], "2025-01-31");
    for table in [
        "documents",
        "warranties",
        "warranty_documents",
        "reminders",
        "file_objects",
    ] {
        let count: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM {table} WHERE owner_user_id = $1"
        )))
        .bind(user_id)
        .fetch_one(&pool)
        .await
        .expect("count");
        assert_eq!(count, 1, "{table}");
    }

    pool.close().await;
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "DROP DATABASE {name} WITH (FORCE)"
    )))
    .execute(&admin)
    .await
    .expect("drop scratch database");
    let _ = std::fs::remove_dir_all(&base_dir);
}
