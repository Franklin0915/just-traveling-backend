use std::env;

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub host: String,
    pub port: u16,
    pub app_env: String,
    pub database_url: String,
    pub database_migrate_url: Option<String>,
    pub redis_url: String,
    pub jwt_secret: String,
    pub jwt_issuer: String,
    pub jwt_ttl_hours: i64,
    pub refresh_token_ttl_days: i64,
    pub expose_debug_verification_codes: bool,
    pub super_admin_email: Option<String>,
    pub super_admin_password: Option<String>,
    pub super_admin_name: String,
    pub google_routes_api_key: String,
}

impl AppConfig {
    pub fn from_env() -> Self {
        let app_env = env::var("APP_ENV").unwrap_or_else(|_| "development".to_string());
        let is_prod = app_env.eq_ignore_ascii_case("production")
            || app_env.eq_ignore_ascii_case("prod");
        let expose_debug_verification_codes = env::var("AUTH_EXPOSE_DEBUG_CODES")
            .ok()
            .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
            .unwrap_or(!is_prod);

        Self {
            host: env::var("APP_HOST").unwrap_or_else(|_| "0.0.0.0".to_string()),
            port: env::var("APP_PORT")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(8080),
            app_env,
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
            jwt_ttl_hours: env::var("JWT_TTL_HOURS")
                .ok()
                .and_then(|v| v.parse().ok())
                .filter(|v| *v > 0)
                .unwrap_or(24),
            refresh_token_ttl_days: env::var("REFRESH_TOKEN_TTL_DAYS")
                .ok()
                .and_then(|v| v.parse().ok())
                .filter(|v| *v > 0)
                .unwrap_or(30),
            expose_debug_verification_codes,
            super_admin_email: env::var("SUPER_ADMIN_EMAIL")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            super_admin_password: env::var("SUPER_ADMIN_PASSWORD")
                .ok()
                .filter(|s| !s.is_empty()),
            super_admin_name: env::var("SUPER_ADMIN_NAME")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Platform Super Admin".to_string()),
            google_routes_api_key: env::var("GOOGLE_ROUTES_API_KEY").unwrap_or_default(),
        }
    }
}
