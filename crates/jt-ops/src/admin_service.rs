use chrono::{DateTime, Utc};
use jt_core::{AppError, AppResult, Role};
use jt_db::begin_user_tx;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool, QueryBuilder};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::auth_service::{
    anonymize_and_soft_delete_user_tx, ensure_user_deletable_tx, DeleteAccountResponse,
};
use crate::parse_role;

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct PlatformOverviewDto {
    pub total_tenants: i64,
    pub active_tenants: i64,
    pub suspended_tenants: i64,
    pub pending_verification_tenants: i64,
    pub verified_tenants: i64,
    pub total_users: i64,
    pub active_users: i64,
    pub platform_admins: i64,
    pub total_trips: i64,
    pub total_confirmed_bookings: i64,
}

#[derive(Debug, Deserialize)]
pub struct AdminTenantListQuery {
    pub status: Option<String>,
    pub verification_status: Option<String>,
    pub search: Option<String>,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct AdminTenantDto {
    pub id: Uuid,
    pub slug: String,
    pub name: String,
    pub custom_domain: Option<String>,
    pub status: String,
    pub verification_status: String,
    pub verified_at: Option<DateTime<Utc>>,
    pub verified_by: Option<Uuid>,
    pub verification_notes: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminTenantMemberDto {
    pub user_id: Uuid,
    pub email: String,
    pub full_name: String,
    pub role: Role,
    pub is_active: bool,
    pub email_verified: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminTenantDetailDto {
    pub tenant: AdminTenantDto,
    pub currency: Option<String>,
    pub timezone: Option<String>,
    pub members: Vec<AdminTenantMemberDto>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateTenantVerificationRequest {
    pub verification_status: String,
    pub notes: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateTenantStatusRequest {
    pub status: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct DeleteTenantRequest {
    pub confirm_slug: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DeleteTenantResponse {
    pub deleted: bool,
    pub tenant_id: Uuid,
    pub slug: String,
}

#[derive(Debug, Deserialize)]
pub struct AdminUserListQuery {
    pub is_platform_admin: Option<bool>,
    pub is_active: Option<bool>,
    pub email_verified: Option<bool>,
    pub include_deleted: Option<bool>,
    pub search: Option<String>,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct AdminUserDto {
    pub id: Uuid,
    pub email: String,
    pub full_name: String,
    pub phone: Option<String>,
    pub is_platform_admin: bool,
    pub is_active: bool,
    pub email_verified: bool,
    pub email_verified_at: Option<DateTime<Utc>>,
    pub phone_verified: bool,
    pub phone_verified_at: Option<DateTime<Utc>>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AdminUpdateUserRequest {
    pub is_active: Option<bool>,
    pub is_platform_admin: Option<bool>,
    pub email_verified: Option<bool>,
    pub phone_verified: Option<bool>,
}

const TENANT_SELECT_COLS: &str = r#"
    id, slug, name, custom_domain, status, verification_status,
    verified_at, verified_by, verification_notes, created_at, updated_at
"#;

const USER_SELECT_COLS: &str = r#"
    id, email, full_name, phone, is_platform_admin, is_active,
    email_verified, email_verified_at, phone_verified, phone_verified_at,
    deleted_at, created_at, updated_at
"#;

pub async fn get_platform_overview(pool: &PgPool) -> AppResult<PlatformOverviewDto> {
    let row: PlatformOverviewDto = sqlx::query_as("SELECT * FROM platform_overview_counts()")
        .fetch_one(pool)
        .await?;
    Ok(row)
}

pub async fn admin_list_tenants(
    pool: &PgPool,
    query: AdminTenantListQuery,
) -> AppResult<Vec<AdminTenantDto>> {
    let mut qb = QueryBuilder::new(format!("SELECT {TENANT_SELECT_COLS} FROM tenants WHERE 1=1"));

    if let Some(status) = query.status.map(|s| s.trim().to_uppercase()).filter(|s| !s.is_empty()) {
        qb.push(" AND status = ").push_bind(status);
    }
    if let Some(vs) = query
        .verification_status
        .map(|s| s.trim().to_uppercase())
        .filter(|s| !s.is_empty())
    {
        qb.push(" AND verification_status = ").push_bind(vs);
    }
    if let Some(search) = query.search.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        let pattern = format!("%{search}%");
        qb.push(" AND (slug ILIKE ")
            .push_bind(pattern.clone())
            .push(" OR name ILIKE ")
            .push_bind(pattern)
            .push(")");
    }

    qb.push(" ORDER BY created_at DESC");

    let rows: Vec<AdminTenantDto> = qb.build_query_as().fetch_all(pool).await?;
    Ok(rows)
}

pub async fn admin_get_tenant_detail(
    pool: &PgPool,
    tenant_id: Uuid,
) -> AppResult<AdminTenantDetailDto> {
    let mut tx = pool.begin().await?;

    let tenant: AdminTenantDto = sqlx::query_as(&format!(
        "SELECT {TENANT_SELECT_COLS} FROM tenants WHERE id = $1"
    ))
    .bind(tenant_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Tenant not found".to_string()))?;

    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(tenant_id.to_string())
        .execute(&mut *tx)
        .await?;

    let cfg: Option<(String, String)> = sqlx::query_as(
        "SELECT currency, timezone FROM tenant_configs WHERE tenant_id = $1",
    )
    .bind(tenant_id)
    .fetch_optional(&mut *tx)
    .await?;

    #[derive(FromRow)]
    struct RawMember {
        user_id: Uuid,
        email: String,
        full_name: String,
        role: String,
        is_active: bool,
        email_verified: bool,
    }

    let raw_members: Vec<RawMember> = sqlx::query_as(
        r#"
        SELECT u.id AS user_id, u.email, u.full_name, tm.role, tm.is_active, u.email_verified
        FROM tenant_memberships tm
        JOIN users u ON u.id = tm.user_id
        WHERE tm.tenant_id = $1 AND u.deleted_at IS NULL
        ORDER BY tm.created_at ASC
        "#,
    )
    .bind(tenant_id)
    .fetch_all(&mut *tx)
    .await?;

    tx.commit().await?;

    let members = raw_members
        .into_iter()
        .map(|m| {
            Ok(AdminTenantMemberDto {
                user_id: m.user_id,
                email: m.email,
                full_name: m.full_name,
                role: parse_role(&m.role)?,
                is_active: m.is_active,
                email_verified: m.email_verified,
            })
        })
        .collect::<AppResult<Vec<_>>>()?;

    Ok(AdminTenantDetailDto {
        tenant,
        currency: cfg.as_ref().map(|c| c.0.clone()),
        timezone: cfg.map(|c| c.1),
        members,
    })
}

pub async fn admin_update_tenant_verification(
    pool: &PgPool,
    admin_user_id: Uuid,
    tenant_id: Uuid,
    req: UpdateTenantVerificationRequest,
) -> AppResult<AdminTenantDto> {
    let status = req.verification_status.trim().to_uppercase();
    if !matches!(status.as_str(), "PENDING" | "VERIFIED" | "REJECTED") {
        return Err(AppError::Validation(
            "verification_status must be PENDING, VERIFIED, or REJECTED".to_string(),
        ));
    }
    let notes = req.notes.map(|n| n.trim().to_string()).filter(|n| !n.is_empty());

    let tenant: AdminTenantDto = sqlx::query_as(&format!(
        r#"
        UPDATE tenants
        SET verification_status = $2,
            verified_at = CASE WHEN $2 = 'VERIFIED' THEN NOW() ELSE NULL END,
            verified_by = CASE WHEN $2 IN ('VERIFIED', 'REJECTED') THEN $3 ELSE NULL END,
            verification_notes = $4,
            updated_at = NOW()
        WHERE id = $1
        RETURNING {TENANT_SELECT_COLS}
        "#
    ))
    .bind(tenant_id)
    .bind(&status)
    .bind(admin_user_id)
    .bind(&notes)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("Tenant not found".to_string()))?;

    Ok(tenant)
}

pub async fn admin_update_tenant_status(
    pool: &PgPool,
    tenant_id: Uuid,
    req: UpdateTenantStatusRequest,
) -> AppResult<AdminTenantDto> {
    let status = req.status.trim().to_uppercase();
    if !matches!(status.as_str(), "ACTIVE" | "SUSPENDED" | "ONBOARDING") {
        return Err(AppError::Validation(
            "status must be ACTIVE, SUSPENDED, or ONBOARDING".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;

    let tenant: AdminTenantDto = sqlx::query_as(&format!(
        r#"
        UPDATE tenants
        SET status = $2,
            updated_at = NOW()
        WHERE id = $1
        RETURNING {TENANT_SELECT_COLS}
        "#
    ))
    .bind(tenant_id)
    .bind(&status)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Tenant not found".to_string()))?;

    if status == "SUSPENDED" {
        sqlx::query(
            "UPDATE refresh_tokens SET revoked_at = NOW() WHERE tenant_id = $1 AND revoked_at IS NULL",
        )
        .bind(tenant_id)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    Ok(tenant)
}

pub async fn admin_delete_tenant(
    pool: &PgPool,
    tenant_id: Uuid,
    req: DeleteTenantRequest,
) -> AppResult<DeleteTenantResponse> {
    let mut tx = pool.begin().await?;

    let slug: String = sqlx::query_scalar("SELECT slug FROM tenants WHERE id = $1 FOR UPDATE")
        .bind(tenant_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("Tenant not found".to_string()))?;

    if !req.confirm_slug.trim().eq_ignore_ascii_case(&slug) {
        return Err(AppError::Validation(
            "confirm_slug must match the tenant slug exactly".to_string(),
        ));
    }

    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(tenant_id.to_string())
        .execute(&mut *tx)
        .await?;

    // Delete in strict topological dependency order to satisfy non-cascading FKs + RLS
    let tenant_scoped_tables = [
        "tickets",
        "bookings",
        "telemetry_logs",
        "seat_availability",
        "trip_stops",
        "trips",
        "schedules",
        "route_stops",
        "routes",
        "stops",
        "buses",
        "seats",
        "seat_layouts",
        "refresh_tokens",
        "tenant_memberships",
        "tenant_configs",
    ];
    for table in tenant_scoped_tables {
        let sql = format!("DELETE FROM {table} WHERE tenant_id = $1");
        sqlx::query(&sql).bind(tenant_id).execute(&mut *tx).await?;
    }

    sqlx::query("DELETE FROM tenants WHERE id = $1")
        .bind(tenant_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;

    Ok(DeleteTenantResponse {
        deleted: true,
        tenant_id,
        slug,
    })
}

pub async fn admin_list_users(
    pool: &PgPool,
    query: AdminUserListQuery,
) -> AppResult<Vec<AdminUserDto>> {
    let mut qb = QueryBuilder::new(format!("SELECT {USER_SELECT_COLS} FROM users WHERE 1=1"));

    if !query.include_deleted.unwrap_or(false) {
        qb.push(" AND deleted_at IS NULL");
    }
    if let Some(is_admin) = query.is_platform_admin {
        qb.push(" AND is_platform_admin = ").push_bind(is_admin);
    }
    if let Some(is_active) = query.is_active {
        qb.push(" AND is_active = ").push_bind(is_active);
    }
    if let Some(email_verified) = query.email_verified {
        qb.push(" AND email_verified = ").push_bind(email_verified);
    }
    if let Some(search) = query.search.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        let pattern = format!("%{search}%");
        qb.push(" AND (email ILIKE ")
            .push_bind(pattern.clone())
            .push(" OR full_name ILIKE ")
            .push_bind(pattern)
            .push(")");
    }

    qb.push(" ORDER BY created_at DESC");

    let rows: Vec<AdminUserDto> = qb.build_query_as().fetch_all(pool).await?;
    Ok(rows)
}

pub async fn admin_update_user(
    pool: &PgPool,
    acting_admin_id: Uuid,
    target_user_id: Uuid,
    req: AdminUpdateUserRequest,
) -> AppResult<AdminUserDto> {
    let mut tx = pool.begin().await?;

    let existing: AdminUserDto = sqlx::query_as(&format!(
        "SELECT {USER_SELECT_COLS} FROM users WHERE id = $1 FOR UPDATE"
    ))
    .bind(target_user_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("User not found".to_string()))?;

    if existing.deleted_at.is_some() {
        return Err(AppError::Conflict("Cannot modify a deleted user account".to_string()));
    }

    let revoking_self_or_admin = (req.is_platform_admin == Some(false) || req.is_active == Some(false))
        && existing.is_platform_admin;

    if revoking_self_or_admin {
        if acting_admin_id == target_user_id {
            return Err(AppError::Conflict(
                "Super admin cannot deactivate or demote their own account".to_string(),
            ));
        }

        let other_admins: i64 = sqlx::query_scalar(
            r#"
            SELECT COUNT(*)
            FROM users
            WHERE is_platform_admin = TRUE
              AND is_active = TRUE
              AND deleted_at IS NULL
              AND id <> $1
            "#,
        )
        .bind(target_user_id)
        .fetch_one(&mut *tx)
        .await?;

        if other_admins == 0 {
            return Err(AppError::Conflict(
                "Cannot deactivate or demote the last active platform super admin".to_string(),
            ));
        }
    }

    let updated: AdminUserDto = sqlx::query_as(&format!(
        r#"
        UPDATE users
        SET is_active = COALESCE($2, is_active),
            is_platform_admin = COALESCE($3, is_platform_admin),
            email_verified = COALESCE($4, email_verified),
            email_verified_at = CASE
                WHEN $4 IS TRUE THEN COALESCE(email_verified_at, NOW())
                WHEN $4 IS FALSE THEN NULL
                ELSE email_verified_at
            END,
            phone_verified = COALESCE($5, phone_verified),
            phone_verified_at = CASE
                WHEN $5 IS TRUE THEN COALESCE(phone_verified_at, NOW())
                WHEN $5 IS FALSE THEN NULL
                ELSE phone_verified_at
            END,
            updated_at = NOW()
        WHERE id = $1
        RETURNING {USER_SELECT_COLS}
        "#
    ))
    .bind(target_user_id)
    .bind(req.is_active)
    .bind(req.is_platform_admin)
    .bind(req.email_verified)
    .bind(req.phone_verified)
    .fetch_one(&mut *tx)
    .await?;

    if req.is_active == Some(false) {
        sqlx::query(
            "UPDATE refresh_tokens SET revoked_at = NOW() WHERE user_id = $1 AND revoked_at IS NULL",
        )
        .bind(target_user_id)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    Ok(updated)
}

pub async fn admin_delete_user(
    pool: &PgPool,
    acting_admin_id: Uuid,
    target_user_id: Uuid,
) -> AppResult<DeleteAccountResponse> {
    if acting_admin_id == target_user_id {
        return Err(AppError::Conflict(
            "Super admin cannot delete their own account via admin endpoint; use DELETE /api/v1/auth/me after transferring role".to_string(),
        ));
    }

    let mut tx = begin_user_tx(pool, target_user_id).await?;

    let row: Option<(bool, Option<DateTime<Utc>>)> =
        sqlx::query_as("SELECT is_platform_admin, deleted_at FROM users WHERE id = $1 FOR UPDATE")
            .bind(target_user_id)
            .fetch_optional(&mut *tx)
            .await?;

    let (is_platform_admin, deleted_at) =
        row.ok_or_else(|| AppError::NotFound("User not found".to_string()))?;

    if deleted_at.is_some() {
        return Err(AppError::Conflict("User account is already deleted".to_string()));
    }

    ensure_user_deletable_tx(&mut tx, target_user_id, is_platform_admin).await?;
    anonymize_and_soft_delete_user_tx(&mut tx, target_user_id).await?;

    tx.commit().await?;

    Ok(DeleteAccountResponse {
        deleted: true,
        user_id: target_user_id,
    })
}
