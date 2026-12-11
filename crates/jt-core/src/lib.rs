pub mod auth;
pub mod error;

pub use auth::{
    generate_tenant_keypair, hash_password, issue_jwt, sign_qr_payload, verify_jwt,
    verify_password, verify_qr_payload, JwtClaims, Role, TenantContext, TicketQrPayload,
};
pub use error::{AppError, AppResult};
