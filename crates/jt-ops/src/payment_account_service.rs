use chrono::{DateTime, Utc};
use jt_core::{AppError, AppResult};
use jt_db::begin_tenant_tx;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};
use utoipa::ToSchema;
use uuid::Uuid;

const PROVIDER: &str = "PAYSTACK";

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct TenantPaymentAccountDto {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub provider: String,
    pub status: String,
    pub paystack_subaccount_code: Option<String>,
    pub currency: String,
    pub connected_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateTenantPaymentAccountRequest {
    /// NOT_CONNECTED, PENDING_VERIFICATION, CONNECTED, or SUSPENDED.
    pub status: String,
    /// Set this after creating the tenant's Paystack subaccount externally.
    pub paystack_subaccount_code: Option<String>,
    /// ISO currency code, for example GHS or NGN.
    pub currency: String,
}

fn normalize_currency(currency: &str) -> AppResult<String> {
    let normalized = currency.trim().to_uppercase();
    if normalized.len() != 3 || !normalized.chars().all(|c| c.is_ascii_uppercase()) {
        return Err(AppError::Validation(
            "currency must be a three-letter ISO currency code".to_string(),
        ));
    }
    Ok(normalized)
}

fn normalize_status(status: &str) -> AppResult<String> {
    let normalized = status.trim().to_uppercase();
    if !matches!(
        normalized.as_str(),
        "NOT_CONNECTED" | "PENDING_VERIFICATION" | "CONNECTED" | "SUSPENDED"
    ) {
        return Err(AppError::Validation(
            "status must be NOT_CONNECTED, PENDING_VERIFICATION, CONNECTED, or SUSPENDED"
                .to_string(),
        ));
    }
    Ok(normalized)
}

pub async fn get_tenant_payment_account(
    pool: &PgPool,
    tenant_id: Uuid,
) -> AppResult<TenantPaymentAccountDto> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let account = sqlx::query_as::<_, TenantPaymentAccountDto>(
        r#"
        SELECT id, tenant_id, provider, status, paystack_subaccount_code,
               currency, connected_at, created_at, updated_at
        FROM tenant_payment_accounts
        WHERE tenant_id = $1 AND provider = $2
        "#,
    )
    .bind(tenant_id)
    .bind(PROVIDER)
    .fetch_optional(&mut *tx)
    .await?;

    let account = match account {
        Some(account) => account,
        None => {
            let currency: String = sqlx::query_scalar(
                "SELECT currency FROM tenant_configs WHERE tenant_id = $1",
            )
            .bind(tenant_id)
            .fetch_one(&mut *tx)
            .await?;

            sqlx::query_as::<_, TenantPaymentAccountDto>(
                r#"
                INSERT INTO tenant_payment_accounts (tenant_id, provider, currency)
                VALUES ($1, $2, $3)
                RETURNING id, tenant_id, provider, status, paystack_subaccount_code,
                          currency, connected_at, created_at, updated_at
                "#,
            )
            .bind(tenant_id)
            .bind(PROVIDER)
            .bind(currency)
            .fetch_one(&mut *tx)
            .await?
        }
    };

    tx.commit().await?;
    Ok(account)
}

pub async fn update_tenant_payment_account(
    pool: &PgPool,
    tenant_id: Uuid,
    req: UpdateTenantPaymentAccountRequest,
) -> AppResult<TenantPaymentAccountDto> {
    let status = normalize_status(&req.status)?;
    let currency = normalize_currency(&req.currency)?;
    let requested_subaccount = req
        .paystack_subaccount_code
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);

    let subaccount = if status == "CONNECTED" {
        requested_subaccount
    } else {
        None
    };

    if status == "CONNECTED" {
        let code = subaccount.as_deref().ok_or_else(|| {
            AppError::Validation(
                "paystack_subaccount_code is required when status is CONNECTED".to_string(),
            )
        })?;
        if !code.starts_with("ACCT_") {
            return Err(AppError::Validation(
                "paystack_subaccount_code must start with ACCT_".to_string(),
            ));
        }
    }

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let account = sqlx::query_as::<_, TenantPaymentAccountDto>(
        r#"
        INSERT INTO tenant_payment_accounts (
            tenant_id, provider, status, paystack_subaccount_code,
            currency, connected_at, updated_at
        )
        VALUES ($1, $2, $3, $4, $5,
                CASE WHEN $3 = 'CONNECTED' THEN NOW() ELSE NULL END,
                NOW())
        ON CONFLICT (tenant_id, provider) DO UPDATE SET
            status = EXCLUDED.status,
            paystack_subaccount_code = EXCLUDED.paystack_subaccount_code,
            currency = EXCLUDED.currency,
            connected_at = CASE
                WHEN EXCLUDED.status = 'CONNECTED' THEN COALESCE(
                    tenant_payment_accounts.connected_at, NOW()
                )
                ELSE NULL
            END,
            updated_at = NOW()
        RETURNING id, tenant_id, provider, status, paystack_subaccount_code,
                  currency, connected_at, created_at, updated_at
        "#,
    )
    .bind(tenant_id)
    .bind(PROVIDER)
    .bind(&status)
    .bind(subaccount)
    .bind(currency)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(account)
}

#[cfg(test)]
mod tests {
    use super::{normalize_currency, normalize_status};

    #[test]
    fn validates_payment_account_inputs() {
        assert_eq!(normalize_currency("ghs").unwrap(), "GHS");
        assert!(normalize_currency("GHC").is_ok());
        assert!(normalize_currency("GHS1").is_err());
        assert_eq!(normalize_status("connected").unwrap(), "CONNECTED");
        assert!(normalize_status("READY").is_err());
    }
}
