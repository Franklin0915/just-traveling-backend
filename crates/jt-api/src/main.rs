mod auth_extractor;
mod config;
mod routes;
mod state;

use std::net::SocketAddr;
use std::time::Duration;

use jt_booking::release_expired_locks;
use jt_db::{connect_postgres, connect_redis, run_migrations};
use tokio::sync::broadcast;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use crate::{config::AppConfig, routes::build_router, state::AppState};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();

    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,jt_api=debug,tower_http=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let cfg = AppConfig::from_env();
    if let Some(migrate_url) = &cfg.database_migrate_url {
        tracing::info!("Running SQLx migrations...");
        run_migrations(migrate_url).await?;
    }
    tracing::info!("Connecting to PostgreSQL and Redis...");

    let db = connect_postgres(&cfg.database_url, 20).await?;
    let redis = connect_redis(&cfg.redis_url).await?;
    let (live_tx, _) = broadcast::channel(512);

    let state = AppState {
        db: db.clone(),
        redis,
        http: reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()?,
        live_tx,
        jwt_secret: cfg.jwt_secret.clone(),
        jwt_issuer: cfg.jwt_issuer.clone(),
        google_routes_api_key: cfg.google_routes_api_key.clone(),
    };

    // Background worker: release expired seat holds every 15 seconds
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(15));
        loop {
            interval.tick().await;
            match release_expired_locks(&db).await {
                Ok(released) if released > 0 => {
                    tracing::info!(released, "Released expired seat holds");
                }
                Err(err) => {
                    tracing::warn!(error = %err, "Failed to release expired seat holds");
                }
                _ => {}
            }
        }
    });

    let app = build_router(state)
        .layer(TraceLayer::new_for_http())
        .layer(CorsLayer::permissive());

    let addr: SocketAddr = format!("{}:{}", cfg.host, cfg.port).parse()?;
    tracing::info!(%addr, "Just Traveling API listening (docs at /docs)");

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}
