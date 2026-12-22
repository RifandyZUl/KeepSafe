//! PostgreSQL pool construction and migration runner.

use std::path::{Path, PathBuf};
use std::time::Duration;

use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;

pub async fn connect(database_url: &str, max_connections: u32) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(max_connections.max(1))
        .min_connections(1)
        .acquire_timeout(Duration::from_secs(5))
        .idle_timeout(Duration::from_secs(300))
        .connect(database_url)
        .await
}

/// Apply forward-only migrations from the repository-level `migrations/` folder.
///
/// Lookup order: `MIGRATIONS_DIR` (set this in container images), then
/// `./migrations` relative to the working directory, then the source tree
/// location compiled into the binary. The first existing directory wins.
pub async fn migrate(pool: &PgPool) -> Result<(), String> {
    let explicit = std::env::var("MIGRATIONS_DIR")
        .ok()
        .filter(|value| !value.trim().is_empty());
    let candidates: Vec<PathBuf> = [
        explicit.map(PathBuf::from),
        Some(PathBuf::from("migrations")),
        Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../migrations")),
    ]
    .into_iter()
    .flatten()
    .collect();
    let path = candidates
        .into_iter()
        .find(|candidate| candidate.is_dir())
        .ok_or_else(|| "folder migrasi tidak ditemukan; setel MIGRATIONS_DIR".to_string())?;
    let migrator = sqlx::migrate::Migrator::new(path)
        .await
        .map_err(|error| format!("gagal memuat migrasi: {error}"))?;
    migrator
        .run(pool)
        .await
        .map_err(|error| format!("gagal menjalankan migrasi: {error}"))?;
    Ok(())
}

pub async fn ready(pool: &PgPool) -> bool {
    sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(pool)
        .await
        .map(|value| value == 1)
        .unwrap_or(false)
}
