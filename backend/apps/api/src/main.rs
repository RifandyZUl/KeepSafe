//! KeepSafe API process entry point.

use std::net::SocketAddr;
use std::process::ExitCode;
use std::time::Duration;

use keepsafe_api::{AppState, router};
use keepsafe_application::{Services, auth, two_factor};
use keepsafe_infra::settings::Settings;
use tokio::net::TcpListener;

/// Commands for the person who runs the server, instead of starting the API.
async fn operator_command(services: &Services, args: &[String]) -> Result<(), String> {
    match args {
        [command, email] if command == "invite" => {
            let link = auth::invite(services, email).await.map_err(|error| {
                match error.fields.first() {
                    Some(issue) => issue.message.clone(),
                    None => error.message,
                }
            })?;
            println!(
                "Kirim tautan ini langsung ke pemilik {email} (berlaku 3 hari, sekali pakai):\n{link}"
            );
            Ok(())
        }
        [command, email] if command == "reset-2fa" => {
            if !two_factor::reset_by_operator(services, email)
                .await
                .map_err(|error| error.message)?
            {
                return Err(format!("tidak ada akun {email}"));
            }
            println!("Verifikasi dua langkah untuk {email} sudah dimatikan.");
            Ok(())
        }
        _ => Err("perintah: keepsafe-api [invite <email> | reset-2fa <email>]".to_string()),
    }
}

async fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let _ = dotenvy::dotenv();
    let settings = Settings::from_env()?;
    keepsafe_infra::observability::init_tracing("keepsafe-api", &settings.app_env);

    if settings.run_migrations && args.is_empty() {
        let migration_pool = keepsafe_infra::db::connect(&settings.database_url, 2)
            .await
            .map_err(|_| "gagal terhubung ke basis data untuk migrasi".to_string())?;
        keepsafe_infra::db::migrate(&migration_pool).await?;
        migration_pool.close().await;
        tracing::info!("database migrations applied");
    }

    let pool = keepsafe_infra::db::connect(&settings.database_url, settings.db_max_connections)
        .await
        .map_err(|_| "gagal terhubung ke basis data".to_string())?;
    let services = settings.build_services(pool).await?;
    if !args.is_empty() {
        return operator_command(&services, &args).await;
    }
    let bind_addr = settings.bind_addr;
    let background = services.background.clone();
    let state = AppState::from_settings(&settings, services);
    let app = router(state);

    let listener = TcpListener::bind(bind_addr)
        .await
        .map_err(|error| format!("gagal mengikat alamat {bind_addr}: {error}"))?;
    tracing::info!(%bind_addr, env = %settings.app_env, "keepsafe-api listening");

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await
    .map_err(|error| format!("server berhenti karena kesalahan: {error}"))?;
    // Verification and reset mails may still be on their way.
    background.close();
    let _ = tokio::time::timeout(Duration::from_secs(10), background.wait()).await;
    tracing::info!("keepsafe-api stopped");
    Ok(())
}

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
    tracing::info!("shutdown signal received");
}

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            // Configuration errors are written to stderr before tracing exists.
            eprintln!("keepsafe-api gagal dimulai: {message}");
            ExitCode::FAILURE
        }
    }
}
