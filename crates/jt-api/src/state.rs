use jt_crew::TripIncidentDto;
use jt_ops::AuthRuntimeConfig;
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
    pub incident_tx: broadcast::Sender<TripIncidentDto>,
    pub jwt_secret: String,
    pub jwt_issuer: String,
    pub jwt_ttl_hours: i64,
    pub refresh_token_ttl_days: i64,
    pub expose_debug_verification_codes: bool,
    pub google_routes_api_key: String,
}

impl AppState {
    pub fn auth_config(&self) -> AuthRuntimeConfig {
        AuthRuntimeConfig {
            jwt_secret: self.jwt_secret.clone(),
            jwt_issuer: self.jwt_issuer.clone(),
            jwt_ttl_hours: self.jwt_ttl_hours,
            refresh_token_ttl_days: self.refresh_token_ttl_days,
            expose_debug_codes: self.expose_debug_verification_codes,
        }
    }
}
