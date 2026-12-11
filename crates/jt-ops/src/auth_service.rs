use chrono::{DateTime, Duration, Utc};
use jt_core::{
    generate_opaque_token, generate_otp_code, hash_password, issue_account_jwt, sha256_hex,
    verify_password, AppError, AppResult, Role,
};
use jt_db::begin_user_tx;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool, Postgres, Transaction};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::parse_role;

const VERIFICATION_TTL_SECS: i64 = 900;

#[derive(Debug, Clone)]
pub struct AuthRuntimeConfig {
    pub jwt_secret: String,
    pub jwt_issuer: String,
    pub jwt_ttl_hours: i64,
    pub refresh_token_ttl_days: i64,
    pub expose_debug_codes: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterRequest {
    pub email: String,
    pub full_name: String,
    pub phone: Option<String>,
    pub password: String,
    pub tenant_slug: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct LoginRequest {
    pub tenant_slug: Option<String>,
    pub email: String,
    pub password: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RefreshTokenRequest {
    pub refresh_token: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct LogoutRequest {
    pub refresh_token: Option<String>,
    pub all_sessions: Option<bool>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LogoutResponse {
    pub revoked_sessions: u64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LoginResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub token_type: String,
    pub expires_in_secs: i64,
    pub tenant_id: Option<Uuid>,
    pub user_id: Uuid,
    pub role: Role,
    pub is_platform_admin: bool,
    pub email_verified: bool,
    pub phone_verified: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RegisterResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub token_type: String,
    pub expires_in_secs: i64,
    pub tenant_id: Option<Uuid>,
    pub user_id: Uuid,
    pub role: Role,
    pub email_verified: bool,
    pub phone_verified: bool,
    pub verification_required: bool,
    pub verification_expires_in_secs: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub debug_email_verification_code: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct VerificationDispatchResponse {
    pub sent: bool,
    pub purpose: String,
    pub target_masked: String,
    pub expires_in_secs: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub debug_code: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ConfirmOtpRequest {
    pub code: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RequestPhoneVerifyRequest {
    pub phone: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ForgotPasswordRequest {
    pub email: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ResetPasswordRequest {
    pub email: String,
    pub code: String,
    pub new_password: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct StatusFlagResponse {
    pub success: bool,
    pub message: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateProfileRequest {
    pub full_name: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct DeleteAccountRequest {
    pub password: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DeleteAccountResponse {
    pub deleted: bool,
    pub user_id: Uuid,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MembershipSummaryDto {
    pub tenant_id: Uuid,
    pub tenant_slug: String,
    pub tenant_name: String,
    pub tenant_status: String,
    pub verification_status: String,
    pub role: Role,
    pub is_active: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct UserProfileResponse {
    pub user_id: Uuid,
    pub email: String,
    pub full_name: String,
    pub phone: Option<String>,
    pub is_platform_admin: bool,
    pub is_active: bool,
    pub email_verified: bool,
    pub email_verified_at: Option<DateTime<Utc>>,
    pub phone_verified: bool,
    pub phone_verified_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub memberships: Vec<MembershipSummaryDto>,
}

#[derive(FromRow)]
struct UserAuthRow {
    id: Uuid,
    email: String,
    full_name: String,
    phone: Option<String>,
    password_hash: String,
    is_platform_admin: bool,
    is_active: bool,
    email_verified: bool,
    email_verified_at: Option<DateTime<Utc>>,
    phone_verified: bool,
    phone_verified_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct MembershipRow {
    tenant_id: Uuid,
    tenant_slug: String,
    tenant_name: String,
    tenant_status: String,
    verification_status: String,
    role: String,
    is_active: bool,
}

fn normalize_email(email: &str) -> AppResult<String> {
    let trimmed = email.trim().to_lowercase();
    if trimmed.is_empty() || !trimmed.contains('@') || !trimmed.contains('.') {
        return Err(AppError::Validation("A valid email address is required".to_string()));
    }
    Ok(trimmed)
}

fn validate_password_strength(password: &str) -> AppResult<()> {
    if password.len() < 8 {
        return Err(AppError::Validation(
            "Password must be at least 8 characters long".to_string(),
        ));
    }
    Ok(())
}

fn mask_target(target: &str) -> String {
    if let Some((local, domain)) = target.split_once('@') {
        let prefix: String = local.chars().take(2).collect();
        format!("{prefix}***@{domain}")
    } else if target.len() > 4 {
        let suffix: String = target.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
        format!("***{suffix}")
    } else {
        "***".to_string()
    }
}

async fn issue_session_tokens(
    tx: &mut Transaction<'_, Postgres>,
    cfg: &AuthRuntimeConfig,
    user_id: Uuid,
    tenant_id: Option<Uuid>,
    role: Role,
    is_platform_admin: bool,
) -> AppResult<(String, String, i64)> {
    let access_token = issue_account_jwt(
        user_id,
        tenant_id,
        role,
        is_platform_admin,
        &cfg.jwt_secret,
        &cfg.jwt_issuer,
        cfg.jwt_ttl_hours,
    )?;

    let refresh_token = generate_opaque_token();
    let refresh_hash = sha256_hex(&refresh_token);
    let expires_at = Utc::now() + Duration::days(cfg.refresh_token_ttl_days);

    sqlx::query(
        r#"
        INSERT INTO refresh_tokens (user_id, tenant_id, token_hash, expires_at)
        VALUES ($1, $2, $3, $4)
        "#,
    )
    .bind(user_id)
    .bind(tenant_id)
    .bind(&refresh_hash)
    .bind(expires_at)
    .execute(&mut **tx)
    .await?;

    Ok((access_token, refresh_token, cfg.jwt_ttl_hours * 3600))
}

async fn create_verification_code(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    purpose: &str,
    target: &str,
    expose_debug: bool,
) -> AppResult<(i64, Option<String>)> {
    sqlx::query(
        r#"
        UPDATE verification_tokens
        SET consumed_at = NOW()
        WHERE user_id = $1 AND purpose = $2 AND consumed_at IS NULL
        "#,
    )
    .bind(user_id)
    .bind(purpose)
    .execute(&mut **tx)
    .await?;

    let code = generate_otp_code();
    let code_hash = sha256_hex(&code);
    let expires_at = Utc::now() + Duration::seconds(VERIFICATION_TTL_SECS);

    sqlx::query(
        r#"
        INSERT INTO verification_tokens (user_id, purpose, target, code_hash, expires_at)
        VALUES ($1, $2, $3, $4, $5)
        "#,
    )
    .bind(user_id)
    .bind(purpose)
    .bind(target)
    .bind(&code_hash)
    .bind(expires_at)
    .execute(&mut **tx)
    .await?;

    let debug_code = if expose_debug {
        tracing::info!(%user_id, purpose, target, code = %code, "Issued verification OTP");
        Some(code)
    } else {
        None
    };

    Ok((VERIFICATION_TTL_SECS, debug_code))
}

async fn consume_verification_code(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    purpose: &str,
    target: &str,
    code: &str,
) -> AppResult<()> {
    let trimmed = code.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation("Verification code is required".to_string()));
    }
    let code_hash = sha256_hex(trimmed);

    let token_id: Option<Uuid> = sqlx::query_scalar(
        r#"
        SELECT id
        FROM verification_tokens
        WHERE user_id = $1
          AND purpose = $2
          AND target = $3
          AND code_hash = $4
          AND consumed_at IS NULL
          AND expires_at > NOW()
        ORDER BY created_at DESC
        LIMIT 1
        FOR UPDATE
        "#,
    )
    .bind(user_id)
    .bind(purpose)
    .bind(target)
    .bind(&code_hash)
    .fetch_optional(&mut **tx)
    .await?;

    let token_id = token_id.ok_or_else(|| {
        AppError::Unauthorized("Invalid or expired verification code".to_string())
    })?;

    sqlx::query("UPDATE verification_tokens SET consumed_at = NOW() WHERE id = $1")
        .bind(token_id)
        .execute(&mut **tx)
        .await?;

    Ok(())
}

async fn load_user_auth_row(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
) -> AppResult<UserAuthRow> {
    let user: UserAuthRow = sqlx::query_as(
        r#"
        SELECT id, email, full_name, phone, password_hash, is_platform_admin,
               is_active, email_verified, email_verified_at,
               phone_verified, phone_verified_at, created_at
        FROM users
        WHERE id = $1 AND deleted_at IS NULL
        "#,
    )
    .bind(user_id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(|| AppError::Unauthorized("Account not found or deleted".to_string()))?;

    if !user.is_active {
        return Err(AppError::Forbidden(
            "Account is suspended or deactivated".to_string(),
        ));
    }
    Ok(user)
}

async fn load_user_profile_tx(
    tx: &mut Transaction<'_, Postgres>,
    user: UserAuthRow,
) -> AppResult<UserProfileResponse> {
    let rows: Vec<MembershipRow> = sqlx::query_as(
        r#"
        SELECT tm.tenant_id,
               t.slug AS tenant_slug,
               t.name AS tenant_name,
               t.status AS tenant_status,
               t.verification_status,
               tm.role,
               tm.is_active
        FROM tenant_memberships tm
        JOIN tenants t ON t.id = tm.tenant_id
        WHERE tm.user_id = $1
        ORDER BY tm.created_at ASC
        "#,
    )
    .bind(user.id)
    .fetch_all(&mut **tx)
    .await?;

    let memberships = rows
        .into_iter()
        .map(|r| {
            Ok(MembershipSummaryDto {
                tenant_id: r.tenant_id,
                tenant_slug: r.tenant_slug,
                tenant_name: r.tenant_name,
                tenant_status: r.tenant_status,
                verification_status: r.verification_status,
                role: parse_role(&r.role)?,
                is_active: r.is_active,
            })
        })
        .collect::<AppResult<Vec<_>>>()?;

    Ok(UserProfileResponse {
        user_id: user.id,
        email: user.email,
        full_name: user.full_name,
        phone: user.phone,
        is_platform_admin: user.is_platform_admin,
        is_active: user.is_active,
        email_verified: user.email_verified,
        email_verified_at: user.email_verified_at,
        phone_verified: user.phone_verified,
        phone_verified_at: user.phone_verified_at,
        created_at: user.created_at,
        memberships,
    })
}

pub async fn ensure_super_admin(
    pool: &PgPool,
    email: &str,
    password: &str,
    full_name: &str,
) -> AppResult<Uuid> {
    let normalized_email = normalize_email(email)?;
    validate_password_strength(password)?;
    let name = full_name.trim();
    if name.is_empty() {
        return Err(AppError::Validation("Super admin full_name is required".to_string()));
    }

    let existing_id: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM users WHERE LOWER(email) = $1")
            .bind(&normalized_email)
            .fetch_optional(pool)
            .await?;

    if let Some(id) = existing_id {
        sqlx::query(
            r#"
            UPDATE users
            SET is_platform_admin = TRUE,
                is_active = TRUE,
                deleted_at = NULL,
                email_verified = TRUE,
                email_verified_at = COALESCE(email_verified_at, NOW()),
                updated_at = NOW()
            WHERE id = $1
            "#,
        )
        .bind(id)
        .execute(pool)
        .await?;
        return Ok(id);
    }

    let password_hash = hash_password(password)?;
    let id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO users (
            email, full_name, password_hash,
            is_platform_admin, is_active, email_verified, email_verified_at
        )
        VALUES ($1, $2, $3, TRUE, TRUE, TRUE, NOW())
        RETURNING id
        "#,
    )
    .bind(&normalized_email)
    .bind(name)
    .bind(&password_hash)
    .fetch_one(pool)
    .await?;

    Ok(id)
}

pub async fn register_account(
    pool: &PgPool,
    cfg: &AuthRuntimeConfig,
    req: RegisterRequest,
) -> AppResult<RegisterResponse> {
    let email = normalize_email(&req.email)?;
    let full_name = req.full_name.trim().to_string();
    if full_name.is_empty() {
        return Err(AppError::Validation("full_name is required".to_string()));
    }
    validate_password_strength(&req.password)?;

    let phone = req
        .phone
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty());

    let mut tx = pool.begin().await?;

    let email_exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM users WHERE LOWER(email) = $1 AND deleted_at IS NULL)",
    )
    .bind(&email)
    .fetch_one(&mut *tx)
    .await?;
    if email_exists {
        return Err(AppError::Conflict(
            "An account with this email already exists".to_string(),
        ));
    }

    let tenant_id = match req.tenant_slug.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        Some(slug) => {
            let row: Option<(Uuid, String)> = sqlx::query_as(
                "SELECT id, status FROM tenants WHERE LOWER(slug) = LOWER($1)",
            )
            .bind(&slug)
            .fetch_optional(&mut *tx)
            .await?;
            let (tid, status) =
                row.ok_or_else(|| AppError::NotFound("Tenant not found".to_string()))?;
            if status != "ACTIVE" {
                return Err(AppError::Forbidden("Tenant is not active".to_string()));
            }
            Some(tid)
        }
        None => None,
    };

    let password_hash = hash_password(&req.password)?;
    let user_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO users (email, phone, full_name, password_hash)
        VALUES ($1, $2, $3, $4)
        RETURNING id
        "#,
    )
    .bind(&email)
    .bind(&phone)
    .bind(&full_name)
    .bind(&password_hash)
    .fetch_one(&mut *tx)
    .await?;

    if let Some(tid) = tenant_id {
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tid.to_string())
            .execute(&mut *tx)
            .await?;

        sqlx::query(
            r#"
            INSERT INTO tenant_memberships (tenant_id, user_id, role)
            VALUES ($1, $2, 'PASSENGER')
            "#,
        )
        .bind(tid)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    }

    let (verification_expires_in_secs, debug_email_verification_code) =
        create_verification_code(&mut tx, user_id, "EMAIL_VERIFY", &email, cfg.expose_debug_codes)
            .await?;

    let (access_token, refresh_token, expires_in_secs) = issue_session_tokens(
        &mut tx,
        cfg,
        user_id,
        tenant_id,
        Role::Passenger,
        false,
    )
    .await?;

    tx.commit().await?;

    Ok(RegisterResponse {
        access_token,
        refresh_token,
        token_type: "Bearer".to_string(),
        expires_in_secs,
        tenant_id,
        user_id,
        role: Role::Passenger,
        email_verified: false,
        phone_verified: false,
        verification_required: true,
        verification_expires_in_secs,
        debug_email_verification_code,
    })
}

pub async fn login_account(
    pool: &PgPool,
    cfg: &AuthRuntimeConfig,
    req: LoginRequest,
) -> AppResult<LoginResponse> {
    let email = req.email.trim().to_lowercase();
    if email.is_empty() || req.password.is_empty() {
        return Err(AppError::Unauthorized("Invalid credentials".to_string()));
    }

    let mut tx = pool.begin().await?;

    let user: Option<UserAuthRow> = sqlx::query_as(
        r#"
        SELECT id, email, full_name, phone, password_hash, is_platform_admin,
               is_active, email_verified, email_verified_at,
               phone_verified, phone_verified_at, created_at
        FROM users
        WHERE LOWER(email) = $1 AND deleted_at IS NULL
        "#,
    )
    .bind(&email)
    .fetch_optional(&mut *tx)
    .await?;

    let user = user.ok_or_else(|| AppError::Unauthorized("Invalid credentials".to_string()))?;

    if !verify_password(&req.password, &user.password_hash)? {
        return Err(AppError::Unauthorized("Invalid credentials".to_string()));
    }

    if !user.is_active {
        return Err(AppError::Forbidden(
            "Account is suspended or deactivated".to_string(),
        ));
    }

    let requested_slug = req
        .tenant_slug
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let (tenant_id, role) = match requested_slug {
        Some(slug) => {
            let tenant_row: Option<(Uuid, String)> = sqlx::query_as(
                "SELECT id, status FROM tenants WHERE LOWER(slug) = LOWER($1)",
            )
            .bind(&slug)
            .fetch_optional(&mut *tx)
            .await?;
            let (tid, status) =
                tenant_row.ok_or_else(|| AppError::Unauthorized("Invalid credentials".to_string()))?;
            if status != "ACTIVE" {
                return Err(AppError::Forbidden("Tenant account is not active".to_string()));
            }

            sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
                .bind(tid.to_string())
                .execute(&mut *tx)
                .await?;

            let role_str: Option<String> = sqlx::query_scalar(
                r#"
                SELECT role
                FROM tenant_memberships
                WHERE tenant_id = $1 AND user_id = $2 AND is_active = TRUE
                "#,
            )
            .bind(tid)
            .bind(user.id)
            .fetch_optional(&mut *tx)
            .await?;

            let role_str =
                role_str.ok_or_else(|| AppError::Unauthorized("Invalid credentials".to_string()))?;
            (Some(tid), parse_role(&role_str)?)
        }
        None => {
            if user.is_platform_admin {
                (None, Role::PlatformAdmin)
            } else {
                sqlx::query("SELECT set_config('app.current_user', $1, true)")
                    .bind(user.id.to_string())
                    .execute(&mut *tx)
                    .await?;

                let memberships: Vec<(Uuid, String)> = sqlx::query_as(
                    r#"
                    SELECT tm.tenant_id, tm.role
                    FROM tenant_memberships tm
                    JOIN tenants t ON t.id = tm.tenant_id
                    WHERE tm.user_id = $1 AND tm.is_active = TRUE AND t.status = 'ACTIVE'
                    ORDER BY tm.created_at ASC
                    "#,
                )
                .bind(user.id)
                .fetch_all(&mut *tx)
                .await?;

                match memberships.as_slice() {
                    [] => (None, Role::Passenger),
                    [(tid, role_str)] => (Some(*tid), parse_role(role_str)?),
                    _ => {
                        return Err(AppError::Validation(
                            "Multiple active tenant memberships found; specify tenant_slug".to_string(),
                        ));
                    }
                }
            }
        }
    };

    let (access_token, refresh_token, expires_in_secs) = issue_session_tokens(
        &mut tx,
        cfg,
        user.id,
        tenant_id,
        role,
        user.is_platform_admin,
    )
    .await?;

    tx.commit().await?;

    Ok(LoginResponse {
        access_token,
        refresh_token,
        token_type: "Bearer".to_string(),
        expires_in_secs,
        tenant_id,
        user_id: user.id,
        role,
        is_platform_admin: user.is_platform_admin,
        email_verified: user.email_verified,
        phone_verified: user.phone_verified,
    })
}

pub async fn refresh_session(
    pool: &PgPool,
    cfg: &AuthRuntimeConfig,
    req: RefreshTokenRequest,
) -> AppResult<LoginResponse> {
    let raw_token = req.refresh_token.trim();
    if raw_token.is_empty() {
        return Err(AppError::Validation("refresh_token is required".to_string()));
    }
    let token_hash = sha256_hex(raw_token);

    let mut tx = pool.begin().await?;

    #[derive(FromRow)]
    struct RefreshRow {
        id: Uuid,
        user_id: Uuid,
        tenant_id: Option<Uuid>,
        expires_at: DateTime<Utc>,
        revoked_at: Option<DateTime<Utc>>,
    }

    let token_row: RefreshRow = sqlx::query_as(
        r#"
        SELECT id, user_id, tenant_id, expires_at, revoked_at
        FROM refresh_tokens
        WHERE token_hash = $1
        FOR UPDATE
        "#,
    )
    .bind(&token_hash)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::Unauthorized("Invalid refresh token".to_string()))?;

    if token_row.revoked_at.is_some() || token_row.expires_at <= Utc::now() {
        return Err(AppError::Unauthorized(
            "Refresh token has expired or been revoked".to_string(),
        ));
    }

    let user = load_user_auth_row(&mut tx, token_row.user_id).await?;

    let (tenant_id, role) = match token_row.tenant_id {
        Some(tid) => {
            let status: Option<String> =
                sqlx::query_scalar("SELECT status FROM tenants WHERE id = $1")
                    .bind(tid)
                    .fetch_optional(&mut *tx)
                    .await?;
            if status.as_deref() != Some("ACTIVE") {
                return Err(AppError::Forbidden("Tenant account is not active".to_string()));
            }

            sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
                .bind(tid.to_string())
                .execute(&mut *tx)
                .await?;

            let role_str: Option<String> = sqlx::query_scalar(
                r#"
                SELECT role
                FROM tenant_memberships
                WHERE tenant_id = $1 AND user_id = $2 AND is_active = TRUE
                "#,
            )
            .bind(tid)
            .bind(user.id)
            .fetch_optional(&mut *tx)
            .await?;

            let role_str = role_str
                .ok_or_else(|| AppError::Forbidden("Tenant membership is no longer active".to_string()))?;
            (Some(tid), parse_role(&role_str)?)
        }
        None => {
            if user.is_platform_admin {
                (None, Role::PlatformAdmin)
            } else {
                (None, Role::Passenger)
            }
        }
    };

    sqlx::query("UPDATE refresh_tokens SET revoked_at = NOW() WHERE id = $1")
        .bind(token_row.id)
        .execute(&mut *tx)
        .await?;

    let (access_token, refresh_token, expires_in_secs) = issue_session_tokens(
        &mut tx,
        cfg,
        user.id,
        tenant_id,
        role,
        user.is_platform_admin,
    )
    .await?;

    tx.commit().await?;

    Ok(LoginResponse {
        access_token,
        refresh_token,
        token_type: "Bearer".to_string(),
        expires_in_secs,
        tenant_id,
        user_id: user.id,
        role,
        is_platform_admin: user.is_platform_admin,
        email_verified: user.email_verified,
        phone_verified: user.phone_verified,
    })
}

pub async fn logout_session(
    pool: &PgPool,
    user_id: Uuid,
    req: LogoutRequest,
) -> AppResult<LogoutResponse> {
    let res = if req.all_sessions.unwrap_or(false) {
        sqlx::query(
            "UPDATE refresh_tokens SET revoked_at = NOW() WHERE user_id = $1 AND revoked_at IS NULL",
        )
        .bind(user_id)
        .execute(pool)
        .await?
    } else if let Some(rt) = req.refresh_token.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        let token_hash = sha256_hex(&rt);
        sqlx::query(
            "UPDATE refresh_tokens SET revoked_at = NOW() WHERE user_id = $1 AND token_hash = $2 AND revoked_at IS NULL",
        )
        .bind(user_id)
        .bind(&token_hash)
        .execute(pool)
        .await?
    } else {
        return Err(AppError::Validation(
            "Provide refresh_token or set all_sessions = true".to_string(),
        ));
    };

    Ok(LogoutResponse {
        revoked_sessions: res.rows_affected(),
    })
}

pub async fn request_email_verification(
    pool: &PgPool,
    cfg: &AuthRuntimeConfig,
    user_id: Uuid,
) -> AppResult<VerificationDispatchResponse> {
    let mut tx = pool.begin().await?;
    let user = load_user_auth_row(&mut tx, user_id).await?;
    if user.email_verified {
        return Err(AppError::Conflict("Email is already verified".to_string()));
    }

    let (expires_in_secs, debug_code) = create_verification_code(
        &mut tx,
        user.id,
        "EMAIL_VERIFY",
        &user.email,
        cfg.expose_debug_codes,
    )
    .await?;

    tx.commit().await?;

    Ok(VerificationDispatchResponse {
        sent: true,
        purpose: "EMAIL_VERIFY".to_string(),
        target_masked: mask_target(&user.email),
        expires_in_secs,
        debug_code,
    })
}

pub async fn confirm_email_verification(
    pool: &PgPool,
    user_id: Uuid,
    req: ConfirmOtpRequest,
) -> AppResult<UserProfileResponse> {
    let mut tx = begin_user_tx(pool, user_id).await?;
    let user = load_user_auth_row(&mut tx, user_id).await?;

    consume_verification_code(&mut tx, user.id, "EMAIL_VERIFY", &user.email, &req.code).await?;

    sqlx::query(
        r#"
        UPDATE users
        SET email_verified = TRUE,
            email_verified_at = NOW(),
            updated_at = NOW()
        WHERE id = $1
        "#,
    )
    .bind(user.id)
    .execute(&mut *tx)
    .await?;

    let updated = load_user_auth_row(&mut tx, user.id).await?;
    let profile = load_user_profile_tx(&mut tx, updated).await?;
    tx.commit().await?;
    Ok(profile)
}

pub async fn request_phone_verification(
    pool: &PgPool,
    cfg: &AuthRuntimeConfig,
    user_id: Uuid,
    req: RequestPhoneVerifyRequest,
) -> AppResult<VerificationDispatchResponse> {
    let mut tx = pool.begin().await?;
    let user = load_user_auth_row(&mut tx, user_id).await?;

    let target_phone = match req.phone.map(|p| p.trim().to_string()).filter(|p| !p.is_empty()) {
        Some(new_phone) => {
            sqlx::query(
                r#"
                UPDATE users
                SET phone = $2,
                    phone_verified = FALSE,
                    phone_verified_at = NULL,
                    updated_at = NOW()
                WHERE id = $1
                "#,
            )
            .bind(user.id)
            .bind(&new_phone)
            .execute(&mut *tx)
            .await?;
            new_phone
        }
        None => user.phone.ok_or_else(|| {
            AppError::Validation("Provide phone number or set one on your profile first".to_string())
        })?,
    };

    let (expires_in_secs, debug_code) = create_verification_code(
        &mut tx,
        user.id,
        "PHONE_VERIFY",
        &target_phone,
        cfg.expose_debug_codes,
    )
    .await?;

    tx.commit().await?;

    Ok(VerificationDispatchResponse {
        sent: true,
        purpose: "PHONE_VERIFY".to_string(),
        target_masked: mask_target(&target_phone),
        expires_in_secs,
        debug_code,
    })
}

pub async fn confirm_phone_verification(
    pool: &PgPool,
    user_id: Uuid,
    req: ConfirmOtpRequest,
) -> AppResult<UserProfileResponse> {
    let mut tx = begin_user_tx(pool, user_id).await?;
    let user = load_user_auth_row(&mut tx, user_id).await?;
    let phone = user.phone.clone().ok_or_else(|| {
        AppError::Validation("No phone number configured on this account".to_string())
    })?;

    consume_verification_code(&mut tx, user.id, "PHONE_VERIFY", &phone, &req.code).await?;

    sqlx::query(
        r#"
        UPDATE users
        SET phone_verified = TRUE,
            phone_verified_at = NOW(),
            updated_at = NOW()
        WHERE id = $1
        "#,
    )
    .bind(user.id)
    .execute(&mut *tx)
    .await?;

    let updated = load_user_auth_row(&mut tx, user.id).await?;
    let profile = load_user_profile_tx(&mut tx, updated).await?;
    tx.commit().await?;
    Ok(profile)
}

pub async fn forgot_password(
    pool: &PgPool,
    cfg: &AuthRuntimeConfig,
    req: ForgotPasswordRequest,
) -> AppResult<VerificationDispatchResponse> {
    let email = normalize_email(&req.email)?;
    let mut tx = pool.begin().await?;

    let user: Option<(Uuid, bool)> = sqlx::query_as(
        "SELECT id, is_active FROM users WHERE LOWER(email) = $1 AND deleted_at IS NULL",
    )
    .bind(&email)
    .fetch_optional(&mut *tx)
    .await?;

    let mut debug_code = None;
    if let Some((user_id, true)) = user {
        let (_, code) = create_verification_code(
            &mut tx,
            user_id,
            "PASSWORD_RESET",
            &email,
            cfg.expose_debug_codes,
        )
        .await?;
        debug_code = code;
    }

    tx.commit().await?;

    Ok(VerificationDispatchResponse {
        sent: true,
        purpose: "PASSWORD_RESET".to_string(),
        target_masked: mask_target(&email),
        expires_in_secs: VERIFICATION_TTL_SECS,
        debug_code,
    })
}

pub async fn reset_password(
    pool: &PgPool,
    req: ResetPasswordRequest,
) -> AppResult<StatusFlagResponse> {
    let email = normalize_email(&req.email)?;
    validate_password_strength(&req.new_password)?;

    let mut tx = pool.begin().await?;
    let user_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM users WHERE LOWER(email) = $1 AND deleted_at IS NULL AND is_active = TRUE",
    )
    .bind(&email)
    .fetch_optional(&mut *tx)
    .await?;

    let user_id = user_id.ok_or_else(|| {
        AppError::Unauthorized("Invalid or expired verification code".to_string())
    })?;

    consume_verification_code(&mut tx, user_id, "PASSWORD_RESET", &email, &req.code).await?;

    let new_hash = hash_password(&req.new_password)?;
    sqlx::query("UPDATE users SET password_hash = $2, updated_at = NOW() WHERE id = $1")
        .bind(user_id)
        .bind(&new_hash)
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        "UPDATE refresh_tokens SET revoked_at = NOW() WHERE user_id = $1 AND revoked_at IS NULL",
    )
    .bind(user_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(StatusFlagResponse {
        success: true,
        message: "Password reset successfully; please sign in again".to_string(),
    })
}

pub async fn change_password(
    pool: &PgPool,
    user_id: Uuid,
    req: ChangePasswordRequest,
) -> AppResult<StatusFlagResponse> {
    validate_password_strength(&req.new_password)?;

    let mut tx = pool.begin().await?;
    let user = load_user_auth_row(&mut tx, user_id).await?;

    if !verify_password(&req.current_password, &user.password_hash)? {
        return Err(AppError::Unauthorized("Current password is incorrect".to_string()));
    }

    let new_hash = hash_password(&req.new_password)?;
    sqlx::query("UPDATE users SET password_hash = $2, updated_at = NOW() WHERE id = $1")
        .bind(user.id)
        .bind(&new_hash)
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        "UPDATE refresh_tokens SET revoked_at = NOW() WHERE user_id = $1 AND revoked_at IS NULL",
    )
    .bind(user.id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(StatusFlagResponse {
        success: true,
        message: "Password changed and existing sessions revoked".to_string(),
    })
}

pub async fn get_my_profile(pool: &PgPool, user_id: Uuid) -> AppResult<UserProfileResponse> {
    let mut tx = begin_user_tx(pool, user_id).await?;
    let user = load_user_auth_row(&mut tx, user_id).await?;
    let profile = load_user_profile_tx(&mut tx, user).await?;
    tx.commit().await?;
    Ok(profile)
}

pub async fn update_my_profile(
    pool: &PgPool,
    user_id: Uuid,
    req: UpdateProfileRequest,
) -> AppResult<UserProfileResponse> {
    let mut tx = begin_user_tx(pool, user_id).await?;
    let user = load_user_auth_row(&mut tx, user_id).await?;

    let mut new_email = None;
    if let Some(raw_email) = req.email {
        let normalized = normalize_email(&raw_email)?;
        if normalized != user.email {
            let in_use: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM users WHERE LOWER(email) = $1 AND id <> $2 AND deleted_at IS NULL)",
            )
            .bind(&normalized)
            .bind(user.id)
            .fetch_one(&mut *tx)
            .await?;
            if in_use {
                return Err(AppError::Conflict("Email is already in use".to_string()));
            }
            new_email = Some(normalized);
        }
    }

    let new_full_name = match req.full_name {
        Some(n) => {
            let trimmed = n.trim().to_string();
            if trimmed.is_empty() {
                return Err(AppError::Validation("full_name cannot be empty".to_string()));
            }
            Some(trimmed)
        }
        None => None,
    };

    let new_phone = req
        .phone
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty() && Some(p) != user.phone.as_ref());

    if let Some(ref email_val) = new_email {
        sqlx::query(
            r#"
            UPDATE users
            SET email = $2,
                email_verified = FALSE,
                email_verified_at = NULL,
                updated_at = NOW()
            WHERE id = $1
            "#,
        )
        .bind(user.id)
        .bind(email_val)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            "UPDATE verification_tokens SET consumed_at = NOW() WHERE user_id = $1 AND purpose = 'EMAIL_VERIFY' AND consumed_at IS NULL",
        )
        .bind(user.id)
        .execute(&mut *tx)
        .await?;
    }

    if let Some(ref phone_val) = new_phone {
        sqlx::query(
            r#"
            UPDATE users
            SET phone = $2,
                phone_verified = FALSE,
                phone_verified_at = NULL,
                updated_at = NOW()
            WHERE id = $1
            "#,
        )
        .bind(user.id)
        .bind(phone_val)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            "UPDATE verification_tokens SET consumed_at = NOW() WHERE user_id = $1 AND purpose = 'PHONE_VERIFY' AND consumed_at IS NULL",
        )
        .bind(user.id)
        .execute(&mut *tx)
        .await?;
    }

    if let Some(ref name_val) = new_full_name {
        sqlx::query("UPDATE users SET full_name = $2, updated_at = NOW() WHERE id = $1")
            .bind(user.id)
            .bind(name_val)
            .execute(&mut *tx)
            .await?;
    }

    let updated = load_user_auth_row(&mut tx, user.id).await?;
    let profile = load_user_profile_tx(&mut tx, updated).await?;
    tx.commit().await?;
    Ok(profile)
}

pub(crate) async fn ensure_user_deletable_tx(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    is_platform_admin: bool,
) -> AppResult<()> {
    if is_platform_admin {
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
        .bind(user_id)
        .fetch_one(&mut **tx)
        .await?;
        if other_admins == 0 {
            return Err(AppError::Conflict(
                "Cannot delete the last active platform super admin".to_string(),
            ));
        }
    }

    let owned_tenants: Vec<Uuid> = sqlx::query_scalar(
        r#"
        SELECT tm.tenant_id
        FROM tenant_memberships tm
        JOIN tenants t ON t.id = tm.tenant_id
        WHERE tm.user_id = $1
          AND tm.role = 'TENANT_OWNER'
          AND tm.is_active = TRUE
          AND t.status IN ('ACTIVE', 'ONBOARDING')
        "#,
    )
    .bind(user_id)
    .fetch_all(&mut **tx)
    .await?;

    for tid in owned_tenants {
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tid.to_string())
            .execute(&mut **tx)
            .await?;

        let other_owners: i64 = sqlx::query_scalar(
            r#"
            SELECT COUNT(*)
            FROM tenant_memberships
            WHERE tenant_id = $1
              AND role = 'TENANT_OWNER'
              AND is_active = TRUE
              AND user_id <> $2
            "#,
        )
        .bind(tid)
        .bind(user_id)
        .fetch_one(&mut **tx)
        .await?;

        if other_owners == 0 {
            return Err(AppError::Conflict(
                "Cannot delete account while sole active owner of an active tenant; transfer ownership or close the tenant first".to_string(),
            ));
        }
    }

