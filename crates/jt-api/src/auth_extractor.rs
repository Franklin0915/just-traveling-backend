use axum::{
    extract::FromRequestParts,
    http::{header::AUTHORIZATION, request::Parts},
};
use jt_core::{verify_jwt, AppError, Role, TenantContext};

use crate::state::AppState;

pub struct AuthUser(pub TenantContext);

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let auth_header = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| AppError::Unauthorized("Missing Authorization header".to_string()))?;

        let token = auth_header
            .strip_prefix("Bearer ")
            .ok_or_else(|| AppError::Unauthorized("Expected Bearer token".to_string()))?;

        let claims = verify_jwt(token, &state.jwt_secret, &state.jwt_issuer)?;

        Ok(AuthUser(TenantContext {
            tenant_id: claims.tenant_id,
            user_id: claims.sub,
            role: claims.role,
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
