use axum::{
    extract::FromRequestParts,
    http::{header::AUTHORIZATION, request::Parts},
};
use jt_core::{verify_jwt, AccountContext, AppError, JwtClaims, Role, TenantContext};

use crate::state::AppState;

fn extract_claims(parts: &Parts, state: &AppState) -> Result<JwtClaims, AppError> {
    let auth_header = parts
        .headers
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| AppError::Unauthorized("Missing Authorization header".to_string()))?;

    let token = auth_header
        .strip_prefix("Bearer ")
        .ok_or_else(|| AppError::Unauthorized("Expected Bearer token".to_string()))?;

    verify_jwt(token, &state.jwt_secret, &state.jwt_issuer)
}

pub struct AuthUser(pub TenantContext);

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let claims = extract_claims(parts, state)?;
        let tenant_id = claims.tenant_id.ok_or_else(|| {
            AppError::Forbidden("Tenant-scoped authentication required".to_string())
        })?;

        Ok(AuthUser(TenantContext {
            tenant_id,
            user_id: claims.sub,
            role: claims.role,
        }))
    }
}

pub struct AccountUser(pub AccountContext);

impl FromRequestParts<AppState> for AccountUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let claims = extract_claims(parts, state)?;

        Ok(AccountUser(AccountContext {
            user_id: claims.sub,
            tenant_id: claims.tenant_id,
            role: claims.role,
            is_platform_admin: claims.is_platform_admin,
        }))
    }
}

pub struct PlatformAdminUser(pub AccountContext);

impl FromRequestParts<AppState> for PlatformAdminUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let claims = extract_claims(parts, state)?;
        if !claims.is_platform_admin || claims.role != Role::PlatformAdmin {
            return Err(AppError::Forbidden(
                "Platform super admin role required".to_string(),
            ));
        }

        let active_admin: bool = sqlx::query_scalar(
            r#"
            SELECT EXISTS(
                SELECT 1 FROM users
                WHERE id = $1
                  AND is_platform_admin = TRUE
                  AND is_active = TRUE
                  AND deleted_at IS NULL
            )
            "#,
        )
        .bind(claims.sub)
        .fetch_one(&state.db)
        .await?;

        if !active_admin {
            return Err(AppError::Forbidden(
                "Platform super admin account is inactive or revoked".to_string(),
            ));
        }

        Ok(PlatformAdminUser(AccountContext {
            user_id: claims.sub,
            tenant_id: claims.tenant_id,
            role: claims.role,
            is_platform_admin: true,
        }))
    }
}

pub fn require_ops_staff(role: Role) -> Result<(), AppError> {
    if role.is_ops_staff() {
        Ok(())
    } else {
        Err(AppError::Forbidden(
            "Operations staff role required".to_string(),
        ))
    }
}

pub fn require_crew(role: Role) -> Result<(), AppError> {
    if role.is_crew() || role.is_ops_staff() {
        Ok(())
    } else {
        Err(AppError::Forbidden(
            "Driver or conductor role required".to_string(),
        ))
    }
}
