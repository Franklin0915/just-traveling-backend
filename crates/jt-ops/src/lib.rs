pub mod admin_service;
pub mod auth_service;
pub mod payment_account_service;
pub mod promo_service;
pub mod ticketing_service;

pub use admin_service::{
    admin_delete_tenant, admin_delete_user, admin_get_tenant_detail, admin_list_tenants,
    admin_list_users, admin_update_tenant_status, admin_update_tenant_verification,
    admin_update_user, get_platform_overview, AdminTenantDetailDto, AdminTenantDto,
    AdminTenantListQuery, AdminTenantMemberDto, AdminUpdateUserRequest, AdminUserDto,
    AdminUserListQuery, DeleteTenantRequest, DeleteTenantResponse, PlatformOverviewDto,
    UpdateTenantStatusRequest, UpdateTenantVerificationRequest,
};
pub use auth_service::{
    change_password, confirm_email_verification, confirm_phone_verification, delete_my_account,
    ensure_super_admin, forgot_password, get_my_profile, login_account, logout_session,
    refresh_session, register_account, request_email_verification, request_phone_verification,
    reset_password, update_my_profile, AuthRuntimeConfig, ChangePasswordRequest,
    ConfirmOtpRequest, DeleteAccountRequest, DeleteAccountResponse, ForgotPasswordRequest,
    LoginRequest, LoginResponse, LogoutRequest, LogoutResponse, MembershipSummaryDto,
    RefreshTokenRequest, RegisterRequest, RegisterResponse, RequestPhoneVerifyRequest,
    ResetPasswordRequest, StatusFlagResponse, UpdateProfileRequest, UserProfileResponse,
    VerificationDispatchResponse,
};
pub use promo_service::{
    create_promo_code, delete_promo_code, list_promo_codes, update_promo_code, PromoCodeDto,
    UpsertPromoCodeRequest,
};
pub use payment_account_service::{
    get_tenant_payment_account, update_tenant_payment_account, TenantPaymentAccountDto,
    UpdateTenantPaymentAccountRequest,
};
pub use ticketing_service::{
    cancel_ops_booking, create_ticket_template, create_ticket_type, delete_ticket_template,
    delete_ticket_type, get_ops_booking_detail, get_ticket_template, list_ops_bookings,
    list_ops_tickets, list_ticket_templates, list_ticket_types, preview_ticket_template,
    render_ops_ticket, update_ops_ticket, update_ticket_template, update_ticket_type,
    CustomTicketField, OpsBookingDetailDto, OpsBookingSummaryDto, OpsTicketSummaryDto,
    PreviewTicketTemplateRequest, RenderedTicketDto, TicketDisplayOptions, TicketTemplateDto,
    TicketTypeDto, UpdateOpsTicketRequest, UpsertTicketTemplateRequest, UpsertTicketTypeRequest,
};

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveTime, Utc};
use jt_core::{generate_tenant_keypair, hash_password, AppError, AppResult, Role};
use jt_db::begin_tenant_tx;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool, Postgres, Transaction};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Deserialize, ToSchema)]
pub struct OnboardTenantRequest {
    pub slug: String,
    pub company_name: String,
    pub owner_email: String,
    pub owner_name: String,
    pub owner_password: String,
    pub currency: Option<String>,
    pub timezone: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OnboardTenantResponse {
    pub tenant_id: Uuid,
    pub owner_user_id: Uuid,
    pub slug: String,
    pub public_key_ed25519_hex: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateTenantConfigRequest {
    pub currency: Option<String>,
    pub timezone: Option<String>,
    pub seat_hold_secs: Option<i32>,
    pub max_seats_per_order: Option<i32>,
    pub max_speed_kmh: Option<i32>,
    pub branding: Option<serde_json::Value>,
    pub refund_policy: Option<serde_json::Value>,
    pub pricing_rules: Option<serde_json::Value>,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct TenantConfigDto {
    pub tenant_id: Uuid,
    pub currency: String,
    pub timezone: String,
    pub seat_hold_secs: i32,
    pub max_seats_per_order: i32,
    pub max_speed_kmh: i32,
    pub branding: serde_json::Value,
    pub refund_policy: serde_json::Value,
    pub pricing_rules: serde_json::Value,
}

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
pub struct GridCellDto {
    pub deck: i16,
    pub row_idx: i16,
    pub col_idx: i16,
    pub cell_type: String, // SEAT, AISLE, DRIVER, DOOR, RESTROOM, STAIRS, EMPTY
    pub seat_number: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct SeatDefinitionInput {
    pub seat_number: String,
    pub deck: Option<i16>,
    pub row_idx: i16,
    pub col_idx: i16,
    pub seat_position: String, // WINDOW, AISLE, MIDDLE, SINGLE
    pub seat_tier: Option<String>,
    pub price_multiplier: Option<f64>,
    pub is_bookable: Option<bool>,
    pub gender_restriction: Option<String>, // NONE, FEMALE_ONLY, MALE_ONLY
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateSeatLayoutRequest {
    pub name: String,
    pub layout_type: Option<String>, // 2+2, 2+1, 1+2, 1+1, 2+3, CUSTOM
    pub bus_class: Option<String>,   // NORMAL, EXECUTIVE, VIP, SLEEPER, DOUBLE_DECKER, MINI_BUS
    pub aisle_col: Option<i32>,
    pub rows_count: i32,
    pub cols_count: i32,
    pub decks_count: Option<i32>,
    pub layout_meta: Option<serde_json::Value>,
    pub grid_cells: Option<Vec<GridCellDto>>,
    pub seats: Vec<SeatDefinitionInput>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateSeatLayoutRequest {
    pub name: Option<String>,
    pub layout_type: Option<String>,
    pub bus_class: Option<String>,
    pub aisle_col: Option<i32>,
    pub rows_count: Option<i32>,
    pub cols_count: Option<i32>,
    pub decks_count: Option<i32>,
    pub layout_meta: Option<serde_json::Value>,
    pub grid_cells: Option<Vec<GridCellDto>>,
    pub seats: Option<Vec<SeatDefinitionInput>>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct GenerateSeatLayoutPresetRequest {
    pub name: String,
    pub preset: String, // "2+1" (Executive), "2+2" (Normal), "1+2", "1+1", "2+3"
    pub bus_class: Option<String>,
    pub passenger_rows: i32,
    pub decks_count: Option<i32>,
    pub include_driver_row: Option<bool>,
    pub include_rear_restroom: Option<bool>,
    pub rear_full_row: Option<bool>,
    pub vip_front_rows: Option<i32>,
    pub vip_seat_tier: Option<String>, // VIP, EXTRA_LEGROOM
    pub vip_price_multiplier: Option<f64>,
    pub window_price_multiplier: Option<f64>,
    pub seat_numbering: Option<String>, // ROW_COL (default: 1A, 1B...) or SEQUENTIAL (1, 2, 3...)
    pub layout_meta: Option<serde_json::Value>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SeatLayoutCreated {
    pub layout_id: Uuid,
    pub layout_type: String,
    pub bus_class: String,
    pub seats_created: usize,
    pub bookable_seats: usize,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SeatLayoutSummaryDto {
    pub id: Uuid,
    pub name: String,
    pub layout_type: String,
    pub bus_class: String,
    pub aisle_col: Option<i32>,
    pub rows_count: i32,
    pub cols_count: i32,
    pub decks_count: i32,
    pub layout_meta: serde_json::Value,
    pub seats_count: i64,
    pub bookable_seats_count: i64,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SeatDto {
    pub id: Uuid,
    pub seat_number: String,
    pub deck: i16,
    pub row_idx: i16,
    pub col_idx: i16,
    pub seat_position: String,
    pub seat_tier: String,
    pub price_multiplier: f64,
    pub is_bookable: bool,
    pub gender_restriction: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SeatLayoutDetailDto {
    pub id: Uuid,
    pub name: String,
    pub layout_type: String,
    pub bus_class: String,
    pub aisle_col: Option<i32>,
    pub rows_count: i32,
    pub cols_count: i32,
    pub decks_count: i32,
    pub layout_meta: serde_json::Value,
    pub grid_cells: serde_json::Value,
    pub seats: Vec<SeatDto>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateBusRequest {
    pub layout_id: Uuid,
    pub plate_number: String,
    pub fleet_code: Option<String>,
    pub model: Option<String>,
    pub bus_class: Option<String>, // NORMAL, EXECUTIVE, VIP, SLEEPER, DOUBLE_DECKER, MINI_BUS
    pub class_fare_multiplier: Option<f64>,
    pub amenities: Vec<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateBusRequest {
    pub layout_id: Option<Uuid>,
    pub plate_number: Option<String>,
    pub fleet_code: Option<String>,
    pub model: Option<String>,
    pub bus_class: Option<String>,
    pub class_fare_multiplier: Option<f64>,
    pub amenities: Option<Vec<String>>,
    pub status: Option<String>,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct BusDto {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub layout_id: Uuid,
    pub layout_name: String,
    pub layout_type: String,
    pub plate_number: String,
    pub fleet_code: Option<String>,
    pub model: Option<String>,
    pub bus_class: String,
    pub class_fare_multiplier: f64,
    pub seat_capacity: i32,
    pub amenities: Vec<String>,
    pub status: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RouteBusAssignmentInput {
    pub bus_id: Uuid,
    pub is_preferred: Option<bool>,
    pub fare_multiplier_override: Option<f64>,
    pub notes: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SetRouteBusesRequest {
    pub assignments: Vec<RouteBusAssignmentInput>,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct RouteBusAssignmentDto {
    pub id: Uuid,
    pub route_id: Uuid,
    pub bus_id: Uuid,
    pub plate_number: String,
    pub fleet_code: Option<String>,
    pub model: Option<String>,
    pub bus_class: String,
    pub layout_id: Uuid,
    pub layout_name: String,
    pub layout_type: String,
    pub seat_capacity: i32,
    pub class_fare_multiplier: f64,
    pub fare_multiplier_override: Option<f64>,
    pub is_preferred: bool,
    pub status: String,
    pub notes: Option<String>,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct EligibleBusDto {
    pub bus_id: Uuid,
    pub plate_number: String,
    pub fleet_code: Option<String>,
    pub model: Option<String>,
    pub bus_class: String,
    pub layout_id: Uuid,
    pub layout_name: String,
    pub layout_type: String,
    pub seat_capacity: i32,
    pub effective_fare_multiplier: f64,
    pub amenities: Vec<String>,
    pub assigned_to_route: bool,
    pub is_preferred: bool,
    pub has_schedule_conflict: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateStopRequest {
    pub name: String,
    pub city: String,
    pub address: Option<String>,
    pub lat: f64,
    pub lon: f64,
    pub geofence_radius_m: Option<i32>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateStopRequest {
    pub name: Option<String>,
    pub city: Option<String>,
    pub address: Option<String>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub geofence_radius_m: Option<i32>,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct StopDto {
    pub id: Uuid,
    pub name: String,
    pub city: String,
    pub address: Option<String>,
    pub lat: f64,
    pub lon: f64,
    pub geofence_radius_m: i32,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RouteStopInput {
    pub stop_id: Uuid,
    pub stop_sequence: i32,
    pub distance_from_start_km: f64,
    pub offset_minutes: i32,
    pub dwell_minutes: Option<i32>,
    pub fare_from_start_minor: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateRouteRequest {
    pub code: String,
    pub name: String,
    pub total_distance_km: f64,
    pub base_fare_minor: i64,
    pub stops: Vec<RouteStopInput>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateRouteRequest {
    pub code: Option<String>,
    pub name: Option<String>,
    pub total_distance_km: Option<f64>,
    pub base_fare_minor: Option<i64>,
    pub stops: Option<Vec<RouteStopInput>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RouteCreated {
    pub route_id: Uuid,
    pub stops_count: usize,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct RouteStopDto {
    pub id: Uuid,
    pub stop_id: Uuid,
    pub stop_name: String,
    pub city: String,
    pub lat: f64,
    pub lon: f64,
    pub stop_sequence: i32,
    pub distance_from_start_km: f64,
    pub offset_minutes: i32,
    pub dwell_minutes: i32,
    pub fare_from_start_minor: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RouteDto {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub code: String,
    pub name: String,
    pub total_distance_km: f64,
    pub base_fare_minor: i64,
    pub stops: Vec<RouteStopDto>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateTripRequest {
    pub route_id: Uuid,
    pub bus_id: Uuid,
    pub driver_id: Option<Uuid>,
    pub co_driver_id: Option<Uuid>,
    pub conductor_id: Option<Uuid>,
    pub departure_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateTripStatusRequest {
    pub status: String,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct TripDto {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub route_id: Uuid,
    pub route_code: String,
    pub route_name: String,
    pub bus_id: Uuid,
    pub bus_plate: String,
    pub bus_class: String,
    pub layout_type: String,
    pub seat_capacity: i32,
    pub driver_id: Option<Uuid>,
    pub co_driver_id: Option<Uuid>,
    pub conductor_id: Option<Uuid>,
    pub departure_at: DateTime<Utc>,
    pub status: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TripCreated {
    pub trip_id: Uuid,
    pub segments_count: usize,
    pub inventory_rows_created: usize,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AssignTripCrewRequest {
    pub driver_id: Option<Uuid>,
    pub co_driver_id: Option<Uuid>,
    pub conductor_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AssignTripBusRequest {
    pub bus_id: Uuid,
    pub remap_seats_by_number: Option<bool>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AssignTripBusResponse {
    pub trip: TripDto,
    pub layout_changed: bool,
    pub remapped_tickets: usize,
    pub inventory_rows_count: usize,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateStaffRequest {
    pub email: String,
    pub full_name: String,
    pub phone: Option<String>,
    pub password: String,
    pub role: Role,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateStaffRequest {
    pub full_name: Option<String>,
    pub phone: Option<String>,
    pub role: Option<Role>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct StaffMemberDto {
    pub user_id: Uuid,
    pub email: String,
    pub full_name: String,
    pub phone: Option<String>,
    pub role: Role,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateScheduleRequest {
    pub route_id: Uuid,
    pub bus_id: Uuid,
    pub driver_id: Option<Uuid>,
    pub co_driver_id: Option<Uuid>,
    pub conductor_id: Option<Uuid>,
    pub name: String,
    pub days_of_week: Vec<i16>,
    pub departure_time: NaiveTime,
    pub effective_from: NaiveDate,
    pub effective_until: NaiveDate,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateScheduleRequest {
    pub route_id: Option<Uuid>,
    pub bus_id: Option<Uuid>,
    pub driver_id: Option<Uuid>,
    pub co_driver_id: Option<Uuid>,
    pub conductor_id: Option<Uuid>,
    pub name: Option<String>,
    pub days_of_week: Option<Vec<i16>>,
    pub departure_time: Option<NaiveTime>,
    pub effective_from: Option<NaiveDate>,
    pub effective_until: Option<NaiveDate>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ScheduleDto {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub route_id: Uuid,
    pub route_code: String,
    pub route_name: String,
    pub bus_id: Uuid,
    pub bus_plate: String,
    pub bus_class: String,
    pub layout_type: String,
    pub seat_capacity: i32,
    pub driver_id: Option<Uuid>,
    pub co_driver_id: Option<Uuid>,
    pub conductor_id: Option<Uuid>,
    pub name: String,
    pub days_of_week: Vec<i16>,
    pub departure_time: NaiveTime,
    pub effective_from: NaiveDate,
    pub effective_until: NaiveDate,
    pub is_active: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct GenerateTripsRequest {
    pub from_date: NaiveDate,
    pub to_date: NaiveDate,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GenerateTripsResponse {
    pub schedule_id: Uuid,
    pub trips_created: usize,
    pub skipped_existing: usize,
    pub trip_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SeatBlockRequest {
    pub seat_ids: Vec<Uuid>,
    pub from_stop_seq: i32,
    pub to_stop_seq: i32,
    pub reason: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SeatBlockResponse {
    pub trip_id: Uuid,
    pub seats_affected: usize,
    pub segments_updated: usize,
}

pub async fn onboard_tenant(
    pool: &PgPool,
    req: OnboardTenantRequest,
) -> AppResult<OnboardTenantResponse> {
    if req.slug.trim().is_empty() || req.company_name.trim().is_empty() {
        return Err(AppError::Validation("slug and company_name are required".to_string()));
    }

    let (pub_key, priv_key) = generate_tenant_keypair();
    let password_hash = hash_password(&req.owner_password)?;
    let currency = req.currency.unwrap_or_else(|| "USD".to_string());
    let timezone = req.timezone.unwrap_or_else(|| "UTC".to_string());

    let mut tx = pool.begin().await?;

    let tenant_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO tenants (slug, name, public_key_ed25519, private_key_enc)
        VALUES ($1, $2, $3, $4)
        RETURNING id
        "#,
    )
    .bind(req.slug.trim().to_lowercase())
    .bind(req.company_name.trim())
    .bind(pub_key.as_slice())
    .bind(priv_key.as_slice()) // TODO: wrap with AES-GCM KMS envelope encryption before production
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(tenant_id.to_string())
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        r#"
        INSERT INTO tenant_configs (tenant_id, currency, timezone)
        VALUES ($1, $2, $3)
        "#,
    )
    .bind(tenant_id)
    .bind(&currency)
    .bind(&timezone)
    .execute(&mut *tx)
    .await?;

    let owner_user_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO users (email, full_name, password_hash)
        VALUES ($1, $2, $3)
        RETURNING id
        "#,
    )
    .bind(req.owner_email.trim().to_lowercase())
    .bind(req.owner_name.trim())
    .bind(password_hash)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO tenant_memberships (tenant_id, user_id, role)
        VALUES ($1, $2, $3)
        "#,
    )
    .bind(tenant_id)
    .bind(owner_user_id)
    .bind(Role::TenantOwner.as_db_str())
    .execute(&mut *tx)
    .await?;

    // Seed a default customizable company ticket template and standard adult ticket type
    let slug_prefix: String = req
        .slug
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(4)
        .collect::<String>()
        .to_uppercase();
    let pnr_prefix = if slug_prefix.is_empty() {
        "JT".to_string()
    } else {
        slug_prefix
    };

    sqlx::query(
        r#"
        INSERT INTO ticket_templates (
            tenant_id, name, description, layout_style, is_default,
            ticket_prefix, pnr_prefix, company_display_name,
            header_text, boarding_instructions, luggage_policy, footer_text
        )
        VALUES ($1, $2, $3, 'MODERN_CARD', TRUE, 'TK', $4, $5, $6, $7, $8, $9)
        "#,
    )
    .bind(tenant_id)
    .bind("Default Company E-Ticket")
    .bind("Default customizable ticket template created during onboarding")
    .bind(&pnr_prefix)
    .bind(req.company_name.trim())
    .bind("INTERCITY BOARDING PASS")
    .bind("Please arrive at the terminal 30 minutes before departure with a valid ID.")
    .bind("1 carry-on + 1 checked bag (up to 20 kg) included.")
    .bind(format!("Issued by {}", req.company_name.trim()))
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO ticket_types (tenant_id, code, name, description, fare_multiplier, luggage_allowance_kg)
        VALUES ($1, 'ADULT', 'Standard Adult', 'Standard adult passenger fare', 1.00, 20)
        "#,
    )
    .bind(tenant_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(OnboardTenantResponse {
        tenant_id,
        owner_user_id,
        slug: req.slug.trim().to_lowercase(),
        public_key_ed25519_hex: pub_key.iter().map(|b| format!("{b:02x}")).collect(),
    })
}

pub async fn get_tenant_config(pool: &PgPool, tenant_id: Uuid) -> AppResult<TenantConfigDto> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let cfg: TenantConfigDto = sqlx::query_as(
        r#"
        SELECT tenant_id, currency, timezone, seat_hold_secs, max_seats_per_order,
               max_speed_kmh, branding, refund_policy, pricing_rules
        FROM tenant_configs
        WHERE tenant_id = $1
        "#,
    )
    .bind(tenant_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Tenant config not found".to_string()))?;

    tx.commit().await?;
    Ok(cfg)
}

pub async fn update_tenant_config(
    pool: &PgPool,
    tenant_id: Uuid,
    req: UpdateTenantConfigRequest,
) -> AppResult<TenantConfigDto> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    let updated: TenantConfigDto = sqlx::query_as(
        r#"
        UPDATE tenant_configs
        SET currency = COALESCE($2, currency),
            timezone = COALESCE($3, timezone),
            seat_hold_secs = COALESCE($4, seat_hold_secs),
            max_seats_per_order = COALESCE($5, max_seats_per_order),
            max_speed_kmh = COALESCE($6, max_speed_kmh),
            branding = COALESCE($7, branding),
            refund_policy = COALESCE($8, refund_policy),
            pricing_rules = COALESCE($9, pricing_rules),
            updated_at = NOW()
        WHERE tenant_id = $1
        RETURNING tenant_id, currency, timezone, seat_hold_secs, max_seats_per_order,
                  max_speed_kmh, branding, refund_policy, pricing_rules
        "#,
    )
    .bind(tenant_id)
    .bind(req.currency)
    .bind(req.timezone)
    .bind(req.seat_hold_secs)
    .bind(req.max_seats_per_order)
    .bind(req.max_speed_kmh)
    .bind(req.branding)
    .bind(req.refund_policy)
    .bind(req.pricing_rules)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(updated)
}

pub(crate) fn normalize_bus_class(raw: &str) -> AppResult<String> {
    let up = raw.trim().to_uppercase();
    if matches!(
        up.as_str(),
        "NORMAL" | "EXECUTIVE" | "VIP" | "SLEEPER" | "DOUBLE_DECKER" | "MINI_BUS"
    ) {
        Ok(up)
    } else {
        Err(AppError::Validation(
            "bus_class must be one of NORMAL, EXECUTIVE, VIP, SLEEPER, DOUBLE_DECKER, MINI_BUS"
                .to_string(),
        ))
    }
}

pub(crate) fn normalize_layout_type(raw: &str) -> AppResult<String> {
    let up = raw.trim().to_uppercase();
    if matches!(
        up.as_str(),
        "2+2" | "2+1" | "1+2" | "1+1" | "2+3" | "CUSTOM"
    ) {
        Ok(up)
    } else {
        Err(AppError::Validation(
            "layout_type must be one of 2+2, 2+1, 1+2, 1+1, 2+3, CUSTOM".to_string(),
        ))
    }
}

fn normalize_gender_restriction(raw: Option<&str>) -> AppResult<String> {
    let up = raw.unwrap_or("NONE").trim().to_uppercase();
    if matches!(up.as_str(), "NONE" | "FEMALE_ONLY" | "MALE_ONLY") {
        Ok(up)
    } else {
        Err(AppError::Validation(
            "gender_restriction must be one of NONE, FEMALE_ONLY, MALE_ONLY".to_string(),
        ))
    }
}

fn synthesize_grid_cells(
    rows_count: i32,
    cols_count: i32,
    decks_count: i32,
    aisle_col: Option<i32>,
    seats: &[SeatDefinitionInput],
) -> Vec<GridCellDto> {
    let mut seat_map: HashMap<(i16, i16, i16), &str> = HashMap::new();
    for s in seats {
        seat_map.insert((s.deck.unwrap_or(1), s.row_idx, s.col_idx), &s.seat_number);
    }

    let mut cells = Vec::new();
    for deck in 1..=decks_count {
        let d = deck as i16;
        for r in 0..rows_count {
            let r_i16 = r as i16;
            for c in 0..cols_count {
                let c_i16 = c as i16;
                if let Some(&seat_no) = seat_map.get(&(d, r_i16, c_i16)) {
                    cells.push(GridCellDto {
                        deck: d,
                        row_idx: r_i16,
                        col_idx: c_i16,
                        cell_type: "SEAT".to_string(),
                        seat_number: Some(seat_no.to_string()),
                    });
                } else if aisle_col == Some(c) {
                    cells.push(GridCellDto {
                        deck: d,
                        row_idx: r_i16,
                        col_idx: c_i16,
                        cell_type: "AISLE".to_string(),
                        seat_number: None,
                    });
                } else {
                    cells.push(GridCellDto {
                        deck: d,
                        row_idx: r_i16,
                        col_idx: c_i16,
                        cell_type: "EMPTY".to_string(),
                        seat_number: None,
                    });
                }
            }
        }
    }
    cells
}

struct GeneratedPresetLayout {
    layout_type: String,
    bus_class: String,
    aisle_col: i32,
    rows_count: i32,
    cols_count: i32,
    decks_count: i32,
    grid_cells: Vec<GridCellDto>,
    seats: Vec<SeatDefinitionInput>,
}

fn build_preset_layout(req: &GenerateSeatLayoutPresetRequest) -> AppResult<GeneratedPresetLayout> {
    if req.name.trim().is_empty() {
        return Err(AppError::Validation("Layout name is required".to_string()));
    }
    if !(1..=30).contains(&req.passenger_rows) {
        return Err(AppError::Validation(
            "passenger_rows must be between 1 and 30".to_string(),
        ));
    }

    let layout_type = normalize_layout_type(&req.preset)?;
    let (left_cols, right_cols, default_bus_class) = match layout_type.as_str() {
        "2+1" => (2i32, 1i32, "EXECUTIVE"),
        "2+2" => (2i32, 2i32, "NORMAL"),
        "1+2" => (1i32, 2i32, "EXECUTIVE"),
        "1+1" => (1i32, 1i32, "SLEEPER"),
        "2+3" => (2i32, 3i32, "NORMAL"),
        _ => {
            return Err(AppError::Validation(
                "preset must be one of 2+1, 2+2, 1+2, 1+1, 2+3".to_string(),
            ));
        }
    };

    let decks_count = req.decks_count.unwrap_or(1);
    if !matches!(decks_count, 1 | 2) {
        return Err(AppError::Validation("decks_count must be 1 or 2".to_string()));
    }

    let bus_class = match &req.bus_class {
        Some(c) => normalize_bus_class(c)?,
        None => {
            if decks_count == 2 {
                "DOUBLE_DECKER".to_string()
            } else {
                default_bus_class.to_string()
            }
        }
    };

    let include_driver_row = req.include_driver_row.unwrap_or(true);
    let include_rear_restroom = req.include_rear_restroom.unwrap_or(false);
    let rear_full_row = req.rear_full_row.unwrap_or(false);
    let vip_front_rows = req.vip_front_rows.unwrap_or(0).max(0);
    let vip_tier = match req.vip_seat_tier.as_deref() {
        Some(t) => {
            let up = t.trim().to_uppercase();
            if !matches!(up.as_str(), "VIP" | "EXTRA_LEGROOM") {
                return Err(AppError::Validation(
                    "vip_seat_tier must be VIP or EXTRA_LEGROOM".to_string(),
                ));
            }
            up
        }
        None => "VIP".to_string(),
    };
    let vip_mult = req.vip_price_multiplier.unwrap_or(1.25);
    let window_mult = req.window_price_multiplier.unwrap_or(1.0);
    if !vip_mult.is_finite() || vip_mult <= 0.0 || !window_mult.is_finite() || window_mult <= 0.0 {
        return Err(AppError::Validation(
            "Price multipliers must be finite positive numbers".to_string(),
        ));
    }

    let sequential_numbering = req
        .seat_numbering
        .as_deref()
        .is_some_and(|s| s.trim().eq_ignore_ascii_case("SEQUENTIAL"));

    let aisle_col = left_cols;
    let cols_count = left_cols + 1 + right_cols;
    let start_row = i32::from(include_driver_row);
    let rows_count = start_row + req.passenger_rows + i32::from(include_rear_restroom);

    let mut seats = Vec::new();
    let mut grid_cells = Vec::new();
    let mut seq_counter = 1usize;

    for deck in 1..=decks_count {
        let deck_i16 = deck as i16;
        if include_driver_row {
            for c in 0..cols_count {
                let cell_type = if c == 0 {
                    if deck == 1 { "DRIVER" } else { "STAIRS" }
                } else if c == aisle_col {
                    "AISLE"
                } else if c == cols_count - 1 && deck == 1 {
                    "DOOR"
                } else {
                    "EMPTY"
                };
                grid_cells.push(GridCellDto {
                    deck: deck_i16,
                    row_idx: 0,
                    col_idx: c as i16,
                    cell_type: cell_type.to_string(),
                    seat_number: None,
                });
            }
        }

        for p_row in 0..req.passenger_rows {
            let r_idx = (start_row + p_row) as i16;
            let is_last_passenger_row = p_row == req.passenger_rows - 1;
            let fill_aisle_this_row = rear_full_row && is_last_passenger_row && !include_rear_restroom;
            let is_vip_row = p_row < vip_front_rows;
            let mut letter_idx = 0u8;

            for c in 0..cols_count {
                let c_idx = c as i16;
                if c == aisle_col && !fill_aisle_this_row {
                    grid_cells.push(GridCellDto {
                        deck: deck_i16,
                        row_idx: r_idx,
                        col_idx: c_idx,
                        cell_type: "AISLE".to_string(),
                        seat_number: None,
                    });
                    continue;
                }

                let seat_position = if c == aisle_col {
                    "MIDDLE"
                } else if c < aisle_col {
                    if left_cols == 1 {
                        "SINGLE"
                    } else if c == 0 {
                        "WINDOW"
                    } else if c == aisle_col - 1 {
                        "AISLE"
                    } else {
                        "MIDDLE"
                    }
                } else if right_cols == 1 {
                    "SINGLE"
                } else if c == cols_count - 1 {
                    "WINDOW"
                } else if c == aisle_col + 1 {
                    "AISLE"
                } else {
                    "MIDDLE"
                };

                let seat_number = if sequential_numbering {
                    let n = seq_counter;
                    seq_counter += 1;
                    if decks_count == 2 && deck == 2 {
                        format!("U{n}")
                    } else {
                        n.to_string()
                    }
                } else {
                    let col_letter = (b'A' + letter_idx) as char;
                    letter_idx += 1;
                    if decks_count == 2 && deck == 2 {
                        format!("U{}{}", p_row + 1, col_letter)
                    } else {
                        format!("{}{}", p_row + 1, col_letter)
                    }
                };

                let (seat_tier, price_multiplier) = if is_vip_row {
                    (vip_tier.clone(), vip_mult)
                } else if bus_class == "SLEEPER" {
                    ("SLEEPER".to_string(), 1.0)
                } else if matches!(seat_position, "WINDOW" | "SINGLE") && (window_mult - 1.0).abs() > f64::EPSILON {
                    ("STANDARD".to_string(), window_mult)
                } else {
                    ("STANDARD".to_string(), 1.0)
                };

                grid_cells.push(GridCellDto {
                    deck: deck_i16,
                    row_idx: r_idx,
                    col_idx: c_idx,
                    cell_type: "SEAT".to_string(),
                    seat_number: Some(seat_number.clone()),
                });

                seats.push(SeatDefinitionInput {
                    seat_number,
                    deck: Some(deck_i16),
                    row_idx: r_idx,
                    col_idx: c_idx,
                    seat_position: seat_position.to_string(),
                    seat_tier: Some(seat_tier),
                    price_multiplier: Some(price_multiplier),
                    is_bookable: Some(true),
                    gender_restriction: Some("NONE".to_string()),
                });
            }
        }

        if include_rear_restroom {
            let restroom_row = (start_row + req.passenger_rows) as i16;
            for c in 0..cols_count {
                let cell_type = if c == aisle_col {
                    "AISLE"
                } else if c > aisle_col {
                    "RESTROOM"
                } else {
                    "EMPTY"
                };
                grid_cells.push(GridCellDto {
                    deck: deck_i16,
                    row_idx: restroom_row,
                    col_idx: c as i16,
                    cell_type: cell_type.to_string(),
                    seat_number: None,
                });
            }
        }
    }

    Ok(GeneratedPresetLayout {
        layout_type,
        bus_class,
        aisle_col,
        rows_count,
        cols_count,
        decks_count,
        grid_cells,
        seats,
    })
}

async fn insert_layout_seats(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: Uuid,
    layout_id: Uuid,
    seats: &[SeatDefinitionInput],
) -> AppResult<usize> {
    let mut bookable_count = 0usize;
    for seat in seats {
        let mult = Decimal::try_from(seat.price_multiplier.unwrap_or(1.0))
            .map_err(|_| AppError::Validation("Invalid price_multiplier".to_string()))?;
        let gender = normalize_gender_restriction(seat.gender_restriction.as_deref())?;
        let is_bookable = seat.is_bookable.unwrap_or(true);
        if is_bookable {
            bookable_count += 1;
        }

        sqlx::query(
            r#"
            INSERT INTO seats (
                tenant_id, layout_id, seat_number, deck, row_idx, col_idx,
                seat_position, seat_tier, price_multiplier, is_bookable, gender_restriction
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
            "#,
        )
        .bind(tenant_id)
        .bind(layout_id)
        .bind(seat.seat_number.trim())
        .bind(seat.deck.unwrap_or(1))
        .bind(seat.row_idx)
        .bind(seat.col_idx)
        .bind(seat.seat_position.to_uppercase())
        .bind(seat.seat_tier.as_deref().unwrap_or("STANDARD").to_uppercase())
        .bind(mult)
        .bind(is_bookable)
        .bind(gender)
        .execute(&mut **tx)
        .await?;
    }
    Ok(bookable_count)
}

pub async fn create_seat_layout(
    pool: &PgPool,
    tenant_id: Uuid,
    req: CreateSeatLayoutRequest,
) -> AppResult<SeatLayoutCreated> {
    if req.seats.is_empty() {
        return Err(AppError::Validation("Seat layout must contain at least one seat".to_string()));
    }
    let layout_type = normalize_layout_type(req.layout_type.as_deref().unwrap_or("2+2"))?;
    let bus_class = normalize_bus_class(req.bus_class.as_deref().unwrap_or("NORMAL"))?;
    let decks_count = req.decks_count.unwrap_or(1);
    let grid_cells = req.grid_cells.unwrap_or_else(|| {
        synthesize_grid_cells(
            req.rows_count,
            req.cols_count,
            decks_count,
            req.aisle_col,
            &req.seats,
        )
    });
    let grid_json = serde_json::to_value(&grid_cells)
        .map_err(|e| AppError::Internal(format!("Failed to serialize grid_cells: {e}")))?;

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    let layout_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO seat_layouts (
            tenant_id, name, layout_type, bus_class, aisle_col,
            rows_count, cols_count, decks_count, layout_meta, grid_cells
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
        RETURNING id
        "#,
    )
    .bind(tenant_id)
    .bind(req.name.trim())
    .bind(&layout_type)
    .bind(&bus_class)
    .bind(req.aisle_col)
    .bind(req.rows_count)
    .bind(req.cols_count)
    .bind(decks_count)
    .bind(req.layout_meta.unwrap_or_else(|| serde_json::json!({})))
    .bind(grid_json)
    .fetch_one(&mut *tx)
    .await?;

    let bookable_seats = insert_layout_seats(&mut tx, tenant_id, layout_id, &req.seats).await?;

    tx.commit().await?;
    Ok(SeatLayoutCreated {
        layout_id,
        layout_type,
        bus_class,
        seats_created: req.seats.len(),
        bookable_seats,
    })
}

/// Generates and persists a standard intercity coach seat layout (`2+1` Executive,
/// `2+2` Normal, `1+1` Sleeper, etc.) along with a full 2D grid matrix.
pub async fn generate_seat_layout_preset(
    pool: &PgPool,
    tenant_id: Uuid,
    req: GenerateSeatLayoutPresetRequest,
) -> AppResult<SeatLayoutDetailDto> {
    let generated = build_preset_layout(&req)?;
    let grid_json = serde_json::to_value(&generated.grid_cells)
        .map_err(|e| AppError::Internal(format!("Failed to serialize grid_cells: {e}")))?;
    let meta = req.layout_meta.unwrap_or_else(|| {
        serde_json::json!({
            "generated_from_preset": generated.layout_type,
            "passenger_rows": req.passenger_rows,
        })
    });

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    let layout_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO seat_layouts (
            tenant_id, name, layout_type, bus_class, aisle_col,
            rows_count, cols_count, decks_count, layout_meta, grid_cells
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
        RETURNING id
        "#,
    )
    .bind(tenant_id)
    .bind(req.name.trim())
    .bind(&generated.layout_type)
    .bind(&generated.bus_class)
    .bind(generated.aisle_col)
    .bind(generated.rows_count)
    .bind(generated.cols_count)
    .bind(generated.decks_count)
    .bind(meta)
    .bind(grid_json)
    .fetch_one(&mut *tx)
    .await?;

    insert_layout_seats(&mut tx, tenant_id, layout_id, &generated.seats).await?;
    tx.commit().await?;

    get_seat_layout(pool, tenant_id, layout_id).await
}

pub async fn update_seat_layout(
    pool: &PgPool,
    tenant_id: Uuid,
    layout_id: Uuid,
    req: UpdateSeatLayoutRequest,
) -> AppResult<SeatLayoutDetailDto> {
    let layout_type = match req.layout_type.as_deref() {
        Some(lt) => Some(normalize_layout_type(lt)?),
        None => None,
    };
    let bus_class = match req.bus_class.as_deref() {
        Some(bc) => Some(normalize_bus_class(bc)?),
        None => None,
    };
    let clean_name = match req.name {
        Some(n) => {
            let trimmed = n.trim().to_string();
            if trimmed.is_empty() {
                return Err(AppError::Validation("Layout name cannot be empty".to_string()));
            }
            Some(trimmed)
        }
        None => None,
    };
    if req.rows_count.is_some_and(|r| r <= 0) || req.cols_count.is_some_and(|c| c <= 0) {
        return Err(AppError::Validation(
            "rows_count and cols_count must be positive".to_string(),
        ));
    }
    if req.decks_count.is_some_and(|d| !matches!(d, 1 | 2)) {
        return Err(AppError::Validation("decks_count must be 1 or 2".to_string()));
    }

    let grid_json = match req.grid_cells {
        Some(ref cells) => Some(
            serde_json::to_value(cells)
                .map_err(|e| AppError::Internal(format!("Failed to serialize grid_cells: {e}")))?,
        ),
        None => None,
    };

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    let updated = sqlx::query(
        r#"
        UPDATE seat_layouts
        SET name = COALESCE($2, name),
            layout_type = COALESCE($3, layout_type),
            bus_class = COALESCE($4, bus_class),
            aisle_col = COALESCE($5, aisle_col),
            rows_count = COALESCE($6, rows_count),
            cols_count = COALESCE($7, cols_count),
            decks_count = COALESCE($8, decks_count),
            layout_meta = COALESCE($9, layout_meta),
            grid_cells = COALESCE($10, grid_cells)
        WHERE id = $1
        "#,
    )
    .bind(layout_id)
    .bind(clean_name)
    .bind(layout_type)
    .bind(bus_class)
    .bind(req.aisle_col)
    .bind(req.rows_count)
    .bind(req.cols_count)
    .bind(req.decks_count)
    .bind(req.layout_meta)
    .bind(grid_json)
    .execute(&mut *tx)
    .await?;

    if updated.rows_affected() == 0 {
        return Err(AppError::NotFound("Seat layout not found".to_string()));
    }

    if let Some(new_seats) = req.seats {
        if new_seats.is_empty() {
            return Err(AppError::Validation(
                "Seat layout must contain at least one seat".to_string(),
            ));
        }
        let referenced_in_inventory: bool = sqlx::query_scalar(
            r#"
            SELECT EXISTS(
                SELECT 1 FROM seat_availability sa
                JOIN seats s ON s.id = sa.seat_id
                WHERE s.layout_id = $1
            ) OR EXISTS(
                SELECT 1 FROM tickets tk
                JOIN seats s ON s.id = tk.seat_id
                WHERE s.layout_id = $1
            )
            "#,
        )
        .bind(layout_id)
        .fetch_one(&mut *tx)
        .await?;

        if referenced_in_inventory {
            return Err(AppError::Conflict(
                "Cannot replace seats on a layout already referenced by existing trips or tickets; create a new layout instead"
                    .to_string(),
            ));
        }

        sqlx::query("DELETE FROM seats WHERE layout_id = $1")
            .bind(layout_id)
            .execute(&mut *tx)
            .await?;

        let bookable = insert_layout_seats(&mut tx, tenant_id, layout_id, &new_seats).await?;
        sqlx::query("UPDATE buses SET seat_capacity = $2 WHERE layout_id = $1")
            .bind(layout_id)
            .bind(bookable as i32)
            .execute(&mut *tx)
            .await?;
    }

    tx.commit().await?;
    get_seat_layout(pool, tenant_id, layout_id).await
}

pub async fn list_seat_layouts(
    pool: &PgPool,
    tenant_id: Uuid,
) -> AppResult<Vec<SeatLayoutSummaryDto>> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let layouts: Vec<SeatLayoutSummaryDto> = sqlx::query_as(
        r#"
        SELECT sl.id, sl.name, sl.layout_type, sl.bus_class, sl.aisle_col,
               sl.rows_count, sl.cols_count, sl.decks_count, sl.layout_meta,
               COUNT(s.id) AS seats_count,
               COUNT(s.id) FILTER (WHERE s.is_bookable = TRUE) AS bookable_seats_count
        FROM seat_layouts sl
        LEFT JOIN seats s ON s.layout_id = sl.id
        GROUP BY sl.id
        ORDER BY sl.created_at DESC
        "#,
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(layouts)
}

pub async fn get_seat_layout(
    pool: &PgPool,
    tenant_id: Uuid,
    layout_id: Uuid,
) -> AppResult<SeatLayoutDetailDto> {
    #[derive(FromRow)]
    struct RawLayoutRow {
        id: Uuid,
        name: String,
        layout_type: String,
        bus_class: String,
        aisle_col: Option<i32>,
        rows_count: i32,
        cols_count: i32,
        decks_count: i32,
        layout_meta: serde_json::Value,
        grid_cells: serde_json::Value,
    }

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let layout: RawLayoutRow = sqlx::query_as(
        r#"
        SELECT id, name, layout_type, bus_class, aisle_col,
               rows_count, cols_count, decks_count, layout_meta, grid_cells
        FROM seat_layouts
        WHERE id = $1
        "#,
    )
    .bind(layout_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Seat layout not found".to_string()))?;

    let seats: Vec<SeatDto> = sqlx::query_as(
        r#"
        SELECT id, seat_number, deck, row_idx, col_idx, seat_position, seat_tier,
               price_multiplier::float8 AS price_multiplier, is_bookable, gender_restriction
        FROM seats
        WHERE layout_id = $1
        ORDER BY deck ASC, row_idx ASC, col_idx ASC
        "#,
    )
    .bind(layout_id)
    .fetch_all(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(SeatLayoutDetailDto {
        id: layout.id,
        name: layout.name,
        layout_type: layout.layout_type,
        bus_class: layout.bus_class,
        aisle_col: layout.aisle_col,
        rows_count: layout.rows_count,
        cols_count: layout.cols_count,
        decks_count: layout.decks_count,
        layout_meta: layout.layout_meta,
        grid_cells: layout.grid_cells,
        seats,
    })
}

pub async fn delete_seat_layout(
    pool: &PgPool,
    tenant_id: Uuid,
    layout_id: Uuid,
) -> AppResult<()> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let in_use: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM buses WHERE layout_id = $1)")
            .bind(layout_id)
            .fetch_one(&mut *tx)
            .await?;
    if in_use {
        return Err(AppError::Conflict(
            "Seat layout cannot be deleted because it is assigned to existing buses".to_string(),
        ));
    }

    let res = sqlx::query("DELETE FROM seat_layouts WHERE id = $1")
        .bind(layout_id)
        .execute(&mut *tx)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound("Seat layout not found".to_string()));
    }

    tx.commit().await?;
    Ok(())
}

fn validate_coordinates(lat: f64, lon: f64) -> AppResult<()> {
    if !lat.is_finite() || !lon.is_finite() || !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return Err(AppError::Validation("Invalid GPS coordinates".to_string()));
    }
    Ok(())
}

fn validate_route_stops(stops: &[RouteStopInput]) -> AppResult<()> {
    if stops.len() < 2 {
        return Err(AppError::Validation("Route requires at least 2 stops".to_string()));
    }

    let mut seen_seqs = HashSet::with_capacity(stops.len());
    for stop in stops {
        if stop.stop_sequence < 1 || stop.stop_sequence as usize > stops.len() {
            return Err(AppError::Validation(
                "stop_sequence must be contiguous starting from 1".to_string(),
            ));
        }
        if !seen_seqs.insert(stop.stop_sequence) {
            return Err(AppError::Validation(format!(
                "Duplicate stop_sequence {}",
                stop.stop_sequence
            )));
        }
        if !stop.distance_from_start_km.is_finite() || stop.distance_from_start_km < 0.0 {
            return Err(AppError::Validation(
                "distance_from_start_km must be non-negative".to_string(),
            ));
        }
        if stop.offset_minutes < 0 || stop.dwell_minutes.unwrap_or(5) < 0 {
            return Err(AppError::Validation(
                "offset_minutes and dwell_minutes must be non-negative".to_string(),
            ));
        }
        if stop.fare_from_start_minor < 0 {
            return Err(AppError::Validation(
                "fare_from_start_minor must be non-negative".to_string(),
            ));
        }
    }

    Ok(())
}

async fn verify_stops_owned(
    tx: &mut Transaction<'_, Postgres>,
    stops: &[RouteStopInput],
) -> AppResult<()> {
    let unique_ids: Vec<Uuid> = stops
        .iter()
        .map(|s| s.stop_id)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();

    // RLS on `stops` restricts visibility to the active tenant.
    let found_ids: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM stops WHERE id = ANY($1)")
        .bind(&unique_ids)
        .fetch_all(&mut **tx)
        .await?;

    if found_ids.len() != unique_ids.len() {
        return Err(AppError::NotFound(
            "One or more stops do not exist for this tenant".to_string(),
        ));
    }
    Ok(())
}

async fn insert_route_stops(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: Uuid,
    route_id: Uuid,
    stops: &[RouteStopInput],
) -> AppResult<()> {
    for stop in stops {
        let dist = Decimal::try_from(stop.distance_from_start_km)
            .map_err(|_| AppError::Validation("Invalid distance_from_start_km".to_string()))?;
        sqlx::query(
            r#"
            INSERT INTO route_stops (
                tenant_id, route_id, stop_id, stop_sequence,
                distance_from_start_km, offset_minutes, dwell_minutes, fare_from_start_minor
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
            "#,
        )
        .bind(tenant_id)
        .bind(route_id)
        .bind(stop.stop_id)
        .bind(stop.stop_sequence)
        .bind(dist)
        .bind(stop.offset_minutes)
        .bind(stop.dwell_minutes.unwrap_or(5))
        .bind(stop.fare_from_start_minor)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

async fn rebuild_route_geometry(
    tx: &mut Transaction<'_, Postgres>,
    route_id: Uuid,
) -> AppResult<()> {
    sqlx::query(
        r#"
        UPDATE routes r
        SET route_geometry = (
            SELECT ST_MakeLine(s.location::geometry ORDER BY rs.stop_sequence)::geography
            FROM route_stops rs
            JOIN stops s ON s.id = rs.stop_id
            WHERE rs.route_id = r.id
        )
        WHERE r.id = $1
        "#,
    )
    .bind(route_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn fetch_routes_with_stops(
    tx: &mut Transaction<'_, Postgres>,
    route_id: Option<Uuid>,
) -> AppResult<Vec<RouteDto>> {
    #[derive(FromRow)]
    struct RawRouteRow {
        id: Uuid,
        tenant_id: Uuid,
        code: String,
        name: String,
        total_distance_km: f64,
        base_fare_minor: i64,
    }

    #[derive(FromRow)]
    struct RawRouteStopRow {
        route_id: Uuid,
        id: Uuid,
        stop_id: Uuid,
        stop_name: String,
        city: String,
        lat: f64,
        lon: f64,
        stop_sequence: i32,
        distance_from_start_km: f64,
        offset_minutes: i32,
        dwell_minutes: i32,
        fare_from_start_minor: i64,
    }

    let routes: Vec<RawRouteRow> = sqlx::query_as(
        r#"
        SELECT id, tenant_id, code, name, total_distance_km::float8 AS total_distance_km, base_fare_minor
        FROM routes
        WHERE ($1::uuid IS NULL OR id = $1)
        ORDER BY created_at DESC
        "#,
    )
    .bind(route_id)
    .fetch_all(&mut **tx)
    .await?;

    if routes.is_empty() {
        return Ok(Vec::new());
    }

    let route_ids: Vec<Uuid> = routes.iter().map(|r| r.id).collect();
    let stops: Vec<RawRouteStopRow> = sqlx::query_as(
        r#"
        SELECT rs.route_id, rs.id, rs.stop_id, s.name AS stop_name, s.city,
               ST_Y(s.location::geometry) AS lat,
               ST_X(s.location::geometry) AS lon,
               rs.stop_sequence,
               rs.distance_from_start_km::float8 AS distance_from_start_km,
               rs.offset_minutes, rs.dwell_minutes, rs.fare_from_start_minor
        FROM route_stops rs
        JOIN stops s ON s.id = rs.stop_id
        WHERE rs.route_id = ANY($1)
        ORDER BY rs.route_id, rs.stop_sequence ASC
        "#,
    )
    .bind(&route_ids)
    .fetch_all(&mut **tx)
    .await?;

    let mut stops_by_route: HashMap<Uuid, Vec<RouteStopDto>> = HashMap::new();
    for s in stops {
        stops_by_route.entry(s.route_id).or_default().push(RouteStopDto {
            id: s.id,
            stop_id: s.stop_id,
            stop_name: s.stop_name,
            city: s.city,
            lat: s.lat,
            lon: s.lon,
            stop_sequence: s.stop_sequence,
            distance_from_start_km: s.distance_from_start_km,
            offset_minutes: s.offset_minutes,
            dwell_minutes: s.dwell_minutes,
            fare_from_start_minor: s.fare_from_start_minor,
        });
    }

    Ok(routes
        .into_iter()
        .map(|r| {
            let stops = stops_by_route.remove(&r.id).unwrap_or_default();
            RouteDto {
                id: r.id,
                tenant_id: r.tenant_id,
                code: r.code,
                name: r.name,
                total_distance_km: r.total_distance_km,
                base_fare_minor: r.base_fare_minor,
                stops,
            }
        })
        .collect())
}

async fn fetch_bus_dto(tx: &mut Transaction<'_, Postgres>, bus_id: Uuid) -> AppResult<BusDto> {
    sqlx::query_as(
        r#"
        SELECT b.id, b.tenant_id, b.layout_id, sl.name AS layout_name, sl.layout_type,
               b.plate_number, b.fleet_code, b.model, b.bus_class,
               b.class_fare_multiplier::float8 AS class_fare_multiplier,
               b.seat_capacity, b.amenities, b.status
        FROM buses b
        JOIN seat_layouts sl ON sl.id = b.layout_id
        WHERE b.id = $1
        "#,
    )
    .bind(bus_id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Bus not found".to_string()))
}

pub async fn create_bus(
    pool: &PgPool,
    tenant_id: Uuid,
    req: CreateBusRequest,
) -> AppResult<BusDto> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    // Explicit tenant-scoped check because PostgreSQL FK triggers bypass RLS.
    let layout_info: Option<(String, i64)> = sqlx::query_as(
        r#"
        SELECT sl.bus_class, COUNT(s.id) FILTER (WHERE s.is_bookable = TRUE)
        FROM seat_layouts sl
        LEFT JOIN seats s ON s.layout_id = sl.id
        WHERE sl.id = $1
        GROUP BY sl.id
        "#,
    )
    .bind(req.layout_id)
    .fetch_optional(&mut *tx)
    .await?;

    let (layout_bus_class, seat_capacity) = layout_info
        .ok_or_else(|| AppError::NotFound("Seat layout not found for this tenant".to_string()))?;

    let bus_class = match req.bus_class.as_deref() {
        Some(c) => normalize_bus_class(c)?,
        None => layout_bus_class,
    };

    let mult_f64 = req.class_fare_multiplier.unwrap_or(1.0);
    if !mult_f64.is_finite() || mult_f64 <= 0.0 {
        return Err(AppError::Validation(
            "class_fare_multiplier must be a positive number".to_string(),
        ));
    }
    let class_mult = Decimal::try_from(mult_f64)
        .map_err(|_| AppError::Validation("Invalid class_fare_multiplier".to_string()))?;

    let bus_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO buses (
            tenant_id, layout_id, plate_number, fleet_code, model,
            bus_class, class_fare_multiplier, seat_capacity, amenities
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
        RETURNING id
        "#,
    )
    .bind(tenant_id)
    .bind(req.layout_id)
    .bind(req.plate_number.trim())
    .bind(&req.fleet_code)
    .bind(&req.model)
    .bind(&bus_class)
    .bind(class_mult)
    .bind(seat_capacity as i32)
    .bind(&req.amenities)
    .fetch_one(&mut *tx)
    .await?;

    let bus = fetch_bus_dto(&mut tx, bus_id).await?;
    tx.commit().await?;
    Ok(bus)
}

pub async fn list_buses(
    pool: &PgPool,
    tenant_id: Uuid,
    status: Option<String>,
    bus_class: Option<String>,
) -> AppResult<Vec<BusDto>> {
    let status_filter = status
        .map(|s| s.trim().to_uppercase())
        .filter(|s| !s.is_empty());
    let class_filter = match bus_class.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(c) => Some(normalize_bus_class(c)?),
        None => None,
    };

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let buses: Vec<BusDto> = sqlx::query_as(
        r#"
        SELECT b.id, b.tenant_id, b.layout_id, sl.name AS layout_name, sl.layout_type,
               b.plate_number, b.fleet_code, b.model, b.bus_class,
               b.class_fare_multiplier::float8 AS class_fare_multiplier,
               b.seat_capacity, b.amenities, b.status
        FROM buses b
        JOIN seat_layouts sl ON sl.id = b.layout_id
        WHERE ($1::text IS NULL OR b.status = $1)
          AND ($2::text IS NULL OR b.bus_class = $2)
        ORDER BY b.created_at DESC
        "#,
    )
    .bind(status_filter)
    .bind(class_filter)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(buses)
}

pub async fn get_bus(pool: &PgPool, tenant_id: Uuid, bus_id: Uuid) -> AppResult<BusDto> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let bus = fetch_bus_dto(&mut tx, bus_id).await?;
    tx.commit().await?;
    Ok(bus)
}

pub async fn update_bus(
    pool: &PgPool,
    tenant_id: Uuid,
    bus_id: Uuid,
    req: UpdateBusRequest,
) -> AppResult<BusDto> {
    let normalized_status = match req.status {
        Some(s) => {
            let up = s.trim().to_uppercase();
            if !matches!(up.as_str(), "ACTIVE" | "MAINTENANCE" | "RETIRED") {
                return Err(AppError::Validation(
                    "Bus status must be one of ACTIVE, MAINTENANCE, RETIRED".to_string(),
                ));
            }
            Some(up)
        }
        None => None,
    };

    let normalized_class = match req.bus_class.as_deref() {
        Some(c) => Some(normalize_bus_class(c)?),
        None => None,
    };

    let class_mult_opt = match req.class_fare_multiplier {
        Some(v) => {
            if !v.is_finite() || v <= 0.0 {
                return Err(AppError::Validation(
                    "class_fare_multiplier must be a positive number".to_string(),
                ));
            }
            Some(
                Decimal::try_from(v)
                    .map_err(|_| AppError::Validation("Invalid class_fare_multiplier".to_string()))?,
            )
        }
        None => None,
    };

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    let new_capacity: Option<i32> = if let Some(layout_id) = req.layout_id {
        let current_layout_id: Uuid = sqlx::query_scalar("SELECT layout_id FROM buses WHERE id = $1")
            .bind(bus_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| AppError::NotFound("Bus not found".to_string()))?;

        if current_layout_id != layout_id {
            let has_active_trips: bool = sqlx::query_scalar(
                r#"
                SELECT EXISTS(
                    SELECT 1 FROM trips
                    WHERE bus_id = $1 AND status IN ('SCHEDULED', 'BOARDING', 'IN_TRANSIT')
                )
                "#,
            )
            .bind(bus_id)
            .fetch_one(&mut *tx)
            .await?;
            if has_active_trips {
                return Err(AppError::Conflict(
                    "Cannot change layout_id while bus is assigned to scheduled, boarding, or in-transit trips; reassign trips first"
                        .to_string(),
                ));
            }
        }

        let cap: Option<i64> = sqlx::query_scalar(
            r#"
            SELECT COUNT(s.id) FILTER (WHERE s.is_bookable = TRUE)
            FROM seat_layouts sl
            LEFT JOIN seats s ON s.layout_id = sl.id
            WHERE sl.id = $1
            GROUP BY sl.id
            "#,
        )
        .bind(layout_id)
        .fetch_optional(&mut *tx)
        .await?;
        let count = cap.ok_or_else(|| {
            AppError::NotFound("Seat layout not found for this tenant".to_string())
        })?;
        Some(count as i32)
    } else {
        None
    };

    let res = sqlx::query(
        r#"
        UPDATE buses
        SET layout_id = COALESCE($2, layout_id),
            plate_number = COALESCE($3, plate_number),
            fleet_code = COALESCE($4, fleet_code),
            model = COALESCE($5, model),
            bus_class = COALESCE($6, bus_class),
            class_fare_multiplier = COALESCE($7, class_fare_multiplier),
            seat_capacity = COALESCE($8, seat_capacity),
            amenities = COALESCE($9, amenities),
            status = COALESCE($10, status)
        WHERE id = $1
        "#,
    )
    .bind(bus_id)
    .bind(req.layout_id)
    .bind(req.plate_number.map(|p| p.trim().to_string()))
    .bind(req.fleet_code)
    .bind(req.model)
    .bind(normalized_class)
    .bind(class_mult_opt)
    .bind(new_capacity)
    .bind(req.amenities)
    .bind(normalized_status)
    .execute(&mut *tx)
    .await?;

    if res.rows_affected() == 0 {
        return Err(AppError::NotFound("Bus not found".to_string()));
    }

    let bus = fetch_bus_dto(&mut tx, bus_id).await?;
    tx.commit().await?;
    Ok(bus)
}

pub async fn delete_bus(pool: &PgPool, tenant_id: Uuid, bus_id: Uuid) -> AppResult<()> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let in_use: bool = sqlx::query_scalar(
        r#"
        SELECT EXISTS(SELECT 1 FROM trips WHERE bus_id = $1)
            OR EXISTS(SELECT 1 FROM schedules WHERE bus_id = $1)
        "#,
    )
    .bind(bus_id)
    .fetch_one(&mut *tx)
    .await?;
    if in_use {
        return Err(AppError::Conflict(
            "Bus cannot be deleted because it is used by existing trips or schedules".to_string(),
        ));
    }

    let res = sqlx::query("DELETE FROM buses WHERE id = $1")
        .bind(bus_id)
        .execute(&mut *tx)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound("Bus not found".to_string()));
    }

    tx.commit().await?;
    Ok(())
}

pub async fn create_stop(
    pool: &PgPool,
    tenant_id: Uuid,
    req: CreateStopRequest,
) -> AppResult<StopDto> {
    validate_coordinates(req.lat, req.lon)?;

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    let stop: StopDto = sqlx::query_as(
        r#"
        INSERT INTO stops (tenant_id, name, city, address, location, geofence_radius_m)
        VALUES ($1, $2, $3, $4, ST_SetSRID(ST_MakePoint($5, $6), 4326)::geography, $7)
        RETURNING id, name, city, address,
                  ST_Y(location::geometry) AS lat,
                  ST_X(location::geometry) AS lon,
                  geofence_radius_m
        "#,
    )
    .bind(tenant_id)
    .bind(req.name.trim())
    .bind(req.city.trim())
    .bind(&req.address)
    .bind(req.lon)
    .bind(req.lat)
    .bind(req.geofence_radius_m.unwrap_or(250))
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(stop)
}

pub async fn list_stops(
    pool: &PgPool,
    tenant_id: Uuid,
    city: Option<String>,
) -> AppResult<Vec<StopDto>> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let city_filter = city.map(|c| c.trim().to_string()).filter(|c| !c.is_empty());

    let stops: Vec<StopDto> = sqlx::query_as(
        r#"
        SELECT id, name, city, address,
               ST_Y(location::geometry) AS lat,
               ST_X(location::geometry) AS lon,
               geofence_radius_m
        FROM stops
        WHERE ($1::text IS NULL OR LOWER(city) = LOWER($1))
        ORDER BY city ASC, name ASC
        "#,
    )
    .bind(city_filter)
    .fetch_all(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(stops)
}

pub async fn get_stop(pool: &PgPool, tenant_id: Uuid, stop_id: Uuid) -> AppResult<StopDto> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let stop: StopDto = sqlx::query_as(
        r#"
        SELECT id, name, city, address,
               ST_Y(location::geometry) AS lat,
               ST_X(location::geometry) AS lon,
               geofence_radius_m
        FROM stops
        WHERE id = $1
        "#,
    )
    .bind(stop_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Stop not found".to_string()))?;

    tx.commit().await?;
    Ok(stop)
}

pub async fn update_stop(
    pool: &PgPool,
    tenant_id: Uuid,
    stop_id: Uuid,
    req: UpdateStopRequest,
) -> AppResult<StopDto> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    let existing: (f64, f64) = sqlx::query_as(
        "SELECT ST_Y(location::geometry) AS lat, ST_X(location::geometry) AS lon FROM stops WHERE id = $1",
    )
    .bind(stop_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Stop not found".to_string()))?;

    let new_lat = req.lat.unwrap_or(existing.0);
    let new_lon = req.lon.unwrap_or(existing.1);
    validate_coordinates(new_lat, new_lon)?;

    let coords_changed = req.lat.is_some() || req.lon.is_some();

    let updated: StopDto = sqlx::query_as(
        r#"
        UPDATE stops
        SET name = COALESCE($2, name),
            city = COALESCE($3, city),
            address = COALESCE($4, address),
            location = ST_SetSRID(ST_MakePoint($5, $6), 4326)::geography,
            geofence_radius_m = COALESCE($7, geofence_radius_m)
        WHERE id = $1
        RETURNING id, name, city, address,
                  ST_Y(location::geometry) AS lat,
                  ST_X(location::geometry) AS lon,
                  geofence_radius_m
        "#,
    )
    .bind(stop_id)
    .bind(req.name.map(|s| s.trim().to_string()))
    .bind(req.city.map(|s| s.trim().to_string()))
    .bind(req.address)
    .bind(new_lon)
    .bind(new_lat)
    .bind(req.geofence_radius_m)
    .fetch_one(&mut *tx)
    .await?;

    if coords_changed {
        let affected_routes: Vec<Uuid> =
            sqlx::query_scalar("SELECT DISTINCT route_id FROM route_stops WHERE stop_id = $1")
                .bind(stop_id)
                .fetch_all(&mut *tx)
                .await?;
        for route_id in affected_routes {
            rebuild_route_geometry(&mut tx, route_id).await?;
        }
    }

    tx.commit().await?;
    Ok(updated)
}

pub async fn delete_stop(pool: &PgPool, tenant_id: Uuid, stop_id: Uuid) -> AppResult<()> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    let in_use: bool = sqlx::query_scalar(
        r#"
        SELECT EXISTS(SELECT 1 FROM route_stops WHERE stop_id = $1)
            OR EXISTS(SELECT 1 FROM trip_stops WHERE stop_id = $1)
        "#,
    )
    .bind(stop_id)
    .fetch_one(&mut *tx)
    .await?;

    if in_use {
        return Err(AppError::Conflict(
            "Stop cannot be deleted because it is used by existing routes or trips".to_string(),
        ));
    }

    let res = sqlx::query("DELETE FROM stops WHERE id = $1")
        .bind(stop_id)
        .execute(&mut *tx)
        .await?;

    if res.rows_affected() == 0 {
        return Err(AppError::NotFound("Stop not found".to_string()));
    }

    tx.commit().await?;
    Ok(())
}

pub async fn create_route(
    pool: &PgPool,
    tenant_id: Uuid,
    req: CreateRouteRequest,
) -> AppResult<RouteCreated> {
    validate_route_stops(&req.stops)?;
    if !req.total_distance_km.is_finite() || req.total_distance_km < 0.0 || req.base_fare_minor < 0 {
        return Err(AppError::Validation(
            "total_distance_km and base_fare_minor must be non-negative".to_string(),
        ));
    }

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    verify_stops_owned(&mut tx, &req.stops).await?;

    let total_km = Decimal::try_from(req.total_distance_km)
        .map_err(|_| AppError::Validation("Invalid total_distance_km".to_string()))?;

    let route_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO routes (tenant_id, code, name, total_distance_km, base_fare_minor)
        VALUES ($1, $2, $3, $4, $5)
        RETURNING id
        "#,
    )
    .bind(tenant_id)
    .bind(req.code.trim())
    .bind(req.name.trim())
    .bind(total_km)
    .bind(req.base_fare_minor)
    .fetch_one(&mut *tx)
    .await?;

    insert_route_stops(&mut tx, tenant_id, route_id, &req.stops).await?;
    rebuild_route_geometry(&mut tx, route_id).await?;

    tx.commit().await?;
    Ok(RouteCreated {
        route_id,
        stops_count: req.stops.len(),
    })
}

pub async fn list_routes(pool: &PgPool, tenant_id: Uuid) -> AppResult<Vec<RouteDto>> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let routes = fetch_routes_with_stops(&mut tx, None).await?;
    tx.commit().await?;
    Ok(routes)
}

pub async fn get_route(pool: &PgPool, tenant_id: Uuid, route_id: Uuid) -> AppResult<RouteDto> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let mut routes = fetch_routes_with_stops(&mut tx, Some(route_id)).await?;
    tx.commit().await?;
    routes
        .pop()
        .ok_or_else(|| AppError::NotFound("Route not found".to_string()))
}

pub async fn update_route(
    pool: &PgPool,
    tenant_id: Uuid,
    route_id: Uuid,
    req: UpdateRouteRequest,
) -> AppResult<RouteDto> {
    if let Some(stops) = &req.stops {
        validate_route_stops(stops)?;
    }

    let total_km_opt = match req.total_distance_km {
        Some(v) => {
            if !v.is_finite() || v < 0.0 {
                return Err(AppError::Validation(
                    "total_distance_km must be non-negative".to_string(),
                ));
            }
            Some(
                Decimal::try_from(v)
                    .map_err(|_| AppError::Validation("Invalid total_distance_km".to_string()))?,
            )
        }
        None => None,
    };

    if let Some(fare) = req.base_fare_minor {
        if fare < 0 {
            return Err(AppError::Validation(
                "base_fare_minor must be non-negative".to_string(),
            ));
        }
    }

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    let updated = sqlx::query(
        r#"
        UPDATE routes
        SET code = COALESCE($2, code),
            name = COALESCE($3, name),
            total_distance_km = COALESCE($4, total_distance_km),
            base_fare_minor = COALESCE($5, base_fare_minor)
        WHERE id = $1
        "#,
    )
    .bind(route_id)
    .bind(req.code.map(|c| c.trim().to_string()))
    .bind(req.name.map(|n| n.trim().to_string()))
    .bind(total_km_opt)
    .bind(req.base_fare_minor)
    .execute(&mut *tx)
    .await?;

    if updated.rows_affected() == 0 {
        return Err(AppError::NotFound("Route not found".to_string()));
    }

    if let Some(stops) = &req.stops {
        verify_stops_owned(&mut tx, stops).await?;
        sqlx::query("DELETE FROM route_stops WHERE route_id = $1")
            .bind(route_id)
            .execute(&mut *tx)
            .await?;
        insert_route_stops(&mut tx, tenant_id, route_id, stops).await?;
        rebuild_route_geometry(&mut tx, route_id).await?;
    }

    let mut routes = fetch_routes_with_stops(&mut tx, Some(route_id)).await?;
    tx.commit().await?;
    routes
        .pop()
        .ok_or_else(|| AppError::NotFound("Route not found".to_string()))
}

pub async fn delete_route(pool: &PgPool, tenant_id: Uuid, route_id: Uuid) -> AppResult<()> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    let has_trips: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM trips WHERE route_id = $1)")
            .bind(route_id)
            .fetch_one(&mut *tx)
            .await?;
    if has_trips {
        return Err(AppError::Conflict(
            "Route cannot be deleted because trips have already been scheduled on it".to_string(),
        ));
    }

    let res = sqlx::query("DELETE FROM routes WHERE id = $1")
        .bind(route_id)
        .execute(&mut *tx)
        .await?;

    if res.rows_affected() == 0 {
        return Err(AppError::NotFound("Route not found".to_string()));
    }

    tx.commit().await?;
    Ok(())
}

/// Replaces the set of buses assigned/approved for a route (e.g., designating which
/// Executive 2+1 and Normal 2+2 buses operate on this route and optional route-specific fare overrides).
pub async fn set_route_buses(
    pool: &PgPool,
    tenant_id: Uuid,
    route_id: Uuid,
    req: SetRouteBusesRequest,
) -> AppResult<Vec<RouteBusAssignmentDto>> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    let route_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM routes WHERE id = $1)")
            .bind(route_id)
            .fetch_one(&mut *tx)
            .await?;
    if !route_exists {
        return Err(AppError::NotFound("Route not found".to_string()));
    }

    let mut seen_buses = HashSet::with_capacity(req.assignments.len());
    for item in &req.assignments {
        if !seen_buses.insert(item.bus_id) {
            return Err(AppError::Validation(
                "Duplicate bus_id in route bus assignments".to_string(),
            ));
        }
        if let Some(mult) = item.fare_multiplier_override {
            if !mult.is_finite() || mult <= 0.0 {
                return Err(AppError::Validation(
                    "fare_multiplier_override must be a positive number".to_string(),
                ));
            }
        }
    }

    if !req.assignments.is_empty() {
        let bus_ids: Vec<Uuid> = req.assignments.iter().map(|a| a.bus_id).collect();
        let found_buses: Vec<Uuid> =
            sqlx::query_scalar("SELECT id FROM buses WHERE id = ANY($1)")
                .bind(&bus_ids)
                .fetch_all(&mut *tx)
                .await?;
        if found_buses.len() != bus_ids.len() {
            return Err(AppError::NotFound(
                "One or more buses do not exist for this tenant".to_string(),
            ));
        }
    }

    sqlx::query("DELETE FROM route_bus_assignments WHERE route_id = $1")
        .bind(route_id)
        .execute(&mut *tx)
        .await?;

    for item in &req.assignments {
        let override_dec = match item.fare_multiplier_override {
            Some(v) => Some(
                Decimal::try_from(v)
                    .map_err(|_| AppError::Validation("Invalid fare_multiplier_override".to_string()))?,
            ),
            None => None,
        };
        sqlx::query(
            r#"
            INSERT INTO route_bus_assignments (
                tenant_id, route_id, bus_id, is_preferred, fare_multiplier_override, notes
            )
            VALUES ($1, $2, $3, $4, $5, $6)
            "#,
        )
        .bind(tenant_id)
        .bind(route_id)
        .bind(item.bus_id)
        .bind(item.is_preferred.unwrap_or(false))
        .bind(override_dec)
        .bind(&item.notes)
        .execute(&mut *tx)
        .await?;
    }

    let list = fetch_route_bus_assignments(&mut tx, route_id).await?;
    tx.commit().await?;
    Ok(list)
}

async fn fetch_route_bus_assignments(
    tx: &mut Transaction<'_, Postgres>,
    route_id: Uuid,
) -> AppResult<Vec<RouteBusAssignmentDto>> {
    let rows: Vec<RouteBusAssignmentDto> = sqlx::query_as(
        r#"
        SELECT rba.id, rba.route_id, rba.bus_id, b.plate_number, b.fleet_code, b.model,
               b.bus_class, b.layout_id, sl.name AS layout_name, sl.layout_type,
               b.seat_capacity, b.class_fare_multiplier::float8 AS class_fare_multiplier,
               rba.fare_multiplier_override::float8 AS fare_multiplier_override,
               rba.is_preferred, b.status, rba.notes
        FROM route_bus_assignments rba
        JOIN buses b ON b.id = rba.bus_id
        JOIN seat_layouts sl ON sl.id = b.layout_id
        WHERE rba.route_id = $1
        ORDER BY rba.is_preferred DESC, b.bus_class ASC, b.plate_number ASC
        "#,
    )
    .bind(route_id)
    .fetch_all(&mut **tx)
    .await?;
    Ok(rows)
}

pub async fn list_route_buses(
    pool: &PgPool,
    tenant_id: Uuid,
    route_id: Uuid,
) -> AppResult<Vec<RouteBusAssignmentDto>> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let route_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM routes WHERE id = $1)")
            .bind(route_id)
            .fetch_one(&mut *tx)
            .await?;
    if !route_exists {
        return Err(AppError::NotFound("Route not found".to_string()));
    }
    let rows = fetch_route_bus_assignments(&mut tx, route_id).await?;
    tx.commit().await?;
    Ok(rows)
}

pub async fn remove_route_bus(
    pool: &PgPool,
    tenant_id: Uuid,
    route_id: Uuid,
    bus_id: Uuid,
) -> AppResult<()> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let res = sqlx::query(
        "DELETE FROM route_bus_assignments WHERE route_id = $1 AND bus_id = $2",
    )
    .bind(route_id)
    .bind(bus_id)
    .execute(&mut *tx)
    .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(
            "Route bus assignment not found".to_string(),
        ));
    }
    tx.commit().await?;
    Ok(())
}

/// Lists active fleet buses for a route (optionally filtered by `bus_class` and checked for
/// schedule conflicts around `departure_at` within +/- 4 hours).
pub async fn list_eligible_buses_for_route(
    pool: &PgPool,
    tenant_id: Uuid,
    route_id: Uuid,
    bus_class: Option<String>,
    departure_at: Option<DateTime<Utc>>,
    assigned_only: bool,
) -> AppResult<Vec<EligibleBusDto>> {
    let class_filter = match bus_class.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(c) => Some(normalize_bus_class(c)?),
        None => None,
    };

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let route_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM routes WHERE id = $1)")
            .bind(route_id)
            .fetch_one(&mut *tx)
            .await?;
    if !route_exists {
        return Err(AppError::NotFound("Route not found".to_string()));
    }

    let rows: Vec<EligibleBusDto> = sqlx::query_as(
        r#"
        SELECT b.id AS bus_id,
               b.plate_number,
               b.fleet_code,
               b.model,
               b.bus_class,
               b.layout_id,
               sl.name AS layout_name,
               sl.layout_type,
               b.seat_capacity,
               COALESCE(rba.fare_multiplier_override, b.class_fare_multiplier)::float8 AS effective_fare_multiplier,
               b.amenities,
               (rba.id IS NOT NULL) AS assigned_to_route,
               COALESCE(rba.is_preferred, FALSE) AS is_preferred,
               CASE
                   WHEN $3::timestamptz IS NULL THEN FALSE
                   ELSE EXISTS(
                       SELECT 1 FROM trips t
                       WHERE t.bus_id = b.id
                         AND t.status IN ('SCHEDULED', 'BOARDING', 'IN_TRANSIT')
                         AND t.departure_at BETWEEN ($3::timestamptz - INTERVAL '4 hours')
                                                AND ($3::timestamptz + INTERVAL '4 hours')
                   )
               END AS has_schedule_conflict
        FROM buses b
        JOIN seat_layouts sl ON sl.id = b.layout_id
        LEFT JOIN route_bus_assignments rba ON rba.route_id = $1 AND rba.bus_id = b.id
        WHERE b.status = 'ACTIVE'
          AND ($2::text IS NULL OR b.bus_class = $2)
          AND ($4::boolean = FALSE OR rba.id IS NOT NULL)
        ORDER BY COALESCE(rba.is_preferred, FALSE) DESC,
                 (rba.id IS NOT NULL) DESC,
                 b.bus_class ASC,
                 b.plate_number ASC
        "#,
    )
    .bind(route_id)
    .bind(class_filter)
    .bind(departure_at)
    .bind(assigned_only)
    .fetch_all(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(rows)
}

async fn verify_trip_references(
    tx: &mut Transaction<'_, Postgres>,
    route_id: Uuid,
    bus_id: Uuid,
    driver_id: Option<Uuid>,
    co_driver_id: Option<Uuid>,
    conductor_id: Option<Uuid>,
) -> AppResult<()> {
    // Explicit tenant-scoped checks because PostgreSQL FK triggers bypass RLS.
    let route_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM routes WHERE id = $1)")
            .bind(route_id)
            .fetch_one(&mut **tx)
            .await?;
    if !route_exists {
        return Err(AppError::NotFound(
            "Route not found for this tenant".to_string(),
        ));
    }

    let bus_status: Option<String> = sqlx::query_scalar("SELECT status FROM buses WHERE id = $1")
        .bind(bus_id)
        .fetch_optional(&mut **tx)
        .await?;
    match bus_status.as_deref() {
        None => {
            return Err(AppError::NotFound(
                "Bus not found for this tenant".to_string(),
            ));
        }
        Some(status) if status != "ACTIVE" => {
            return Err(AppError::Conflict(format!(
                "Bus cannot be assigned because its status is {status}"
            )));
        }
        Some(_) => {}
    }

    verify_crew_members(tx, driver_id, co_driver_id, conductor_id).await?;
    Ok(())
}

async fn verify_crew_members(
    tx: &mut Transaction<'_, Postgres>,
    driver_id: Option<Uuid>,
    co_driver_id: Option<Uuid>,
    conductor_id: Option<Uuid>,
) -> AppResult<()> {
    for (label, user_opt) in [
        ("driver_id", driver_id),
        ("co_driver_id", co_driver_id),
        ("conductor_id", conductor_id),
    ] {
        if let Some(uid) = user_opt {
            let member_exists: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM tenant_memberships WHERE user_id = $1 AND is_active = TRUE)",
            )
            .bind(uid)
            .fetch_one(&mut **tx)
            .await?;
            if !member_exists {
                return Err(AppError::NotFound(format!(
                    "{label} is not an active member of this tenant"
                )));
            }
        }
    }
    Ok(())
}

async fn materialize_trip_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: Uuid,
    route_id: Uuid,
    bus_id: Uuid,
    driver_id: Option<Uuid>,
    co_driver_id: Option<Uuid>,
    conductor_id: Option<Uuid>,
    departure_at: DateTime<Utc>,
) -> AppResult<TripCreated> {
    let route_stops: Vec<(Uuid, i32, i32, i32)> = sqlx::query_as(
        r#"
        SELECT stop_id, stop_sequence, offset_minutes, dwell_minutes
        FROM route_stops
        WHERE route_id = $1
        ORDER BY stop_sequence ASC
        "#,
    )
    .bind(route_id)
    .fetch_all(&mut **tx)
    .await?;

    if route_stops.len() < 2 {
        return Err(AppError::Validation("Route must have at least 2 stops".to_string()));
    }

    let trip_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO trips (tenant_id, route_id, bus_id, driver_id, co_driver_id, conductor_id, departure_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        RETURNING id
        "#,
    )
    .bind(tenant_id)
    .bind(route_id)
    .bind(bus_id)
    .bind(driver_id)
    .bind(co_driver_id)
    .bind(conductor_id)
    .bind(departure_at)
    .fetch_one(&mut **tx)
    .await?;

    for (stop_id, seq, offset_mins, dwell_mins) in &route_stops {
        let planned_arr = departure_at + Duration::minutes(i64::from(*offset_mins));
        let planned_dep = planned_arr + Duration::minutes(i64::from(*dwell_mins));
        sqlx::query(
            r#"
            INSERT INTO trip_stops (
                tenant_id, trip_id, stop_id, stop_sequence,
                planned_arrival, planned_departure, estimated_arrival
            )
            VALUES ($1, $2, $3, $4, $5, $6, $5)
            "#,
        )
        .bind(tenant_id)
        .bind(trip_id)
        .bind(stop_id)
        .bind(seq)
        .bind(planned_arr)
        .bind(planned_dep)
        .execute(&mut **tx)
        .await?;
    }

    let segments_count = route_stops.len() - 1;

    // Populate multi-segment inventory matrix in a single set-based INSERT
    let inserted = sqlx::query(
        r#"
        INSERT INTO seat_availability (tenant_id, trip_id, seat_id, segment_seq, status)
        SELECT $1, $2, s.id, seg.seq, 'AVAILABLE'
        FROM buses b
        JOIN seats s ON s.layout_id = b.layout_id AND s.is_bookable = TRUE
        CROSS JOIN generate_series(1, $3::int) AS seg(seq)
        WHERE b.id = $4
        "#,
    )
    .bind(tenant_id)
    .bind(trip_id)
    .bind(segments_count as i32)
    .bind(bus_id)
    .execute(&mut **tx)
    .await?;

    Ok(TripCreated {
        trip_id,
        segments_count,
        inventory_rows_created: inserted.rows_affected() as usize,
    })
}

async fn fetch_trip_dto(tx: &mut Transaction<'_, Postgres>, trip_id: Uuid) -> AppResult<TripDto> {
    sqlx::query_as(
        r#"
        SELECT t.id, t.tenant_id, t.route_id, r.code AS route_code, r.name AS route_name,
               t.bus_id, b.plate_number AS bus_plate, b.bus_class, sl.layout_type,
               b.seat_capacity, t.driver_id, t.co_driver_id, t.conductor_id, t.departure_at, t.status
        FROM trips t
        JOIN routes r ON r.id = t.route_id
        JOIN buses b ON b.id = t.bus_id
        JOIN seat_layouts sl ON sl.id = b.layout_id
        WHERE t.id = $1
        "#,
    )
    .bind(trip_id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Trip not found".to_string()))
}

/// Creates a concrete trip, materializes planned `trip_stops`, and populates the
/// multi-segment `seat_availability` matrix for every bookable seat on the bus.
pub async fn create_trip(
    pool: &PgPool,
    tenant_id: Uuid,
    req: CreateTripRequest,
) -> AppResult<TripCreated> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    verify_trip_references(
        &mut tx,
        req.route_id,
        req.bus_id,
        req.driver_id,
        req.co_driver_id,
        req.conductor_id,
    )
    .await?;

    let created = materialize_trip_in_tx(
        &mut tx,
        tenant_id,
        req.route_id,
        req.bus_id,
        req.driver_id,
        req.co_driver_id,
        req.conductor_id,
        req.departure_at,
    )
    .await?;

    tx.commit().await?;
    Ok(created)
}

pub async fn list_trips(
    pool: &PgPool,
    tenant_id: Uuid,
    status: Option<String>,
) -> AppResult<Vec<TripDto>> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let status_filter = status
        .map(|s| s.trim().to_uppercase())
        .filter(|s| !s.is_empty());

    let trips: Vec<TripDto> = sqlx::query_as(
        r#"
        SELECT t.id, t.tenant_id, t.route_id, r.code AS route_code, r.name AS route_name,
               t.bus_id, b.plate_number AS bus_plate, b.bus_class, sl.layout_type,
               b.seat_capacity, t.driver_id, t.co_driver_id, t.conductor_id, t.departure_at, t.status
        FROM trips t
        JOIN routes r ON r.id = t.route_id
        JOIN buses b ON b.id = t.bus_id
        JOIN seat_layouts sl ON sl.id = b.layout_id
        WHERE ($1::text IS NULL OR t.status = $1)
        ORDER BY t.departure_at DESC
        "#,
    )
    .bind(status_filter)
    .fetch_all(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(trips)
}

pub async fn update_trip_status(
    pool: &PgPool,
    tenant_id: Uuid,
    trip_id: Uuid,
    req: UpdateTripStatusRequest,
) -> AppResult<TripDto> {
    let normalized = req.status.trim().to_uppercase();
    if !matches!(
        normalized.as_str(),
        "SCHEDULED" | "BOARDING" | "IN_TRANSIT" | "COMPLETED" | "CANCELLED"
    ) {
        return Err(AppError::Validation(
            "status must be one of SCHEDULED, BOARDING, IN_TRANSIT, COMPLETED, CANCELLED"
                .to_string(),
        ));
    }

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    let updated = sqlx::query("UPDATE trips SET status = $2 WHERE id = $1")
        .bind(trip_id)
        .bind(&normalized)
        .execute(&mut *tx)
        .await?;

    if updated.rows_affected() == 0 {
        return Err(AppError::NotFound("Trip not found".to_string()));
    }

    let trip = fetch_trip_dto(&mut tx, trip_id).await?;
    tx.commit().await?;
    Ok(trip)
}

pub async fn assign_trip_crew(
    pool: &PgPool,
    tenant_id: Uuid,
    trip_id: Uuid,
    req: AssignTripCrewRequest,
) -> AppResult<TripDto> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    verify_crew_members(&mut tx, req.driver_id, req.co_driver_id, req.conductor_id).await?;

    let updated = sqlx::query(
        r#"
        UPDATE trips
        SET driver_id = COALESCE($2, driver_id),
            co_driver_id = COALESCE($3, co_driver_id),
            conductor_id = COALESCE($4, conductor_id)
        WHERE id = $1
        "#,
    )
    .bind(trip_id)
    .bind(req.driver_id)
    .bind(req.co_driver_id)
    .bind(req.conductor_id)
    .execute(&mut *tx)
    .await?;

    if updated.rows_affected() == 0 {
        return Err(AppError::NotFound("Trip not found".to_string()));
    }

    let trip = fetch_trip_dto(&mut tx, trip_id).await?;
    tx.commit().await?;
    Ok(trip)
}

/// Assigns or swaps the bus on a trip (e.g., upgrading a Normal 2+2 trip to an Executive 2+1 bus
/// or replacing a vehicle in maintenance). When the new bus has a different seat layout,
/// active bookings/locks/blocks are atomically remapped by `seat_number` or rejected on conflict.
pub async fn assign_trip_bus(
    pool: &PgPool,
    tenant_id: Uuid,
    trip_id: Uuid,
    req: AssignTripBusRequest,
) -> AppResult<AssignTripBusResponse> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    let (current_bus_id, trip_status, old_layout_id): (Uuid, String, Uuid) = sqlx::query_as(
        r#"
        SELECT t.bus_id, t.status, b.layout_id
        FROM trips t
        JOIN buses b ON b.id = t.bus_id
        WHERE t.id = $1
        FOR UPDATE OF t
        "#,
    )
    .bind(trip_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Trip not found".to_string()))?;

    if matches!(trip_status.as_str(), "COMPLETED" | "CANCELLED") {
        return Err(AppError::Conflict(format!(
            "Cannot reassign bus on a {trip_status} trip"
        )));
    }

    let target_bus: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT layout_id, status FROM buses WHERE id = $1",
    )
    .bind(req.bus_id)
    .fetch_optional(&mut *tx)
    .await?;

    let (new_layout_id, target_status) = target_bus
        .ok_or_else(|| AppError::NotFound("Target bus not found for this tenant".to_string()))?;
    if target_status != "ACTIVE" {
        return Err(AppError::Conflict(format!(
            "Target bus cannot be assigned because its status is {target_status}"
        )));
    }

    if current_bus_id == req.bus_id {
        let inventory_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM seat_availability WHERE trip_id = $1",
        )
        .bind(trip_id)
        .fetch_one(&mut *tx)
        .await?;
        let trip = fetch_trip_dto(&mut tx, trip_id).await?;
        tx.commit().await?;
        return Ok(AssignTripBusResponse {
            trip,
            layout_changed: false,
            remapped_tickets: 0,
            inventory_rows_count: inventory_count as usize,
        });
    }

    if old_layout_id == new_layout_id {
        sqlx::query("UPDATE trips SET bus_id = $2 WHERE id = $1")
            .bind(trip_id)
            .bind(req.bus_id)
            .execute(&mut *tx)
            .await?;

        let inventory_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM seat_availability WHERE trip_id = $1",
        )
        .bind(trip_id)
        .fetch_one(&mut *tx)
        .await?;
        let trip = fetch_trip_dto(&mut tx, trip_id).await?;
        tx.commit().await?;
        return Ok(AssignTripBusResponse {
            trip,
            layout_changed: false,
            remapped_tickets: 0,
            inventory_rows_count: inventory_count as usize,
        });
    }

    #[derive(FromRow)]
    struct OccupiedSegmentRow {
        seat_number: String,
        segment_seq: i32,
        status: String,
        hold_id: Option<Uuid>,
        expires_at: Option<DateTime<Utc>>,
        block_reason: Option<String>,
    }

    // Lock existing inventory rows for this trip before remapping
    let _locked_ids: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM seat_availability WHERE trip_id = $1 FOR UPDATE",
    )
    .bind(trip_id)
    .fetch_all(&mut *tx)
    .await?;

    let occupied_segments: Vec<OccupiedSegmentRow> = sqlx::query_as(
        r#"
        SELECT s.seat_number, sa.segment_seq, sa.status, sa.hold_id, sa.expires_at, sa.block_reason
        FROM seat_availability sa
        JOIN seats s ON s.id = sa.seat_id
        WHERE sa.trip_id = $1
          AND (
              sa.status IN ('BOOKED', 'BLOCKED')
              OR (sa.status = 'LOCKED' AND sa.expires_at > NOW())
          )
        "#,
    )
    .bind(trip_id)
    .fetch_all(&mut *tx)
    .await?;

    let active_tickets: Vec<(Uuid, String)> = sqlx::query_as(
        r#"
        SELECT tk.id, s.seat_number
        FROM tickets tk
        JOIN bookings b ON b.id = tk.booking_id
        JOIN seats s ON s.id = tk.seat_id
        WHERE b.trip_id = $1
          AND b.status IN ('PENDING_PAYMENT', 'CONFIRMED')
          AND tk.boarding_status <> 'CANCELLED'
        "#,
    )
    .bind(trip_id)
    .fetch_all(&mut *tx)
    .await?;

    let has_occupied = !occupied_segments.is_empty() || !active_tickets.is_empty();
    if has_occupied && req.remap_seats_by_number == Some(false) {
        return Err(AppError::Conflict(
            "Cannot swap to a bus with a different seat layout while seats are booked, locked, or blocked"
                .to_string(),
        ));
    }

    let new_seats: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, seat_number FROM seats WHERE layout_id = $1 AND is_bookable = TRUE",
    )
    .bind(new_layout_id)
    .fetch_all(&mut *tx)
    .await?;
    let new_seat_by_number: HashMap<String, Uuid> = new_seats
        .into_iter()
        .map(|(id, num)| (num, id))
        .collect();

    if has_occupied {
        let mut missing = Vec::new();
        for seg in &occupied_segments {
            if !new_seat_by_number.contains_key(&seg.seat_number) && !missing.contains(&seg.seat_number) {
                missing.push(seg.seat_number.clone());
            }
        }
        for (_, seat_num) in &active_tickets {
            if !new_seat_by_number.contains_key(seat_num) && !missing.contains(seat_num) {
                missing.push(seat_num.clone());
            }
        }
        if !missing.is_empty() {
            missing.sort();
            return Err(AppError::Conflict(format!(
                "Cannot swap bus: occupied seat numbers {:?} do not exist on the target bus layout",
                missing
            )));
        }
    }

    let mut remapped_tickets = 0usize;
    for (ticket_id, seat_num) in active_tickets {
        let new_seat_id = new_seat_by_number[&seat_num];
        sqlx::query("UPDATE tickets SET seat_id = $2, updated_at = NOW() WHERE id = $1")
            .bind(ticket_id)
            .bind(new_seat_id)
            .execute(&mut *tx)
            .await?;
        remapped_tickets += 1;
    }

    let stop_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM trip_stops WHERE trip_id = $1")
            .bind(trip_id)
            .fetch_one(&mut *tx)
            .await?;
    let segments_count = (stop_count - 1).max(1) as i32;

    sqlx::query("DELETE FROM seat_availability WHERE trip_id = $1")
        .bind(trip_id)
        .execute(&mut *tx)
        .await?;

    sqlx::query("UPDATE trips SET bus_id = $2 WHERE id = $1")
        .bind(trip_id)
        .bind(req.bus_id)
        .execute(&mut *tx)
        .await?;

    let inserted = sqlx::query(
        r#"
        INSERT INTO seat_availability (tenant_id, trip_id, seat_id, segment_seq, status)
        SELECT $1, $2, s.id, seg.seq, 'AVAILABLE'
        FROM seats s
        CROSS JOIN generate_series(1, $3::int) AS seg(seq)
        WHERE s.layout_id = $4 AND s.is_bookable = TRUE
        "#,
    )
    .bind(tenant_id)
    .bind(trip_id)
    .bind(segments_count)
    .bind(new_layout_id)
    .execute(&mut *tx)
    .await?;

    for seg in occupied_segments {
        let new_seat_id = new_seat_by_number[&seg.seat_number];
        sqlx::query(
            r#"
            UPDATE seat_availability
            SET status = $4,
                hold_id = $5,
                expires_at = $6,
                block_reason = $7
            WHERE trip_id = $1 AND seat_id = $2 AND segment_seq = $3
            "#,
        )
        .bind(trip_id)
        .bind(new_seat_id)
        .bind(seg.segment_seq)
        .bind(&seg.status)
        .bind(seg.hold_id)
        .bind(seg.expires_at)
        .bind(&seg.block_reason)
        .execute(&mut *tx)
        .await?;
    }

    let trip = fetch_trip_dto(&mut tx, trip_id).await?;
    tx.commit().await?;
    Ok(AssignTripBusResponse {
        trip,
        layout_changed: true,
        remapped_tickets,
        inventory_rows_count: inserted.rows_affected() as usize,
    })
}

pub(crate) fn parse_role(role_str: &str) -> AppResult<Role> {
    serde_json::from_value(serde_json::Value::String(role_str.to_string()))
        .map_err(|_| AppError::Internal("Unknown membership role".to_string()))
}

pub async fn create_staff_member(
    pool: &PgPool,
    tenant_id: Uuid,
    req: CreateStaffRequest,
) -> AppResult<StaffMemberDto> {
    if matches!(req.role, Role::Passenger | Role::PlatformAdmin) {
        return Err(AppError::Validation(
            "Staff role cannot be PASSENGER or PLATFORM_ADMIN".to_string(),
        ));
    }
    let email = req.email.trim().to_lowercase();
    let full_name = req.full_name.trim().to_string();
    if email.is_empty() || full_name.is_empty() || req.password.len() < 8 {
        return Err(AppError::Validation(
            "Valid email, full_name, and password (min 8 chars) are required".to_string(),
        ));
    }

    let password_hash = hash_password(&req.password)?;
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    let user_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO users (email, phone, full_name, password_hash)
        VALUES ($1, $2, $3, $4)
        RETURNING id
        "#,
    )
    .bind(&email)
    .bind(&req.phone)
    .bind(&full_name)
    .bind(&password_hash)
    .fetch_one(&mut *tx)
    .await?;

    let created_at: DateTime<Utc> = sqlx::query_scalar(
        r#"
        INSERT INTO tenant_memberships (tenant_id, user_id, role)
        VALUES ($1, $2, $3)
        RETURNING created_at
        "#,
    )
    .bind(tenant_id)
    .bind(user_id)
    .bind(req.role.as_db_str())
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(StaffMemberDto {
        user_id,
        email,
        full_name,
        phone: req.phone,
        role: req.role,
        is_active: true,
        created_at,
    })
}

pub async fn list_staff_members(
    pool: &PgPool,
    tenant_id: Uuid,
    role: Option<Role>,
) -> AppResult<Vec<StaffMemberDto>> {
    #[derive(FromRow)]
    struct RawStaffRow {
        user_id: Uuid,
        email: String,
        full_name: String,
        phone: Option<String>,
        role: String,
        is_active: bool,
        created_at: DateTime<Utc>,
    }

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let role_filter = role.map(|r| r.as_db_str().to_string());

    let rows: Vec<RawStaffRow> = sqlx::query_as(
        r#"
        SELECT u.id AS user_id, u.email, u.full_name, u.phone, tm.role, tm.is_active, tm.created_at
        FROM tenant_memberships tm
        JOIN users u ON u.id = tm.user_id
        WHERE tm.role <> 'PASSENGER'
          AND u.deleted_at IS NULL
          AND ($1::text IS NULL OR tm.role = $1)
        ORDER BY tm.created_at DESC
        "#,
    )
    .bind(role_filter)
    .fetch_all(&mut *tx)
    .await?;

    tx.commit().await?;

    rows.into_iter()
        .map(|r| {
            Ok(StaffMemberDto {
                user_id: r.user_id,
                email: r.email,
                full_name: r.full_name,
                phone: r.phone,
                role: parse_role(&r.role)?,
                is_active: r.is_active,
                created_at: r.created_at,
            })
        })
        .collect()
}

pub async fn update_staff_member(
    pool: &PgPool,
    tenant_id: Uuid,
    user_id: Uuid,
    req: UpdateStaffRequest,
) -> AppResult<StaffMemberDto> {
    if matches!(req.role, Some(Role::Passenger | Role::PlatformAdmin)) {
        return Err(AppError::Validation(
            "Staff role cannot be changed to PASSENGER or PLATFORM_ADMIN".to_string(),
        ));
    }

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    let existing: (String, bool) = sqlx::query_as(
        r#"
        SELECT tm.role, tm.is_active
        FROM tenant_memberships tm
        JOIN users u ON u.id = tm.user_id
        WHERE tm.user_id = $1 AND u.deleted_at IS NULL
        "#,
    )
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Staff member not found".to_string()))?;

    // Guard against removing or deactivating the last active TENANT_OWNER
    let demoting_owner = existing.0 == "TENANT_OWNER"
        && (req.is_active == Some(false)
            || req.role.is_some_and(|r| r != Role::TenantOwner));
    if demoting_owner {
        let other_owners: i64 = sqlx::query_scalar(
            r#"
            SELECT COUNT(*)
            FROM tenant_memberships
            WHERE role = 'TENANT_OWNER' AND is_active = TRUE AND user_id <> $1
            "#,
        )
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await?;
        if other_owners == 0 {
            return Err(AppError::Conflict(
                "Cannot demote or deactivate the last active TENANT_OWNER".to_string(),
            ));
        }
    }

    if req.full_name.is_some() || req.phone.is_some() {
        sqlx::query(
            r#"
            UPDATE users
            SET full_name = COALESCE($2, full_name),
                phone = COALESCE($3, phone),
                updated_at = NOW()
            WHERE id = $1
            "#,
        )
        .bind(user_id)
        .bind(req.full_name.map(|n| n.trim().to_string()))
        .bind(req.phone)
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query(
        r#"
        UPDATE tenant_memberships
        SET role = COALESCE($2, role),
            is_active = COALESCE($3, is_active)
        WHERE user_id = $1
        "#,
    )
    .bind(user_id)
    .bind(req.role.map(|r| r.as_db_str().to_string()))
    .bind(req.is_active)
    .execute(&mut *tx)
    .await?;

    #[derive(FromRow)]
    struct RawStaffRow {
        user_id: Uuid,
        email: String,
        full_name: String,
        phone: Option<String>,
        role: String,
        is_active: bool,
        created_at: DateTime<Utc>,
    }

    let row: RawStaffRow = sqlx::query_as(
        r#"
        SELECT u.id AS user_id, u.email, u.full_name, u.phone, tm.role, tm.is_active, tm.created_at
        FROM tenant_memberships tm
        JOIN users u ON u.id = tm.user_id
        WHERE tm.user_id = $1
        "#,
    )
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(StaffMemberDto {
        user_id: row.user_id,
        email: row.email,
        full_name: row.full_name,
        phone: row.phone,
        role: parse_role(&row.role)?,
        is_active: row.is_active,
        created_at: row.created_at,
    })
}

fn validate_schedule_days(days: &[i16]) -> AppResult<Vec<i16>> {
    if days.is_empty() {
        return Err(AppError::Validation(
            "days_of_week must contain at least one weekday (1=Mon .. 7=Sun)".to_string(),
        ));
    }
    let mut unique = HashSet::with_capacity(days.len());
    let mut normalized = Vec::with_capacity(days.len());
    for &d in days {
        if !(1..=7).contains(&d) {
            return Err(AppError::Validation(
                "days_of_week values must be between 1 (Mon) and 7 (Sun)".to_string(),
            ));
        }
        if unique.insert(d) {
            normalized.push(d);
        }
    }
    normalized.sort_unstable();
    Ok(normalized)
}

async fn fetch_schedule_dto(
    tx: &mut Transaction<'_, Postgres>,
    schedule_id: Uuid,
) -> AppResult<ScheduleDto> {
    sqlx::query_as(
        r#"
        SELECT s.id, s.tenant_id, s.route_id, r.code AS route_code, r.name AS route_name,
               s.bus_id, b.plate_number AS bus_plate, b.bus_class, sl.layout_type,
               b.seat_capacity, s.driver_id, s.co_driver_id, s.conductor_id,
               s.name, s.days_of_week, s.departure_time, s.effective_from, s.effective_until, s.is_active
        FROM schedules s
        JOIN routes r ON r.id = s.route_id
        JOIN buses b ON b.id = s.bus_id
        JOIN seat_layouts sl ON sl.id = b.layout_id
        WHERE s.id = $1
        "#,
    )
    .bind(schedule_id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Schedule not found".to_string()))
}

pub async fn create_schedule(
    pool: &PgPool,
    tenant_id: Uuid,
    req: CreateScheduleRequest,
) -> AppResult<ScheduleDto> {
    let days = validate_schedule_days(&req.days_of_week)?;
    if req.effective_until < req.effective_from {
        return Err(AppError::Validation(
            "effective_until must be on or after effective_from".to_string(),
        ));
    }
    if req.name.trim().is_empty() {
        return Err(AppError::Validation("Schedule name is required".to_string()));
    }

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    verify_trip_references(
        &mut tx,
        req.route_id,
        req.bus_id,
        req.driver_id,
        req.co_driver_id,
        req.conductor_id,
    )
    .await?;

    let schedule_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO schedules (
            tenant_id, route_id, bus_id, driver_id, co_driver_id, conductor_id,
            name, days_of_week, departure_time, effective_from, effective_until
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
        RETURNING id
        "#,
    )
    .bind(tenant_id)
    .bind(req.route_id)
    .bind(req.bus_id)
    .bind(req.driver_id)
    .bind(req.co_driver_id)
    .bind(req.conductor_id)
    .bind(req.name.trim())
    .bind(&days)
    .bind(req.departure_time)
    .bind(req.effective_from)
    .bind(req.effective_until)
    .fetch_one(&mut *tx)
    .await?;

    let schedule = fetch_schedule_dto(&mut tx, schedule_id).await?;
    tx.commit().await?;
    Ok(schedule)
}

pub async fn update_schedule(
    pool: &PgPool,
    tenant_id: Uuid,
    schedule_id: Uuid,
    req: UpdateScheduleRequest,
) -> AppResult<ScheduleDto> {
    let days_opt = match req.days_of_week.as_deref() {
        Some(d) => Some(validate_schedule_days(d)?),
        None => None,
    };

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    let current: (Uuid, Uuid, NaiveDate, NaiveDate) = sqlx::query_as(
        "SELECT route_id, bus_id, effective_from, effective_until FROM schedules WHERE id = $1",
    )
    .bind(schedule_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Schedule not found".to_string()))?;

    let target_route = req.route_id.unwrap_or(current.0);
    let target_bus = req.bus_id.unwrap_or(current.1);
    let eff_from = req.effective_from.unwrap_or(current.2);
    let eff_until = req.effective_until.unwrap_or(current.3);
    if eff_until < eff_from {
        return Err(AppError::Validation(
            "effective_until must be on or after effective_from".to_string(),
        ));
    }

    if req.route_id.is_some()
        || req.bus_id.is_some()
        || req.driver_id.is_some()
        || req.co_driver_id.is_some()
        || req.conductor_id.is_some()
    {
        verify_trip_references(
            &mut tx,
            target_route,
            target_bus,
            req.driver_id,
            req.co_driver_id,
            req.conductor_id,
        )
        .await?;
    }

    sqlx::query(
        r#"
        UPDATE schedules
        SET route_id = COALESCE($2, route_id),
            bus_id = COALESCE($3, bus_id),
            driver_id = COALESCE($4, driver_id),
            co_driver_id = COALESCE($5, co_driver_id),
            conductor_id = COALESCE($6, conductor_id),
            name = COALESCE($7, name),
            days_of_week = COALESCE($8, days_of_week),
            departure_time = COALESCE($9, departure_time),
            effective_from = COALESCE($10, effective_from),
            effective_until = COALESCE($11, effective_until),
            is_active = COALESCE($12, is_active)
        WHERE id = $1
        "#,
    )
    .bind(schedule_id)
    .bind(req.route_id)
    .bind(req.bus_id)
    .bind(req.driver_id)
    .bind(req.co_driver_id)
    .bind(req.conductor_id)
    .bind(req.name.map(|n| n.trim().to_string()))
    .bind(days_opt)
    .bind(req.departure_time)
    .bind(req.effective_from)
    .bind(req.effective_until)
    .bind(req.is_active)
    .execute(&mut *tx)
    .await?;

    let schedule = fetch_schedule_dto(&mut tx, schedule_id).await?;
    tx.commit().await?;
    Ok(schedule)
}

pub async fn list_schedules(pool: &PgPool, tenant_id: Uuid) -> AppResult<Vec<ScheduleDto>> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let schedules: Vec<ScheduleDto> = sqlx::query_as(
        r#"
        SELECT s.id, s.tenant_id, s.route_id, r.code AS route_code, r.name AS route_name,
               s.bus_id, b.plate_number AS bus_plate, b.bus_class, sl.layout_type,
               b.seat_capacity, s.driver_id, s.co_driver_id, s.conductor_id,
               s.name, s.days_of_week, s.departure_time, s.effective_from, s.effective_until, s.is_active
        FROM schedules s
        JOIN routes r ON r.id = s.route_id
        JOIN buses b ON b.id = s.bus_id
        JOIN seat_layouts sl ON sl.id = b.layout_id
        ORDER BY s.created_at DESC
        "#,
    )
    .fetch_all(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(schedules)
}

pub async fn delete_schedule(pool: &PgPool, tenant_id: Uuid, schedule_id: Uuid) -> AppResult<()> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let res = sqlx::query("DELETE FROM schedules WHERE id = $1")
        .bind(schedule_id)
        .execute(&mut *tx)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound("Schedule not found".to_string()));
    }
    tx.commit().await?;
    Ok(())
}

/// Materializes concrete trips (and `trip_stops` + `seat_availability`) for a schedule
/// across `[from_date, to_date]` clamped to the schedule's effective date window.
/// Skips dates that already have a trip on the same route, bus, and departure timestamp.
pub async fn generate_trips_from_schedule(
    pool: &PgPool,
    tenant_id: Uuid,
    schedule_id: Uuid,
    req: GenerateTripsRequest,
) -> AppResult<GenerateTripsResponse> {
    if req.to_date < req.from_date {
        return Err(AppError::Validation(
            "to_date must be on or after from_date".to_string(),
        ));
    }
    if (req.to_date - req.from_date).num_days() > 90 {
        return Err(AppError::Validation(
            "Cannot generate more than 90 days of trips in one request".to_string(),
        ));
    }

    #[derive(FromRow)]
    struct ScheduleRow {
        route_id: Uuid,
        bus_id: Uuid,
        driver_id: Option<Uuid>,
        co_driver_id: Option<Uuid>,
        conductor_id: Option<Uuid>,
        days_of_week: Vec<i16>,
        departure_time: NaiveTime,
        effective_from: NaiveDate,
        effective_until: NaiveDate,
        is_active: bool,
    }

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let sched: ScheduleRow = sqlx::query_as(
        r#"
        SELECT route_id, bus_id, driver_id, co_driver_id, conductor_id,
               days_of_week, departure_time, effective_from, effective_until, is_active
        FROM schedules
        WHERE id = $1
        "#,
    )
    .bind(schedule_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Schedule not found".to_string()))?;

    if !sched.is_active {
        return Err(AppError::Conflict("Schedule is inactive".to_string()));
    }

    let start = req.from_date.max(sched.effective_from);
    let end = req.to_date.min(sched.effective_until);
    let mut trip_ids = Vec::new();
    let mut skipped_existing = 0usize;

    let mut cursor = start;
    while cursor <= end {
        let iso_day = cursor.weekday().number_from_monday() as i16;
        if sched.days_of_week.contains(&iso_day) {
            let departure_at =
                DateTime::<Utc>::from_naive_utc_and_offset(cursor.and_time(sched.departure_time), Utc);

            let already_exists: bool = sqlx::query_scalar(
                r#"
                SELECT EXISTS(
                    SELECT 1 FROM trips
                    WHERE route_id = $1 AND bus_id = $2 AND departure_at = $3
                      AND status <> 'CANCELLED'
                )
                "#,
            )
            .bind(sched.route_id)
            .bind(sched.bus_id)
            .bind(departure_at)
            .fetch_one(&mut *tx)
            .await?;

            if already_exists {
                skipped_existing += 1;
            } else {
                let created = materialize_trip_in_tx(
                    &mut tx,
                    tenant_id,
                    sched.route_id,
                    sched.bus_id,
                    sched.driver_id,
                    sched.co_driver_id,
                    sched.conductor_id,
                    departure_at,
                )
                .await?;
                trip_ids.push(created.trip_id);
            }
        }
        cursor += Duration::days(1);
    }

    tx.commit().await?;

    Ok(GenerateTripsResponse {
        schedule_id,
        trips_created: trip_ids.len(),
        skipped_existing,
        trip_ids,
    })
}

/// Blocks specific seats on a trip (e.g., reserved for relief crew or VIPs) across `[from_stop_seq, to_stop_seq)`.
pub async fn block_trip_seats(
    pool: &PgPool,
    tenant_id: Uuid,
    trip_id: Uuid,
    req: SeatBlockRequest,
) -> AppResult<SeatBlockResponse> {
    if req.seat_ids.is_empty() || req.from_stop_seq >= req.to_stop_seq {
        return Err(AppError::Validation(
            "Provide at least one seat_id and valid stop sequence range".to_string(),
        ));
    }

    let expected_segments = (req.to_stop_seq - req.from_stop_seq) as usize;
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let now = Utc::now();
    let mut segments_updated = 0usize;

    for seat_id in &req.seat_ids {
        let rows: Vec<(String, Option<DateTime<Utc>>)> = sqlx::query_as(
            r#"
            SELECT status, expires_at
            FROM seat_availability
            WHERE trip_id = $1 AND seat_id = $2
              AND segment_seq >= $3 AND segment_seq < $4
            FOR UPDATE
            "#,
        )
        .bind(trip_id)
        .bind(seat_id)
        .bind(req.from_stop_seq)
        .bind(req.to_stop_seq)
        .fetch_all(&mut *tx)
        .await?;

        if rows.len() != expected_segments {
            return Err(AppError::NotFound(
                "Trip or seat inventory missing for requested segment range".to_string(),
            ));
        }

        let can_block = rows.iter().all(|(status, exp)| {
            status == "AVAILABLE" || (status == "LOCKED" && exp.is_some_and(|t| t <= now))
        });
        if !can_block {
            return Err(AppError::Conflict(
                "One or more seats are already booked, locked, or blocked".to_string(),
            ));
        }

        let res = sqlx::query(
            r#"
            UPDATE seat_availability
            SET status = 'BLOCKED',
                hold_id = NULL,
                expires_at = NULL,
                block_reason = $5
            WHERE trip_id = $1 AND seat_id = $2
              AND segment_seq >= $3 AND segment_seq < $4
            "#,
        )
        .bind(trip_id)
        .bind(seat_id)
        .bind(req.from_stop_seq)
        .bind(req.to_stop_seq)
        .bind(&req.reason)
        .execute(&mut *tx)
        .await?;
        segments_updated += res.rows_affected() as usize;
    }

    tx.commit().await?;

    Ok(SeatBlockResponse {
        trip_id,
        seats_affected: req.seat_ids.len(),
        segments_updated,
    })
}

/// Releases previously blocked seats back to `AVAILABLE`.
pub async fn unblock_trip_seats(
    pool: &PgPool,
    tenant_id: Uuid,
    trip_id: Uuid,
    req: SeatBlockRequest,
) -> AppResult<SeatBlockResponse> {
    if req.seat_ids.is_empty() || req.from_stop_seq >= req.to_stop_seq {
        return Err(AppError::Validation(
            "Provide at least one seat_id and valid stop sequence range".to_string(),
        ));
    }

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let res = sqlx::query(
        r#"
        UPDATE seat_availability
        SET status = 'AVAILABLE',
            block_reason = NULL
        WHERE trip_id = $1
          AND seat_id = ANY($2)
          AND segment_seq >= $3 AND segment_seq < $4
          AND status = 'BLOCKED'
        "#,
    )
    .bind(trip_id)
    .bind(&req.seat_ids)
    .bind(req.from_stop_seq)
    .bind(req.to_stop_seq)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(SeatBlockResponse {
        trip_id,
        seats_affected: req.seat_ids.len(),
        segments_updated: res.rows_affected() as usize,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_stop(seq: i32) -> RouteStopInput {
        RouteStopInput {
            stop_id: Uuid::new_v4(),
            stop_sequence: seq,
            distance_from_start_km: f64::from(seq - 1) * 50.0,
            offset_minutes: (seq - 1) * 45,
            dwell_minutes: Some(5),
            fare_from_start_minor: i64::from(seq - 1) * 2500,
        }
    }

    #[test]
    fn coordinate_validation_rejects_out_of_range_and_non_finite() {
        assert!(validate_coordinates(5.6037, -0.1870).is_ok());
        assert!(validate_coordinates(91.0, 0.0).is_err());
        assert!(validate_coordinates(0.0, -181.0).is_err());
        assert!(validate_coordinates(f64::NAN, 0.0).is_err());
    }

    #[test]
    fn route_stop_validation_requires_contiguous_sequences_and_valid_values() {
        assert!(validate_route_stops(&[sample_stop(1), sample_stop(2)]).is_ok());
        assert!(validate_route_stops(&[sample_stop(1)]).is_err());
        assert!(validate_route_stops(&[sample_stop(1), sample_stop(3)]).is_err());
        assert!(validate_route_stops(&[sample_stop(1), sample_stop(1)]).is_err());
    }

    #[test]
    fn schedule_days_validation_dedups_and_rejects_invalid_weekdays() {
        assert_eq!(validate_schedule_days(&[5, 1, 3, 1]).unwrap(), vec![1, 3, 5]);
        assert!(validate_schedule_days(&[]).is_err());
        assert!(validate_schedule_days(&[0]).is_err());
        assert!(validate_schedule_days(&[8]).is_err());
    }

    #[test]
    fn preset_layout_builds_2_plus_1_executive_and_2_plus_2_normal() {
        let exec = build_preset_layout(&GenerateSeatLayoutPresetRequest {
            name: "Executive 2+1".to_string(),
            preset: "2+1".to_string(),
            bus_class: None,
            passenger_rows: 10,
            decks_count: None,
            include_driver_row: Some(true),
            include_rear_restroom: Some(false),
            rear_full_row: Some(false),
            vip_front_rows: Some(2),
            vip_seat_tier: None,
            vip_price_multiplier: Some(1.30),
            window_price_multiplier: None,
            seat_numbering: None,
            layout_meta: None,
        })
        .expect("2+1 executive layout");

        assert_eq!(exec.layout_type, "2+1");
        assert_eq!(exec.bus_class, "EXECUTIVE");
        assert_eq!(exec.cols_count, 4); // 2 left + aisle + 1 right
        assert_eq!(exec.aisle_col, 2);
        assert_eq!(exec.rows_count, 11); // driver row + 10 passenger rows
        assert_eq!(exec.seats.len(), 30);
        // First passenger row: 1A (WINDOW), 1B (AISLE), 1C (SINGLE)
        assert_eq!(exec.seats[0].seat_number, "1A");
        assert_eq!(exec.seats[0].seat_position, "WINDOW");
        assert_eq!(exec.seats[0].seat_tier.as_deref(), Some("VIP"));
        assert_eq!(exec.seats[1].seat_number, "1B");
        assert_eq!(exec.seats[1].seat_position, "AISLE");
        assert_eq!(exec.seats[2].seat_number, "1C");
        assert_eq!(exec.seats[2].seat_position, "SINGLE");
        assert!(exec.grid_cells.iter().any(|c| c.cell_type == "DRIVER"));
        assert!(exec.grid_cells.iter().any(|c| c.cell_type == "DOOR"));

        let normal = build_preset_layout(&GenerateSeatLayoutPresetRequest {
            name: "Normal 2+2".to_string(),
            preset: "2+2".to_string(),
            bus_class: None,
            passenger_rows: 12,
            decks_count: None,
            include_driver_row: Some(true),
            include_rear_restroom: Some(false),
            rear_full_row: Some(true),
            vip_front_rows: None,
            vip_seat_tier: None,
            vip_price_multiplier: None,
            window_price_multiplier: None,
            seat_numbering: Some("SEQUENTIAL".to_string()),
            layout_meta: None,
        })
        .expect("2+2 normal layout");

        assert_eq!(normal.layout_type, "2+2");
        assert_eq!(normal.bus_class, "NORMAL");
        assert_eq!(normal.cols_count, 5); // 2 left + aisle + 2 right
        assert_eq!(normal.aisle_col, 2);
        assert_eq!(normal.seats.len(), 49); // 11*4 + 5-across rear row
        assert_eq!(normal.seats[0].seat_number, "1");
        assert_eq!(normal.seats[48].seat_number, "49");
    }
}
