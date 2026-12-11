use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use chrono::{Duration, Utc};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Role {
    TenantOwner,
    OpsManager,
    Dispatcher,
    TerminalAgent,
    FinanceAdmin,
    Driver,
    Conductor,
    Passenger,
}

impl Role {
    pub fn as_db_str(self) -> &'static str {
        match self {
            Role::TenantOwner => "TENANT_OWNER",
            Role::OpsManager => "OPS_MANAGER",
            Role::Dispatcher => "DISPATCHER",
            Role::TerminalAgent => "TERMINAL_AGENT",
            Role::FinanceAdmin => "FINANCE_ADMIN",
            Role::Driver => "DRIVER",
            Role::Conductor => "CONDUCTOR",
            Role::Passenger => "PASSENGER",
        }
    }

    pub fn is_ops_staff(self) -> bool {
        matches!(
            self,
            Role::TenantOwner
                | Role::OpsManager
                | Role::Dispatcher
                | Role::TerminalAgent
                | Role::FinanceAdmin
        )
    }

    pub fn is_crew(self) -> bool {
        matches!(self, Role::Driver | Role::Conductor)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JwtClaims {
    pub sub: Uuid,
    pub tenant_id: Uuid,
    pub role: Role,
    pub iss: String,
    pub iat: i64,
    pub exp: i64,
}

#[derive(Debug, Clone)]
pub struct TenantContext {
    pub tenant_id: Uuid,
    pub user_id: Uuid,
    pub role: Role,
}

pub fn issue_jwt(
    user_id: Uuid,
    tenant_id: Uuid,
    role: Role,
    secret: &str,
    issuer: &str,
    ttl_hours: i64,
) -> AppResult<String> {
    let now = Utc::now();
    let claims = JwtClaims {
        sub: user_id,
        tenant_id,
        role,
        iss: issuer.to_string(),
        iat: now.timestamp(),
        exp: (now + Duration::hours(ttl_hours)).timestamp(),
    };

    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )
    .map_err(|e| AppError::Internal(format!("JWT encode failed: {e}")))
}

pub fn verify_jwt(token: &str, secret: &str, issuer: &str) -> AppResult<JwtClaims> {
    let mut validation = Validation::default();
    validation.set_issuer(&[issuer]);

    decode::<JwtClaims>(
        token,
        &DecodingKey::from_secret(secret.as_bytes()),
        &validation,
    )
    .map(|data| data.claims)
    .map_err(|e| AppError::Unauthorized(format!("Invalid token: {e}")))
}

pub fn hash_password(password: &str) -> AppResult<String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| AppError::Internal(format!("Password hash failed: {e}")))
}

pub fn verify_password(password: &str, hash: &str) -> AppResult<bool> {
    let parsed =
        PasswordHash::new(hash).map_err(|e| AppError::Internal(format!("Invalid hash: {e}")))?;
    Ok(Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok())
}

/// Offline-verifiable ticket QR payload signed with the tenant's Ed25519 private key.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, ToSchema)]
pub struct TicketQrPayload {
    pub ticket_id: Uuid,
    pub tenant_id: Uuid,
    pub trip_id: Uuid,
    pub seat_number: String,
    pub from_stop_seq: i32,
    pub to_stop_seq: i32,
    pub exp_unix: i64,
}

pub fn generate_tenant_keypair() -> ([u8; 32], [u8; 32]) {
    let signing = SigningKey::generate(&mut OsRng);
    let verifying = signing.verifying_key();
    (verifying.to_bytes(), signing.to_bytes())
}

pub fn sign_qr_payload(payload: &TicketQrPayload, signing_key_bytes: &[u8; 32]) -> AppResult<(String, String)> {
    let json = serde_json::to_vec(payload)
        .map_err(|e| AppError::Internal(format!("Serialize QR payload failed: {e}")))?;
    let encoded_payload = URL_SAFE_NO_PAD.encode(&json);

    let signing_key = SigningKey::from_bytes(signing_key_bytes);
    let sig: Signature = signing_key.sign(encoded_payload.as_bytes());
    let encoded_sig = URL_SAFE_NO_PAD.encode(sig.to_bytes());

    Ok((encoded_payload, encoded_sig))
}

pub fn verify_qr_payload(
    encoded_payload: &str,
    encoded_sig: &str,
    public_key_bytes: &[u8; 32],
    now_unix: i64,
) -> AppResult<TicketQrPayload> {
    let sig_bytes = URL_SAFE_NO_PAD
        .decode(encoded_sig)
        .map_err(|_| AppError::Validation("Malformed QR signature encoding".to_string()))?;
    let sig_array: [u8; 64] = sig_bytes
        .try_into()
        .map_err(|_| AppError::Validation("Invalid QR signature length".to_string()))?;
    let sig = Signature::from_bytes(&sig_array);

    let verifying_key = VerifyingKey::from_bytes(public_key_bytes)
        .map_err(|_| AppError::Internal("Invalid tenant public key".to_string()))?;

    verifying_key
        .verify(encoded_payload.as_bytes(), &sig)
        .map_err(|_| AppError::Unauthorized("QR signature verification failed".to_string()))?;

    let raw_json = URL_SAFE_NO_PAD
        .decode(encoded_payload)
        .map_err(|_| AppError::Validation("Malformed QR payload encoding".to_string()))?;
    let payload: TicketQrPayload = serde_json::from_slice(&raw_json)
        .map_err(|_| AppError::Validation("Malformed QR payload JSON".to_string()))?;

    if payload.exp_unix < now_unix {
        return Err(AppError::Unauthorized("Ticket QR has expired".to_string()));
    }

    Ok(payload)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ed25519_offline_qr_roundtrip_and_tamper_detection() {
        let (pub_key, priv_key) = generate_tenant_keypair();
        let now = Utc::now().timestamp();
        let payload = TicketQrPayload {
            ticket_id: Uuid::new_v4(),
            tenant_id: Uuid::new_v4(),
            trip_id: Uuid::new_v4(),
            seat_number: "12A".to_string(),
            from_stop_seq: 1,
            to_stop_seq: 3,
            exp_unix: now + 3600,
        };

        let (encoded, sig) = sign_qr_payload(&payload, &priv_key).expect("sign works");
        let verified = verify_qr_payload(&encoded, &sig, &pub_key, now).expect("verify works");
        assert_eq!(verified, payload);

        // Tampered payload must fail
        let tampered = format!("{encoded}x");
        assert!(verify_qr_payload(&tampered, &sig, &pub_key, now).is_err());

        // Expired payload must fail
        assert!(verify_qr_payload(&encoded, &sig, &pub_key, now + 7200).is_err());
    }

    #[test]
    fn jwt_and_password_roundtrip() {
        let hash = hash_password("super-secret-123").expect("hash works");
        assert!(verify_password("super-secret-123", &hash).expect("verify works"));
        assert!(!verify_password("wrong-pass", &hash).expect("verify works"));

        let user_id = Uuid::new_v4();
        let tenant_id = Uuid::new_v4();
        let token = issue_jwt(
            user_id,
            tenant_id,
            Role::Dispatcher,
            "my-test-secret-key-at-least-32-bytes",
            "just-traveling",
            24,
        )
        .expect("issue jwt");
        let claims = verify_jwt(
            &token,
            "my-test-secret-key-at-least-32-bytes",
            "just-traveling",
        )
        .expect("verify jwt");
        assert_eq!(claims.sub, user_id);
        assert_eq!(claims.tenant_id, tenant_id);
        assert_eq!(claims.role, Role::Dispatcher);
    }
}
