mod agents;
mod api;
mod db;
mod llm;
mod models;
mod prompts;
mod scheduler;
mod state;

use std::net::SocketAddr;
use std::path::PathBuf;

use anyhow::Result;
use axum::http::Method;
use bellwether_data::DataClient;
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::{DefaultMakeSpan, DefaultOnFailure, DefaultOnRequest, DefaultOnResponse, TraceLayer};
use tracing::{info, Level};
use tracing_subscriber::EnvFilter;

use crate::db::{Database, EnvDefaults};
use crate::llm::LlmClient;
use crate::state::AppState;

#[tokio::main]
async fn main() -> Result<()> {
    let _ = dotenvy::dotenv();

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,bellwether_server=info,bellwether_data=info")),
        )
        .init();

    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(8080);
    let database_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "sqlite://data/bellwether.db?mode=rwc".to_string());
    let static_dir = std::env::var("STATIC_DIR").ok().filter(|s| !s.trim().is_empty());

    let env_defaults = EnvDefaults::from_env();
    let db = Database::connect(&database_url, &env_defaults).await?;
    let settings = db.get_settings().await?;

    let data_client = DataClient::new(Some(settings.sec_user_agent.clone()))?;
    let llm_client = LlmClient::new();
    let app_state = AppState::new(db, llm_client, data_client);

    scheduler::spawn_daily_news_scheduler(app_state.clone());

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers(Any);

    let trace_layer = TraceLayer::new_for_http()
        .make_span_with(DefaultMakeSpan::new().level(Level::INFO))
        .on_request(DefaultOnRequest::new().level(Level::INFO))
        .on_response(DefaultOnResponse::new().level(Level::INFO))
        .on_failure(DefaultOnFailure::new().level(Level::ERROR));

    let mut app = api::router(app_state).layer(cors).layer(trace_layer);

    if let Some(dir) = static_dir {
        let dir_path = PathBuf::from(&dir);
        if dir_path.exists() {
            let index_path = dir_path.join("index.html");
            info!(static_dir = %dir_path.display(), "Serving static frontend assets with SPA fallback");
            let serve_dir = ServeDir::new(&dir_path).fallback(ServeFile::new(index_path));
            app = app.fallback_service(serve_dir);
        } else {
            info!(
                static_dir = %dir_path.display(),
                "STATIC_DIR does not exist; running in API-only mode"
            );
        }
    }

    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    info!("Bellwether server listening on http://{}", addr);

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    info!("Shutdown signal received, stopping Bellwether server");
}
