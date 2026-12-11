use jt_telemetry::LiveTripSnapshot;
use redis::aio::ConnectionManager;
use sqlx::PgPool;
use tokio::sync::broadcast;

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub redis: ConnectionManager,
    pub http: reqwest::Client,
    pub live_tx: broadcast::Sender<LiveTripSnapshot>,
    pub jwt_secret: String,
    pub jwt_issuer: String,
    pub google_routes_api_key: String,
}
