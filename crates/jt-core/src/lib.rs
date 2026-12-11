pub mod auth;
pub mod error;

pub use auth::{
    generate_opaque_token, generate_otp_code, generate_tenant_keypair, hash_password,
    issue_account_jwt, issue_jwt, sha256_hex, sign_qr_payload, verify_jwt, verify_password,
    verify_qr_payload, AccountContext, JwtClaims, Role, TenantContext, TicketQrPayload,
};
pub use error::{AppError, AppResult};
