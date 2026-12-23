use std::path::Path;

use axum::http::{Method, StatusCode};
use keepsafe_api::{AppState, router};
use keepsafe_infra::db;
use keepsafe_infra::settings::{RateLimitDriver, Settings};
use uuid::Uuid;

use crate::common::{Opts, PASSWORD_A, database_url, login, send};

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
