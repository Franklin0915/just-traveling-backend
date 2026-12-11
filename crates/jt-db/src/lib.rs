use jt_core::{AppError, AppResult};
use redis::aio::ConnectionManager;
use sqlx::{postgres::PgPoolOptions, PgPool, Postgres, Transaction};
use std::time::Duration;
use uuid::Uuid;

pub async fn connect_postgres(database_url: &str, max_connections: u32) -> AppResult<PgPool> {
    PgPoolOptions::new()
        .max_connections(max_connections)
        .acquire_timeout(Duration::from_secs(5))
        .connect(database_url)
        .await
        .map_err(AppError::Database)
}

pub async fn connect_redis(redis_url: &str) -> AppResult<ConnectionManager> {
    let client = redis::Client::open(redis_url)
        .map_err(|e| AppError::Internal(format!("Invalid Redis URL: {e}")))?;
    ConnectionManager::new(client)
        .await
        .map_err(|e| AppError::Internal(format!("Redis connection failed: {e}")))
}

async fn begin_rls_tx(
    pool: &PgPool,
    setting: &str,
    value: Uuid,
) -> AppResult<Transaction<'static, Postgres>> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT set_config($1, $2, true)")
        .bind(setting)
        .bind(value.to_string())
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

/// Begins a transaction and sets PostgreSQL's transaction-local `app.current_tenant`
/// so Row-Level Security (RLS) policies isolate all queries to `tenant_id` without
/// leaking session state across pooled connections.
pub async fn begin_tenant_tx(
    pool: &PgPool,
    tenant_id: Uuid,
) -> AppResult<Transaction<'static, Postgres>> {
    begin_rls_tx(pool, "app.current_tenant", tenant_id).await
}

/// Begins a transaction and sets PostgreSQL's transaction-local `app.current_user`
/// so user-scoped RLS policies (such as inspecting or cleaning up one's own
/// `tenant_memberships`) work safely without leaking state across pooled connections.
pub async fn begin_user_tx(
    pool: &PgPool,
    user_id: Uuid,
) -> AppResult<Transaction<'static, Postgres>> {
    begin_rls_tx(pool, "app.current_user", user_id).await
}

/// Runs embedded SQL migrations from `migrations/` using a migration-privileged pool.
pub async fn run_migrations(migrate_database_url: &str) -> AppResult<()> {
    let pool = connect_postgres(migrate_database_url, 2).await?;
    sqlx::migrate!("../../migrations")
        .run(&pool)
        .await
        .map_err(|e| AppError::Internal(format!("Migration failed: {e}")))?;
    Ok(())
}
