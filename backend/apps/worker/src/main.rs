//! KeepSafe background worker.
//!
//! Polls the transactional outbox (scan, purge, export, account deletion),
//! delivers due reminders, periodically reconciles storage and logical state,
//! and applies the retention cleanup schedule (at startup and every six hours).
//! Concurrency-safe: all claims use `FOR UPDATE SKIP LOCKED` and every handler
//! is idempotent.

use std::process::ExitCode;
use std::time::{Duration, Instant};

use keepsafe_application::worker;
use keepsafe_infra::settings::Settings;

/// How often the worker applies the retention cleanup schedule.
const RETENTION_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

/// Container runtimes stop a process with SIGTERM; as PID 1 the worker would
/// otherwise ignore it and be killed mid-job.
async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut signal) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            signal.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}

async fn run() -> Result<(), String> {
    let _ = dotenvy::dotenv();
    let settings = Settings::from_env()?;
    keepsafe_infra::observability::init_tracing("keepsafe-worker", &settings.app_env);

    if settings.run_migrations {
        let pool = keepsafe_infra::db::connect(&settings.database_url, 2)
            .await
            .map_err(|_| "gagal terhubung ke basis data untuk migrasi".to_string())?;
        keepsafe_infra::db::migrate(&pool).await?;
        pool.close().await;
    }

    let pool = keepsafe_infra::db::connect(&settings.database_url, 5)
        .await
        .map_err(|_| "gagal terhubung ke basis data".to_string())?;
    let services = settings.build_services(pool).await?;
    let poll = settings.worker_poll_interval;
    let reconcile_every = settings.worker_reconcile_every;
    let mut tick: u64 = 0;
    let mut last_retention: Option<Instant> = None;

    tracing::info!(
        poll_seconds = poll.as_secs_f32(),
        reconcile_every,
        "keepsafe-worker started"
    );

    // One future for the whole loop, so a signal that arrives while a job runs is
    // seen at the next iteration instead of being lost.
    let mut shutdown = std::pin::pin!(shutdown_signal());
    loop {
        tokio::select! {
            _ = &mut shutdown => {
                tracing::info!("shutdown signal received");
                break;
            }
            _ = tokio::time::sleep(poll) => {}
        }

        if last_retention.is_none_or(|at| at.elapsed() >= RETENTION_INTERVAL) {
            last_retention = Some(Instant::now());
            match worker::run_retention(&services).await {
                Ok(report) => {
                    if report != worker::RetentionReport::default() {
                        tracing::info!(
                            sessions_deleted = report.sessions_deleted,
                            auth_tokens_deleted = report.auth_tokens_deleted,
                            idempotency_keys_deleted = report.idempotency_keys_deleted,
                            outbox_events_deleted = report.outbox_events_deleted,
                            audit_events_deleted = report.audit_events_deleted,
                            export_requests_deleted = report.export_requests_deleted,
                            deletion_requests_deleted = report.deletion_requests_deleted,
                            rate_limit_buckets_deleted = report.rate_limit_buckets_deleted,
                            "retention"
                        );
                    }
                }
                Err(error) => {
                    tracing::error!(code = %error.code, "retention failed");
                }
            }
        }

        match worker::run_once(&services).await {
            Ok(report) if report != worker::TickReport::default() => {
                tracing::info!(
                    completed = report.completed,
                    retried = report.retried,
                    dead = report.dead,
                    reminders_delivered = report.reminders_delivered,
                    "worker tick"
                );
            }
            Ok(_) => {}
            Err(error) => {
                tracing::error!(code = %error.code, "worker tick failed");
            }
        }

        tick = tick.wrapping_add(1);
        if tick.is_multiple_of(reconcile_every) {
            match worker::run_reconcile(&services).await {
                Ok(report) => {
                    if report != worker::ReconcileReport::default() {
                        tracing::info!(
                            exports_expired = report.exports_expired,
                            accounts_completed = report.accounts_completed,
                            files_marked_missing = report.files_marked_missing,
                            scans_marked_failed = report.scans_marked_failed,
                            deletions_requeued = report.deletions_requeued,
                            files_recovered = report.files_recovered,
                            unknown_files = report.unknown_files,
                            orphans_deleted = report.orphans_deleted,
                            "reconcile"
                        );
                    }
                }
                Err(error) => {
                    tracing::error!(code = %error.code, "reconcile failed");
                }
            }
            match worker::raise_alert(&services).await {
                Ok(true) => tracing::warn!("alert mail queued"),
                Ok(false) => {}
                Err(error) => tracing::error!(code = %error.code, "alert check failed"),
            }
        }
    }

    // Give in-flight work a moment to settle before exiting.
    tokio::time::sleep(Duration::from_millis(100)).await;
    tracing::info!("keepsafe-worker stopped");
    Ok(())
}

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("keepsafe-worker gagal dimulai: {message}");
            ExitCode::FAILURE
        }
    }
}
