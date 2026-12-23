//! Test application, HTTP helpers, and shared fixtures.

use std::path::PathBuf;

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use http_body_util::BodyExt;
use keepsafe_api::{AppState, router};
use keepsafe_application::Services;
use keepsafe_infra::db;
use keepsafe_infra::settings::Settings;
use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::sync::{Mutex, OnceCell};
use tower::ServiceExt;
use uuid::Uuid;

pub const ORIGIN: &str = "http://localhost:5173";
pub const PASSWORD_A: &str = "frasa sandi panjang untuk akun pertama";
pub const PASSWORD_A2: &str = "frasa sandi panjang pengganti kedua";
pub const PASSWORD_B: &str = "frasa sandi panjang untuk akun kedua";

/// All tests share one outbox table, and a worker claims any due event. Tests
/// that run the worker hold this lock so they never process each other's jobs.
pub static WORKER_LOCK: Mutex<()> = Mutex::const_new(());

pub static MIGRATED: OnceCell<()> = OnceCell::const_new();

pub fn database_url() -> Option<String> {
    std::env::var("TEST_DATABASE_URL")
        .ok()
        .filter(|value| !value.is_empty())
}

pub struct TestApp {
    pub app: Router,
    pub services: Services,
    pub pool: PgPool,
    pub base_dir: PathBuf,
    pub mail_dir: PathBuf,
    pub upload_max: usize,
}

impl Drop for TestApp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base_dir);
    }
}

pub async fn build_test_app(
    upload_max_bytes: u64,
    configure: impl FnOnce(&mut Settings),
) -> TestApp {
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

pub struct Opts<'a> {
    pub cookie: Option<&'a str>,
    pub origin: Option<&'a str>,
    pub body: Option<Vec<u8>>,
    pub content_type: Option<&'a str>,
    pub headers: Vec<(&'a str, &'a str)>,
}

impl<'a> Opts<'a> {
    pub fn new() -> Self {
        Self {
            cookie: None,
            origin: Some(ORIGIN),
            body: None,
            content_type: None,
            headers: Vec::new(),
        }
    }

    pub fn cookie(mut self, cookie: &'a str) -> Self {
        self.cookie = Some(cookie);
        self
    }

    pub fn no_origin(mut self) -> Self {
        self.origin = None;
        self
    }

    pub fn origin(mut self, origin: &'a str) -> Self {
        self.origin = Some(origin);
        self
    }

    pub fn json(mut self, value: &Value) -> Self {
        self.body = Some(serde_json::to_vec(value).expect("json"));
        self.content_type = Some("application/json");
        self
    }

    pub fn raw(mut self, bytes: Vec<u8>, content_type: &'a str) -> Self {
        self.body = Some(bytes);
        self.content_type = Some(content_type);
        self
    }

    pub fn header(mut self, name: &'a str, value: &'a str) -> Self {
        self.headers.push((name, value));
        self
    }
}

pub struct Resp {
    pub status: StatusCode,
    pub headers: axum::http::HeaderMap,
    pub bytes: Vec<u8>,
    pub json: Option<Value>,
}

impl Resp {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|value| value.to_str().ok())
    }

    pub fn body_json(&self) -> &Value {
        self.json.as_ref().expect("response has a JSON body")
    }

    pub fn error_code(&self) -> &str {
        self.body_json()["error"]["code"].as_str().unwrap_or("")
    }

    pub fn set_cookie(&self) -> Option<String> {
        self.header("set-cookie")
            .map(|value| value.split(';').next().unwrap_or(value).to_string())
    }
}

pub async fn send(app: &Router, method: Method, path: &str, opts: Opts<'_>) -> Resp {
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

pub fn hex_token_in(text: &str) -> Option<String> {
    let (_, rest) = text.split_once("token=")?;
    let token: String = rest.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
    (token.len() >= 32).then_some(token)
}

/// Mail is sent after the response; wait until that work is done.
async fn settle(t: &TestApp) {
    t.services.background.close();
    t.services.background.wait().await;
    t.services.background.reopen();
}

pub async fn latest_mail_token(t: &TestApp) -> (PathBuf, String) {
    settle(t).await;
    let mut entries: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(&t.mail_dir)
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

pub async fn mail_count(t: &TestApp) -> usize {
    settle(t).await;
    std::fs::read_dir(&t.mail_dir)
        .map(|entries| entries.count())
        .unwrap_or(0)
}

pub async fn register(app: &Router, email: &str, password: &str) -> Resp {
    send(
        app,
        Method::POST,
        "/api/v1/auth/register",
        Opts::new().json(&json!({ "email": email, "password": password })),
    )
    .await
}

pub async fn verify(app: &Router, token: &str, password: &str) -> Resp {
    send(
        app,
        Method::POST,
        "/api/v1/auth/verify-email",
        Opts::new().json(&json!({ "token": token, "password": password })),
    )
    .await
}

pub async fn verify_latest(t: &TestApp, password: &str) -> String {
    let (_, token) = latest_mail_token(t).await;
    let response = verify(&t.app, &token, password).await;
    assert_eq!(
        response.status,
        StatusCode::NO_CONTENT,
        "verify: {:?}",
        response.json
    );
    token
}

pub async fn login(app: &Router, email: &str, password: &str) -> Resp {
    send(
        app,
        Method::POST,
        "/api/v1/auth/login",
        Opts::new().json(&json!({ "email": email, "password": password })),
    )
    .await
}

/// Register, verify, and log in a fresh user. Returns (user_id, cookie).
pub async fn create_user(t: &TestApp, email: &str, password: &str) -> (Uuid, String) {
    let response = register(&t.app, email, password).await;
    assert_eq!(response.status, StatusCode::ACCEPTED);
    verify_latest(t, password).await;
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

pub fn minimal_pdf() -> Vec<u8> {
    let mut pdf =
        b"%PDF-1.7\n1 0 obj\n<< /Type /Catalog >>\nendobj\ntrailer\n<< /Root 1 0 R >>\n".to_vec();
    pdf.extend_from_slice(&[b' '; 64]);
    pdf.extend_from_slice(b"%%EOF\n");
    pdf
}

pub async fn create_item(app: &Router, cookie: &str, name: &str) -> Uuid {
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

pub async fn reserve_document(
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

pub async fn upload_pdf(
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

pub fn percent_encode_filename(name: &str) -> String {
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

pub async fn run_worker_until_quiet(t: &TestApp, max_ticks: usize) {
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
