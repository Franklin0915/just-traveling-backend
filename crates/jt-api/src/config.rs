use std::env;

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub host: String,
    pub port: u16,
    pub database_url: String,
    pub database_migrate_url: Option<String>,
    pub redis_url: String,
    pub jwt_secret: String,
    pub jwt_issuer: String,
    pub google_routes_api_key: String,
}

impl AppConfig {
    pub fn from_env() -> Self {
        Self {
            host: env::var("APP_HOST").unwrap_or_else(|_| "0.0.0.0".to_string()),
            port: env::var("APP_PORT")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(8080),
            database_url: env::var("DATABASE_URL").unwrap_or_else(|_| {
                "postgres://app_runtime:app_runtime_dev_pw@localhost:5432/just_traveling"
                    .to_string()
            }),
            database_migrate_url: env::var("DATABASE_MIGRATE_URL").ok().filter(|s| !s.trim().is_empty()),
            redis_url: env::var("REDIS_URL")
                .unwrap_or_else(|_| "redis://localhost:6379".to_string()),
            jwt_secret: env::var("JWT_SECRET")
                .unwrap_or_else(|_| "dev-change-me-in-production-at-least-32-chars".to_string()),
            jwt_issuer: env::var("JWT_ISSUER").unwrap_or_else(|_| "just-traveling".to_string()),
            google_routes_api_key: env::var("GOOGLE_ROUTES_API_KEY").unwrap_or_default(),
        }
    }
}