    Ok(())
}

pub(crate) async fn anonymize_and_soft_delete_user_tx(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
) -> AppResult<()> {
    let anonymized_email = format!("deleted-{user_id}@deleted.local");

    sqlx::query(
        r#"
        UPDATE users
        SET email = $2,
            phone = NULL,
            full_name = 'Deleted User',
            password_hash = '!',
            is_platform_admin = FALSE,
            is_active = FALSE,
            email_verified = FALSE,
            email_verified_at = NULL,
            phone_verified = FALSE,
            phone_verified_at = NULL,
            deleted_at = NOW(),
            updated_at = NOW()
        WHERE id = $1
        "#,
    )
    .bind(user_id)
    .bind(&anonymized_email)
    .execute(&mut **tx)
    .await?;

    // Uses app.current_user RLS USING clause (DELETE does not evaluate WITH CHECK)
    sqlx::query("DELETE FROM tenant_memberships WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut **tx)
        .await?;

    sqlx::query(
        "UPDATE refresh_tokens SET revoked_at = NOW() WHERE user_id = $1 AND revoked_at IS NULL",
    )
    .bind(user_id)
    .execute(&mut **tx)
    .await?;

    sqlx::query("DELETE FROM verification_tokens WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut **tx)
        .await?;

    Ok(())
}

pub async fn delete_my_account(
    pool: &PgPool,
    user_id: Uuid,
    req: DeleteAccountRequest,
) -> AppResult<DeleteAccountResponse> {
    let mut tx = begin_user_tx(pool, user_id).await?;
    let user = load_user_auth_row(&mut tx, user_id).await?;

    if !verify_password(&req.password, &user.password_hash)? {
        return Err(AppError::Unauthorized("Password is incorrect".to_string()));
    }

    ensure_user_deletable_tx(&mut tx, user.id, user.is_platform_admin).await?;
    anonymize_and_soft_delete_user_tx(&mut tx, user.id).await?;

    tx.commit().await?;

    Ok(DeleteAccountResponse {
        deleted: true,
        user_id,
    })
}
