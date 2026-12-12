use chrono::{DateTime, Utc};
use jt_core::{AppError, AppResult};
use jt_db::begin_tenant_tx;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertPromoCodeRequest {
    pub code: String,
    pub description: Option<String>,
    pub discount_type: String, // PERCENT, FIXED_MINOR
    pub discount_value: i64,
    pub max_discount_minor: Option<i64>,
    pub min_order_minor: Option<i64>,
    pub max_uses: Option<i32>,
    pub valid_from: Option<DateTime<Utc>>,
    pub valid_until: Option<DateTime<Utc>>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct PromoCodeDto {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub code: String,
    pub description: Option<String>,
    pub discount_type: String,
    pub discount_value: i64,
    pub max_discount_minor: Option<i64>,
    pub min_order_minor: i64,
    pub max_uses: Option<i32>,
    pub used_count: i32,
    pub valid_from: Option<DateTime<Utc>>,
    pub valid_until: Option<DateTime<Utc>>,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
}

fn normalize_promo_inputs(req: &UpsertPromoCodeRequest) -> AppResult<(String, String)> {
    let code = req.code.trim().to_uppercase();
    if code.is_empty()
        || code.len() > 32
        || !code
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(AppError::Validation(
            "Promo code must be 1-32 alphanumeric, underscore, or hyphen characters".to_string(),
        ));
    }

    let discount_type = req.discount_type.trim().to_uppercase();
    match discount_type.as_str() {
        "PERCENT" => {
            if !(1..=100).contains(&req.discount_value) {
                return Err(AppError::Validation(
                    "PERCENT discount_value must be between 1 and 100".to_string(),
                ));
            }
        }
        "FIXED_MINOR" => {
            if req.discount_value <= 0 {
                return Err(AppError::Validation(
                    "FIXED_MINOR discount_value must be positive".to_string(),
                ));
            }
        }
        _ => {
            return Err(AppError::Validation(
                "discount_type must be PERCENT or FIXED_MINOR".to_string(),
            ));
        }
    }

    if let Some(max_disc) = req.max_discount_minor {
        if max_disc < 0 {
            return Err(AppError::Validation(
                "max_discount_minor cannot be negative".to_string(),
            ));
        }
    }
    if req.min_order_minor.unwrap_or(0) < 0 {
        return Err(AppError::Validation(
            "min_order_minor cannot be negative".to_string(),
        ));
    }
    if let Some(max_uses) = req.max_uses {
        if max_uses <= 0 {
            return Err(AppError::Validation(
                "max_uses must be positive".to_string(),
            ));
        }
    }
    if let (Some(from), Some(until)) = (req.valid_from, req.valid_until) {
        if until <= from {
            return Err(AppError::Validation(
                "valid_until must be after valid_from".to_string(),
            ));
        }
    }

    Ok((code, discount_type))
}

/// Creates a promotional discount code for the operator's passengers.
pub async fn create_promo_code(
    pool: &PgPool,
    tenant_id: Uuid,
    req: UpsertPromoCodeRequest,
) -> AppResult<PromoCodeDto> {
    let (code, discount_type) = normalize_promo_inputs(&req)?;
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    let dto: PromoCodeDto = sqlx::query_as(
        r#"
        INSERT INTO promo_codes (
            tenant_id, code, description, discount_type, discount_value,
            max_discount_minor, min_order_minor, max_uses, valid_from, valid_until, is_active
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
        RETURNING id, tenant_id, code, description, discount_type, discount_value,
                  max_discount_minor, min_order_minor, max_uses, used_count,
                  valid_from, valid_until, is_active, created_at
        "#,
    )
    .bind(tenant_id)
    .bind(&code)
    .bind(&req.description)
    .bind(&discount_type)
    .bind(req.discount_value)
    .bind(req.max_discount_minor)
    .bind(req.min_order_minor.unwrap_or(0))
    .bind(req.max_uses)
    .bind(req.valid_from)
    .bind(req.valid_until)
    .bind(req.is_active.unwrap_or(true))
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(dto)
}

/// Lists all promo codes configured for the operator.
pub async fn list_promo_codes(pool: &PgPool, tenant_id: Uuid) -> AppResult<Vec<PromoCodeDto>> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let rows: Vec<PromoCodeDto> = sqlx::query_as(
        r#"
        SELECT id, tenant_id, code, description, discount_type, discount_value,
               max_discount_minor, min_order_minor, max_uses, used_count,
               valid_from, valid_until, is_active, created_at
        FROM promo_codes
        ORDER BY created_at DESC
        "#,
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(rows)
}

/// Updates an existing operator promo code.
pub async fn update_promo_code(
    pool: &PgPool,
    tenant_id: Uuid,
    promo_id: Uuid,
    req: UpsertPromoCodeRequest,
) -> AppResult<PromoCodeDto> {
    let (code, discount_type) = normalize_promo_inputs(&req)?;
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    let dto: PromoCodeDto = sqlx::query_as(
        r#"
        UPDATE promo_codes
        SET code = $2,
            description = $3,
            discount_type = $4,
            discount_value = $5,
            max_discount_minor = $6,
            min_order_minor = $7,
            max_uses = $8,
            valid_from = $9,
            valid_until = $10,
            is_active = COALESCE($11, is_active)
        WHERE id = $1
        RETURNING id, tenant_id, code, description, discount_type, discount_value,
                  max_discount_minor, min_order_minor, max_uses, used_count,
                  valid_from, valid_until, is_active, created_at
        "#,
    )
    .bind(promo_id)
    .bind(&code)
    .bind(&req.description)
    .bind(&discount_type)
    .bind(req.discount_value)
    .bind(req.max_discount_minor)
    .bind(req.min_order_minor.unwrap_or(0))
    .bind(req.max_uses)
    .bind(req.valid_from)
    .bind(req.valid_until)
    .bind(req.is_active)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Promo code not found".to_string()))?;

    tx.commit().await?;
    Ok(dto)
}

/// Deletes an operator promo code (existing bookings retain audit snapshot via ON DELETE SET NULL).
pub async fn delete_promo_code(
    pool: &PgPool,
    tenant_id: Uuid,
    promo_id: Uuid,
) -> AppResult<()> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let res = sqlx::query("DELETE FROM promo_codes WHERE id = $1")
        .bind(promo_id)
        .execute(&mut *tx)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound("Promo code not found".to_string()));
    }
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn promo_validation_enforces_code_and_ranges() {
        let valid = UpsertPromoCodeRequest {
            code: " launch10 ".into(),
            description: None,
            discount_type: "percent".into(),
            discount_value: 15,
            max_discount_minor: Some(5000),
            min_order_minor: Some(1000),
            max_uses: Some(100),
            valid_from: None,
            valid_until: None,
            is_active: Some(true),
        };
        assert_eq!(
            normalize_promo_inputs(&valid).unwrap(),
            ("LAUNCH10".to_string(), "PERCENT".to_string())
        );

        let bad_percent = UpsertPromoCodeRequest {
            discount_value: 120,
            ..valid
        };
        assert!(normalize_promo_inputs(&bad_percent).is_err());

        let bad_code = UpsertPromoCodeRequest {
            code: "bad code!".into(),
            description: None,
            discount_type: "FIXED_MINOR".into(),
            discount_value: 500,
            max_discount_minor: None,
            min_order_minor: None,
            max_uses: None,
            valid_from: None,
            valid_until: None,
            is_active: None,
        };
        assert!(normalize_promo_inputs(&bad_code).is_err());
    }
}
