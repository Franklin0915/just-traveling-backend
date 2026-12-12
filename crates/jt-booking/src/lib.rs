pub mod passenger_service;

pub use passenger_service::{
    cancel_passenger_booking, checkout_booking, create_or_get_share_link, evaluate_refund_percent,
    get_passenger_booking_detail, get_public_trip_detail, get_public_trip_reviews,
    get_shared_trip_view, list_active_tenant_ids, list_passenger_bookings, list_passenger_reviews,
    list_public_destinations, quote_booking, reschedule_passenger_booking,
    resolve_passenger_booking_tenant, resolve_passenger_ticket_tenant, resolve_public_trip_tenant,
    revoke_share_link, search_trips_across_operators, submit_trip_review, AppliedPromoDto,
    CheckoutBookingRequest, CheckoutBookingResponse, DestinationCityDto,
    PassengerBookingDetailDto, PassengerBookingSummaryDto, PassengerCancelRequest,
    PassengerCancelResponse, PassengerTicketDetailDto, PublicReviewItemDto, PublicTripDetailDto,
    PublicTripStopDto, PublicTripTicketTypeDto, QuoteBookingRequest, QuoteBookingResponse,
    QuoteSeatBreakdown, QuoteSeatInput, RescheduleBookingRequest, RescheduleBookingResponse,
    ShareTripResponse, SharedTripStopDto, SharedTripViewDto, SubmitTripReviewRequest,
    TripAddonPricingDto, TripReviewDto, TripReviewsSummaryDto,
};

use chrono::{DateTime, Duration, NaiveDate, Utc};
use jt_core::{sign_qr_payload, verify_qr_payload, AppError, AppResult, TicketQrPayload};
use jt_db::begin_tenant_tx;
use rand::Rng;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool, Postgres, Transaction};
use std::collections::HashSet;
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct SearchTripsParams {
    pub from_city: String,
    pub to_city: String,
    pub date: NaiveDate,
    #[serde(default)]
    pub bus_class: Option<String>,
    #[serde(default)]
    pub amenities: Option<Vec<String>>,
    #[serde(default)]
    pub min_seats: Option<i64>,
    #[serde(default)]
    pub max_fare_minor: Option<i64>,
    #[serde(default)]
    pub sort_by: Option<String>, // DEPARTURE_ASC, FARE_ASC, FARE_DESC, DURATION_ASC
}

#[derive(Debug, Clone, Serialize, FromRow, ToSchema)]
pub struct TripSearchItem {
    pub trip_id: Uuid,
    pub tenant_id: Uuid,
    pub operator_name: String,
    pub operator_slug: String,
    pub operator_verified: bool,
    pub currency: String,
    pub route_name: String,
    pub bus_plate: String,
    pub bus_class: String,
    pub layout_type: String,
    pub seat_capacity: i32,
    pub class_fare_multiplier: f64,
    pub amenities: Vec<String>,
    pub from_stop_seq: i32,
    pub from_stop_name: String,
    pub from_city: String,
    pub to_stop_seq: i32,
    pub to_stop_name: String,
    pub to_city: String,
    pub departure_at: DateTime<Utc>,
    pub estimated_arrival: Option<DateTime<Utc>>,
    pub duration_minutes: Option<i64>,
    pub base_segment_fare_minor: i64,
    pub available_seats_count: i64,
    pub average_rating: Option<f64>,
    pub review_count: i64,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SeatMapItem {
    pub seat_id: Uuid,
    pub seat_number: String,
    pub deck: i16,
    pub row_idx: i16,
    pub col_idx: i16,
    pub seat_position: String,
    pub seat_tier: String,
    pub gender_restriction: String,
    pub price_multiplier: f64,
    pub is_bookable: bool,
    pub availability: String, // AVAILABLE, LOCKED, BOOKED, BLOCKED
    pub estimated_fare_minor: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TripSeatGridResponse {
    pub trip_id: Uuid,
    pub bus_id: Uuid,
    pub bus_plate: String,
    pub bus_class: String,
    pub layout_id: Uuid,
    pub layout_name: String,
    pub layout_type: String,
    pub aisle_col: Option<i32>,
    pub rows_count: i32,
    pub cols_count: i32,
    pub decks_count: i32,
    pub class_fare_multiplier: f64,
    pub base_segment_fare_minor: i64,
    pub grid_cells: serde_json::Value,
    pub seats: Vec<SeatMapItem>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SeatPassengerInput {
    pub seat_id: Uuid,
    pub passenger_name: String,
    pub passenger_phone: Option<String>,
    pub ticket_type_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct LockSeatsRequest {
    pub trip_id: Uuid,
    pub from_stop_seq: i32,
    pub to_stop_seq: i32,
    pub seats: Vec<SeatPassengerInput>,
    pub channel: Option<String>, // APP, WEB, TERMINAL_POS
    pub ticket_template_id: Option<Uuid>,
    pub notes: Option<String>,
    #[serde(default)]
    pub promo_code: Option<String>,
    #[serde(default)]
    pub extra_luggage_bags: Option<i32>,
    #[serde(default)]
    pub flexi_ticket: Option<bool>,
    #[serde(default)]
    pub idempotency_key: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LockSeatsResponse {
    pub booking_id: Uuid,
    pub hold_id: Uuid,
    pub pnr: String,
    pub expires_at: DateTime<Utc>,
    pub subtotal_minor: i64,
    pub luggage_bags_extra: i32,
    pub luggage_fee_minor: i64,
    pub flexi_ticket: bool,
    pub flexi_fee_minor: i64,
    pub discount_minor: i64,
    pub total_amount_minor: i64,
    pub currency: String,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct IssuedTicketDto {
    pub ticket_id: Uuid,
    pub ticket_number: Option<String>,
    pub seat_id: Uuid,
    pub passenger_name: String,
    pub fare_minor: i64,
    pub qr_payload: String,
    pub qr_signature: String,
    pub boarding_status: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ConfirmBookingResponse {
    pub booking_id: Uuid,
    pub pnr: String,
    pub status: String,
    pub tickets: Vec<IssuedTicketDto>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct PosBookingRequest {
    pub trip_id: Uuid,
    pub from_stop_seq: i32,
    pub to_stop_seq: i32,
    pub seats: Vec<SeatPassengerInput>,
    pub ticket_template_id: Option<Uuid>,
    pub notes: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PosBookingResponse {
    pub booking_id: Uuid,
    pub pnr: String,
    pub status: String,
    pub total_amount_minor: i64,
    pub currency: String,
    pub tickets: Vec<IssuedTicketDto>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ValidateTicketRequest {
    pub trip_id: Uuid,
    pub qr_payload: String,
    pub qr_signature: String,
    pub current_stop_seq: Option<i32>,
    pub idempotency_key: Option<String>,
    pub scanned_at: Option<DateTime<Utc>>,
    pub offline_synced: Option<bool>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ValidateTicketResponse {
    pub ticket_id: Uuid,
    pub seat_number: String,
    pub boarding_status: String,
    pub already_boarded: bool,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ManifestTicketItem {
    pub ticket_id: Uuid,
    pub pnr: String,
    pub seat_number: String,
    pub passenger_name: String,
    pub passenger_phone: Option<String>,
    pub from_stop_seq: i32,
    pub to_stop_seq: i32,
    pub boarding_status: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OfflineManifestResponse {
    pub trip_id: Uuid,
    pub tenant_id: Uuid,
    pub tenant_public_key_ed25519_hex: String,
    pub generated_at: DateTime<Utc>,
    pub tickets: Vec<ManifestTicketItem>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OfflineSyncResultItem {
    pub ticket_id: Option<Uuid>,
    pub ok: bool,
    pub error: Option<String>,
}

pub(crate) fn generate_prefixed_code(prefix: &str, rand_len: usize) -> String {
    const CHARS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut rng = rand::thread_rng();
    let suffix: String = (0..rand_len)
        .map(|_| CHARS[rng.gen_range(0..CHARS.len())] as char)
        .collect();
    let clean: String = prefix
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(5)
        .collect::<String>()
        .to_uppercase();
    let p = if clean.is_empty() { "JT".to_string() } else { clean };
    format!("{p}-{suffix}")
}

#[derive(Debug, Clone)]
pub(crate) struct PricingAddonsConfig {
    pub extra_luggage_fee_minor: i64,
    pub flexi_fee_percent: i64,
    pub flexi_fee_fixed_minor: Option<i64>,
}

pub(crate) fn parse_pricing_addons(pricing_rules: &serde_json::Value) -> PricingAddonsConfig {
    let extra_luggage_fee_minor = pricing_rules
        .get("extra_luggage_fee_minor")
        .and_then(|v| v.as_i64())
        .filter(|&v| v >= 0)
        .unwrap_or(2500);

    let flexi_fee_percent = pricing_rules
        .get("flexi_fee_percent")
        .and_then(|v| v.as_i64())
        .filter(|&v| (0..=100).contains(&v))
        .unwrap_or(10);

    let flexi_fee_fixed_minor = pricing_rules
        .get("flexi_fee_minor")
        .and_then(|v| v.as_i64())
        .filter(|&v| v >= 0);

    PricingAddonsConfig {
        extra_luggage_fee_minor,
        flexi_fee_percent,
        flexi_fee_fixed_minor,
    }
}

pub(crate) fn compute_seat_fare_minor(
    raw_base_fare_minor: i64,
    class_fare_mult: f64,
    seat_mult: f64,
    type_mult: f64,
    type_discount: i64,
) -> i64 {
    let gross = (raw_base_fare_minor as f64) * class_fare_mult * seat_mult * type_mult;
    (gross.round() as i64 - type_discount).max(0)
}

pub(crate) fn compute_addon_fees(
    subtotal_minor: i64,
    extra_luggage_bags: Option<i32>,
    flexi_ticket: Option<bool>,
    cfg: &PricingAddonsConfig,
) -> AppResult<(i32, i64, bool, i64)> {
    let bags = extra_luggage_bags.unwrap_or(0);
    if !(0..=10).contains(&bags) {
        return Err(AppError::Validation(
            "extra_luggage_bags must be between 0 and 10".to_string(),
        ));
    }
    let luggage_fee_minor = i64::from(bags) * cfg.extra_luggage_fee_minor;
    let is_flexi = flexi_ticket.unwrap_or(false);
    let flexi_fee_minor = if is_flexi {
        match cfg.flexi_fee_fixed_minor {
            Some(fixed) => fixed,
            None => ((subtotal_minor as f64) * (cfg.flexi_fee_percent as f64) / 100.0).round() as i64,
        }
    } else {
        0
    };
    Ok((bags, luggage_fee_minor, is_flexi, flexi_fee_minor))
}

#[derive(Debug, Clone)]
pub(crate) struct ResolvedPromo {
    pub promo_code_id: Uuid,
    pub code: String,
    pub discount_type: String,
    pub discount_value: i64,
    pub discount_minor: i64,
}

pub(crate) async fn resolve_and_apply_promo_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    raw_code: Option<&str>,
    order_before_discount: i64,
    for_update: bool,
) -> AppResult<Option<ResolvedPromo>> {
    let Some(code_trimmed) = raw_code.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let upper = code_trimmed.to_uppercase();

    #[derive(FromRow)]
    struct PromoRow {
        id: Uuid,
        code: String,
        discount_type: String,
        discount_value: i64,
        max_discount_minor: Option<i64>,
        min_order_minor: i64,
        max_uses: Option<i32>,
        used_count: i32,
        valid_from: Option<DateTime<Utc>>,
        valid_until: Option<DateTime<Utc>>,
        is_active: bool,
    }

    let query_sql = if for_update {
        r#"
        SELECT id, code, discount_type, discount_value, max_discount_minor,
               min_order_minor, max_uses, used_count, valid_from, valid_until, is_active
        FROM promo_codes
        WHERE UPPER(code) = $1
        FOR UPDATE
        "#
    } else {
        r#"
        SELECT id, code, discount_type, discount_value, max_discount_minor,
               min_order_minor, max_uses, used_count, valid_from, valid_until, is_active
        FROM promo_codes
        WHERE UPPER(code) = $1
        "#
    };

    let promo: PromoRow = sqlx::query_as(query_sql)
        .bind(&upper)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Promo code '{upper}' not found")))?;

    if !promo.is_active {
        return Err(AppError::Conflict(format!("Promo code '{upper}' is inactive")));
    }
    let now = Utc::now();
    if promo.valid_from.is_some_and(|t| now < t) {
        return Err(AppError::Conflict(format!(
            "Promo code '{upper}' is not yet active"
        )));
    }
    if promo.valid_until.is_some_and(|t| now > t) {
        return Err(AppError::Conflict(format!("Promo code '{upper}' has expired")));
    }
    if promo.max_uses.is_some_and(|max| promo.used_count >= max) {
        return Err(AppError::Conflict(format!(
            "Promo code '{upper}' has reached its usage limit"
        )));
    }
    if order_before_discount < promo.min_order_minor {
        return Err(AppError::Validation(format!(
            "Minimum order of {} minor units required for promo '{upper}'",
            promo.min_order_minor
        )));
    }

    let raw_discount = if promo.discount_type == "PERCENT" {
        ((order_before_discount as f64) * (promo.discount_value as f64) / 100.0).round() as i64
    } else {
        promo.discount_value
    };
    let capped = match promo.max_discount_minor {
        Some(max_d) => raw_discount.min(max_d),
        None => raw_discount,
    };
    let discount_minor = capped.max(0).min(order_before_discount);

    Ok(Some(ResolvedPromo {
        promo_code_id: promo.id,
        code: promo.code,
        discount_type: promo.discount_type,
        discount_value: promo.discount_value,
        discount_minor,
    }))
}

pub(crate) async fn search_trips_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    params: &SearchTripsParams,
) -> AppResult<Vec<TripSearchItem>> {
    let rows: Vec<TripSearchItem> = sqlx::query_as(
        r#"
        SELECT
            t.id AS trip_id,
            t.tenant_id,
            tn.name AS operator_name,
            tn.slug AS operator_slug,
            (tn.verification_status = 'VERIFIED') AS operator_verified,
            tc.currency,
            r.name AS route_name,
            b.plate_number AS bus_plate,
            b.bus_class,
            sl.layout_type,
            b.seat_capacity,
            COALESCE(rba.fare_multiplier_override, b.class_fare_multiplier)::float8 AS class_fare_multiplier,
            b.amenities,
            ts_from.stop_sequence AS from_stop_seq,
            s_from.name AS from_stop_name,
            s_from.city AS from_city,
            ts_to.stop_sequence AS to_stop_seq,
            s_to.name AS to_stop_name,
            s_to.city AS to_city,
            ts_from.planned_departure AS departure_at,
            COALESCE(ts_to.estimated_arrival, ts_to.planned_arrival) AS estimated_arrival,
            (EXTRACT(EPOCH FROM (COALESCE(ts_to.estimated_arrival, ts_to.planned_arrival) - ts_from.planned_departure))::bigint / 60) AS duration_minutes,
            ROUND(
                GREATEST(rs_to.fare_from_start_minor - rs_from.fare_from_start_minor, 0)::numeric
                * COALESCE(rba.fare_multiplier_override, b.class_fare_multiplier, 1.00)
            )::bigint AS base_segment_fare_minor,
            (
                SELECT COUNT(*)
                FROM seats st
                WHERE st.layout_id = b.layout_id
                  AND st.is_bookable = TRUE
                  AND NOT EXISTS (
                      SELECT 1
                      FROM seat_availability sa
                      WHERE sa.trip_id = t.id
                        AND sa.seat_id = st.id
                        AND sa.segment_seq >= ts_from.stop_sequence
                        AND sa.segment_seq < ts_to.stop_sequence
                        AND (
                            sa.status IN ('BOOKED', 'BLOCKED')
                            OR (sa.status = 'LOCKED' AND sa.expires_at > NOW())
                        )
                  )
            ) AS available_seats_count,
            (SELECT AVG(tr.overall_rating)::float8
             FROM trip_reviews tr
             WHERE tr.tenant_id = t.tenant_id AND tr.trip_id = t.id) AS average_rating,
            (SELECT COUNT(*)
             FROM trip_reviews tr
             WHERE tr.tenant_id = t.tenant_id AND tr.trip_id = t.id) AS review_count
        FROM trips t
        JOIN tenants tn ON tn.id = t.tenant_id
        JOIN tenant_configs tc ON tc.tenant_id = t.tenant_id
        JOIN routes r ON r.id = t.route_id
        JOIN buses b ON b.id = t.bus_id
        JOIN seat_layouts sl ON sl.id = b.layout_id
        LEFT JOIN route_bus_assignments rba ON rba.route_id = r.id AND rba.bus_id = b.id
        JOIN trip_stops ts_from ON ts_from.trip_id = t.id
        JOIN stops s_from ON s_from.id = ts_from.stop_id
        JOIN trip_stops ts_to ON ts_to.trip_id = t.id
        JOIN stops s_to ON s_to.id = ts_to.stop_id
        JOIN route_stops rs_from ON rs_from.route_id = r.id AND rs_from.stop_sequence = ts_from.stop_sequence
        JOIN route_stops rs_to ON rs_to.route_id = r.id AND rs_to.stop_sequence = ts_to.stop_sequence
        WHERE tn.status = 'ACTIVE'
          AND t.status IN ('SCHEDULED', 'BOARDING')
          AND LOWER(s_from.city) = LOWER($1)
          AND LOWER(s_to.city) = LOWER($2)
          AND ts_from.stop_sequence < ts_to.stop_sequence
          AND (ts_from.planned_departure AT TIME ZONE 'UTC')::date = $3
        ORDER BY ts_from.planned_departure ASC
        "#,
    )
    .bind(params.from_city.trim())
    .bind(params.to_city.trim())
    .bind(params.date)
    .fetch_all(&mut **tx)
    .await?;

    let class_filter = params
        .bus_class
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_uppercase);

    let amenity_filters: Vec<String> = params
        .amenities
        .as_ref()
        .map(|list| {
            list.iter()
                .map(|a| a.trim().to_lowercase())
                .filter(|a| !a.is_empty())
                .collect()
        })
        .unwrap_or_default();

    let filtered = rows
        .into_iter()
        .filter(|item| {
            if let Some(ref cls) = class_filter {
                if item.bus_class.to_uppercase() != *cls {
                    return false;
                }
            }
            if !amenity_filters.is_empty() {
                let item_lower: Vec<String> =
                    item.amenities.iter().map(|a| a.to_lowercase()).collect();
                if !amenity_filters
                    .iter()
                    .all(|req_a| item_lower.iter().any(|has| has == req_a))
                {
                    return false;
                }
            }
            if let Some(min_s) = params.min_seats {
                if item.available_seats_count < min_s {
                    return false;
                }
            }
            if let Some(max_f) = params.max_fare_minor {
                if item.base_segment_fare_minor > max_f {
                    return false;
                }
            }
            true
        })
        .collect();

    Ok(filtered)
}

pub async fn search_trips(
    pool: &PgPool,
    tenant_id: Uuid,
    params: SearchTripsParams,
) -> AppResult<Vec<TripSearchItem>> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let mut rows = search_trips_in_tx(&mut tx, &params).await?;
    tx.commit().await?;
    passenger_service::sort_trip_search_items(&mut rows, params.sort_by.as_deref());
    Ok(rows)
}

pub async fn get_trip_seat_map(
    pool: &PgPool,
    tenant_id: Uuid,
    trip_id: Uuid,
    from_stop_seq: i32,
    to_stop_seq: i32,
) -> AppResult<Vec<SeatMapItem>> {
    let grid = get_trip_seat_layout_grid(pool, tenant_id, trip_id, from_stop_seq, to_stop_seq).await?;
    Ok(grid.seats)
}

/// Returns the full 2D seat layout grid (`2+1`, `2+2`, `driver`, `door`, `aisle`, `restroom`)
/// enriched with real-time per-segment seat availability and bus-class-adjusted pricing.
pub async fn get_trip_seat_layout_grid(
    pool: &PgPool,
    tenant_id: Uuid,
    trip_id: Uuid,
    from_stop_seq: i32,
    to_stop_seq: i32,
) -> AppResult<TripSeatGridResponse> {
    if from_stop_seq >= to_stop_seq {
        return Err(AppError::Validation("from_stop_seq must be less than to_stop_seq".to_string()));
    }

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    #[derive(FromRow)]
    struct TripGridHeader {
        bus_id: Uuid,
        bus_plate: String,
        bus_class: String,
        layout_id: Uuid,
        layout_name: String,
        layout_type: String,
        aisle_col: Option<i32>,
        rows_count: i32,
        cols_count: i32,
        decks_count: i32,
        grid_cells: serde_json::Value,
        class_fare_multiplier: f64,
        raw_base_fare_minor: i64,
    }

    let header: TripGridHeader = sqlx::query_as(
        r#"
        SELECT b.id AS bus_id,
               b.plate_number AS bus_plate,
               b.bus_class,
               sl.id AS layout_id,
               sl.name AS layout_name,
               sl.layout_type,
               sl.aisle_col,
               sl.rows_count,
               sl.cols_count,
               sl.decks_count,
               sl.grid_cells,
               COALESCE(rba.fare_multiplier_override, b.class_fare_multiplier)::float8 AS class_fare_multiplier,
               GREATEST(rs_to.fare_from_start_minor - rs_from.fare_from_start_minor, 0) AS raw_base_fare_minor
        FROM trips t
        JOIN buses b ON b.id = t.bus_id
        JOIN seat_layouts sl ON sl.id = b.layout_id
        LEFT JOIN route_bus_assignments rba ON rba.route_id = t.route_id AND rba.bus_id = b.id
        JOIN route_stops rs_from ON rs_from.route_id = t.route_id AND rs_from.stop_sequence = $2
        JOIN route_stops rs_to ON rs_to.route_id = t.route_id AND rs_to.stop_sequence = $3
        WHERE t.id = $1
        "#,
    )
    .bind(trip_id)
    .bind(from_stop_seq)
    .bind(to_stop_seq)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Trip or stop sequence not found".to_string()))?;

    #[derive(FromRow)]
    struct RawSeatRow {
        seat_id: Uuid,
        seat_number: String,
        deck: i16,
        row_idx: i16,
        col_idx: i16,
        seat_position: String,
        seat_tier: String,
        gender_restriction: String,
        price_multiplier: Decimal,
        is_bookable: bool,
        availability: String,
    }

    let raw_seats: Vec<RawSeatRow> = sqlx::query_as(
        r#"
        SELECT
            s.id AS seat_id,
            s.seat_number,
            s.deck,
            s.row_idx,
            s.col_idx,
            s.seat_position,
            s.seat_tier,
            s.gender_restriction,
            s.price_multiplier,
            s.is_bookable,
            CASE
                WHEN BOOL_OR(sa.status = 'BOOKED') THEN 'BOOKED'
                WHEN BOOL_OR(sa.status = 'BLOCKED') THEN 'BLOCKED'
                WHEN BOOL_OR(sa.status = 'LOCKED' AND sa.expires_at > NOW()) THEN 'LOCKED'
                ELSE 'AVAILABLE'
            END AS availability
        FROM trips t
        JOIN buses b ON b.id = t.bus_id
        JOIN seats s ON s.layout_id = b.layout_id
        LEFT JOIN seat_availability sa
            ON sa.trip_id = t.id
           AND sa.seat_id = s.id
           AND sa.segment_seq >= $2
           AND sa.segment_seq < $3
        WHERE t.id = $1
        GROUP BY s.id
        ORDER BY s.deck, s.row_idx, s.col_idx
        "#,
    )
    .bind(trip_id)
    .bind(from_stop_seq)
    .bind(to_stop_seq)
    .fetch_all(&mut *tx)
    .await?;

    tx.commit().await?;

    let base_segment_fare_minor =
        ((header.raw_base_fare_minor as f64) * header.class_fare_multiplier).round() as i64;

    let seats = raw_seats
        .into_iter()
        .map(|r| {
            let mult = r.price_multiplier.to_f64().unwrap_or(1.0);
            let fare = ((base_segment_fare_minor as f64) * mult).round() as i64;
            SeatMapItem {
                seat_id: r.seat_id,
                seat_number: r.seat_number,
                deck: r.deck,
                row_idx: r.row_idx,
                col_idx: r.col_idx,
                seat_position: r.seat_position,
                seat_tier: r.seat_tier,
                gender_restriction: r.gender_restriction,
                price_multiplier: mult,
                is_bookable: r.is_bookable,
                availability: r.availability,
                estimated_fare_minor: fare,
            }
        })
        .collect();

    Ok(TripSeatGridResponse {
        trip_id,
        bus_id: header.bus_id,
        bus_plate: header.bus_plate,
        bus_class: header.bus_class,
        layout_id: header.layout_id,
        layout_name: header.layout_name,
        layout_type: header.layout_type,
        aisle_col: header.aisle_col,
        rows_count: header.rows_count,
        cols_count: header.cols_count,
        decks_count: header.decks_count,
        class_fare_multiplier: header.class_fare_multiplier,
        base_segment_fare_minor,
        grid_cells: header.grid_cells,
        seats,
    })
}

async fn lock_seats_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: Uuid,
    passenger_user_id: Option<Uuid>,
    req: &LockSeatsRequest,
) -> AppResult<LockSeatsResponse> {
    if req.from_stop_seq >= req.to_stop_seq {
        return Err(AppError::Validation("Invalid stop sequence range".to_string()));
    }
    if req.seats.is_empty() {
        return Err(AppError::Validation("At least one seat must be selected".to_string()));
    }

    let mut seen_seats = HashSet::with_capacity(req.seats.len());
    for seat_req in &req.seats {
        if seat_req.passenger_name.trim().is_empty() {
            return Err(AppError::Validation(
                "passenger_name is required for every selected seat".to_string(),
            ));
        }
        if !seen_seats.insert(seat_req.seat_id) {
            return Err(AppError::Validation(
                "Duplicate seat_id in seat selection".to_string(),
            ));
        }
    }

    let idem_key = req
        .idempotency_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if let Some(key) = idem_key {
        #[derive(FromRow)]
        struct ExistingLockRow {
            id: Uuid,
            hold_id: Option<Uuid>,
            pnr: String,
            subtotal_minor: i64,
            luggage_bags_extra: i32,
            luggage_fee_minor: i64,
            flexi_ticket: bool,
            flexi_fee_minor: i64,
            discount_minor: i64,
            total_amount_minor: i64,
            currency: String,
        }
        if let Some(existing) = sqlx::query_as::<_, ExistingLockRow>(
            r#"
            SELECT id, hold_id, pnr, subtotal_minor, luggage_bags_extra, luggage_fee_minor,
                   flexi_ticket, flexi_fee_minor, discount_minor, total_amount_minor, currency
            FROM bookings
            WHERE idempotency_key = $1
            "#,
        )
        .bind(key)
        .fetch_optional(&mut **tx)
        .await?
        {
            let expires_at = if let Some(hid) = existing.hold_id {
                sqlx::query_scalar::<_, Option<DateTime<Utc>>>(
                    "SELECT MAX(expires_at) FROM seat_availability WHERE hold_id = $1",
                )
                .bind(hid)
                .fetch_one(&mut **tx)
                .await?
                .unwrap_or_else(Utc::now)
            } else {
                Utc::now()
            };
            return Ok(LockSeatsResponse {
                booking_id: existing.id,
                hold_id: existing.hold_id.unwrap_or(existing.id),
                pnr: existing.pnr,
                expires_at,
                subtotal_minor: existing.subtotal_minor,
                luggage_bags_extra: existing.luggage_bags_extra,
                luggage_fee_minor: existing.luggage_fee_minor,
                flexi_ticket: existing.flexi_ticket,
                flexi_fee_minor: existing.flexi_fee_minor,
                discount_minor: existing.discount_minor,
                total_amount_minor: existing.total_amount_minor,
                currency: existing.currency,
            });
        }
    }

    let (currency, seat_hold_secs, max_seats, pricing_rules): (
        String,
        i32,
        i32,
        serde_json::Value,
    ) = sqlx::query_as(
        "SELECT currency, seat_hold_secs, max_seats_per_order, pricing_rules FROM tenant_configs WHERE tenant_id = $1",
    )
    .bind(tenant_id)
    .fetch_one(&mut **tx)
    .await?;

    if req.seats.len() > max_seats as usize {
        return Err(AppError::Validation(format!(
            "Cannot book more than {max_seats} seats per order"
        )));
    }

    let (raw_base_fare_minor, bus_class, class_fare_mult): (i64, String, f64) = sqlx::query_as(
        r#"
        SELECT GREATEST(rs_to.fare_from_start_minor - rs_from.fare_from_start_minor, 0),
               b.bus_class,
               COALESCE(rba.fare_multiplier_override, b.class_fare_multiplier)::float8
        FROM trips t
        JOIN buses b ON b.id = t.bus_id
        LEFT JOIN route_bus_assignments rba ON rba.route_id = t.route_id AND rba.bus_id = b.id
        JOIN route_stops rs_from ON rs_from.route_id = t.route_id AND rs_from.stop_sequence = $2
        JOIN route_stops rs_to ON rs_to.route_id = t.route_id AND rs_to.stop_sequence = $3
        WHERE t.id = $1 AND t.status IN ('SCHEDULED', 'BOARDING')
        "#,
    )
    .bind(req.trip_id)
    .bind(req.from_stop_seq)
    .bind(req.to_stop_seq)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Active trip or route segment not found".to_string()))?;

    let channel = req
        .channel
        .as_deref()
        .unwrap_or("APP")
        .trim()
        .to_uppercase();

    // Resolve company ticket template (explicit -> class+channel match -> tenant default)
    let resolved_template: Option<(Uuid, String, String)> = if let Some(tpl_id) = req.ticket_template_id {
        let found: Option<(Uuid, String, String)> = sqlx::query_as(
            "SELECT id, pnr_prefix, ticket_prefix FROM ticket_templates WHERE id = $1 AND is_active = TRUE",
        )
        .bind(tpl_id)
        .fetch_optional(&mut **tx)
        .await?;
        if found.is_none() {
            return Err(AppError::NotFound(
                "Active ticket template not found for this tenant".to_string(),
            ));
        }
        found
    } else {
        sqlx::query_as(
            r#"
            SELECT id, pnr_prefix, ticket_prefix
            FROM ticket_templates
            WHERE is_active = TRUE
              AND (bus_class IS NULL OR bus_class = $1)
              AND (channel IS NULL OR channel = $2)
            ORDER BY
                (CASE WHEN bus_class = $1 THEN 2 ELSE 0 END +
                 CASE WHEN channel = $2 THEN 1 ELSE 0 END) DESC,
                is_default DESC,
                created_at DESC
            LIMIT 1
            "#,
        )
        .bind(&bus_class)
        .bind(&channel)
        .fetch_optional(&mut **tx)
        .await?
    };

    let (template_id_opt, pnr_prefix, ticket_prefix) = match resolved_template {
        Some((id, pnr_p, tk_p)) => (Some(id), pnr_p, tk_p),
        None => (None, "JT".to_string(), "TK".to_string()),
    };

    let expected_segments = (req.to_stop_seq - req.from_stop_seq) as usize;
    let hold_id = Uuid::new_v4();
    let expires_at = Utc::now() + Duration::seconds(i64::from(seat_hold_secs));
    let mut subtotal_minor: i64 = 0;
    let mut seat_fares: Vec<(Uuid, i64, String)> = Vec::with_capacity(req.seats.len());

    for seat_req in &req.seats {
        // Lock the exact seat-segment rows inside PostgreSQL
        let locked_rows: Vec<(i64, String, Option<DateTime<Utc>>)> = sqlx::query_as(
            r#"
            SELECT id, status, expires_at
            FROM seat_availability
            WHERE trip_id = $1
              AND seat_id = $2
              AND segment_seq >= $3
              AND segment_seq < $4
            ORDER BY segment_seq ASC
            FOR UPDATE
            "#,
        )
        .bind(req.trip_id)
        .bind(seat_req.seat_id)
        .bind(req.from_stop_seq)
        .bind(req.to_stop_seq)
        .fetch_all(&mut **tx)
        .await?;

        if locked_rows.len() != expected_segments {
            return Err(AppError::NotFound("Seat inventory missing for trip".to_string()));
        }

        let now = Utc::now();
        let all_available = locked_rows.iter().all(|(_, status, exp)| {
            status == "AVAILABLE" || (status == "LOCKED" && exp.is_some_and(|t| t <= now))
        });

        if !all_available {
            return Err(AppError::Conflict(
                "One or more selected seats are already held, blocked, or booked for this segment"
                    .to_string(),
            ));
        }

        let (mult, is_bookable): (Decimal, bool) =
            sqlx::query_as("SELECT price_multiplier, is_bookable FROM seats WHERE id = $1")
                .bind(seat_req.seat_id)
                .fetch_one(&mut **tx)
                .await?;

        if !is_bookable {
            return Err(AppError::Validation(
                "Selected seat is not bookable".to_string(),
            ));
        }

        sqlx::query(
            r#"
            UPDATE seat_availability
            SET status = 'LOCKED',
                hold_id = $1,
                expires_at = $2
            WHERE trip_id = $3
              AND seat_id = $4
              AND segment_seq >= $5
              AND segment_seq < $6
            "#,
        )
        .bind(hold_id)
        .bind(expires_at)
        .bind(req.trip_id)
        .bind(seat_req.seat_id)
        .bind(req.from_stop_seq)
        .bind(req.to_stop_seq)
        .execute(&mut **tx)
        .await?;

        let (type_mult, type_discount): (f64, i64) = if let Some(tt_id) = seat_req.ticket_type_id {
            let found: Option<(f64, i64)> = sqlx::query_as(
                "SELECT fare_multiplier::float8, discount_minor FROM ticket_types WHERE id = $1 AND is_active = TRUE",
            )
            .bind(tt_id)
            .fetch_optional(&mut **tx)
            .await?;
            found.ok_or_else(|| {
                AppError::NotFound("Active ticket type not found for this tenant".to_string())
            })?
        } else {
            (1.0, 0)
        };

        let seat_fare = compute_seat_fare_minor(
            raw_base_fare_minor,
            class_fare_mult,
            mult.to_f64().unwrap_or(1.0),
            type_mult,
            type_discount,
        );
        subtotal_minor += seat_fare;
        seat_fares.push((
            seat_req.seat_id,
            seat_fare,
            generate_prefixed_code(&ticket_prefix, 8),
        ));
    }

    let addons_cfg = parse_pricing_addons(&pricing_rules);
    let (luggage_bags_extra, luggage_fee_minor, flexi_ticket, flexi_fee_minor) =
        compute_addon_fees(
            subtotal_minor,
            req.extra_luggage_bags,
            req.flexi_ticket,
            &addons_cfg,
        )?;
    let order_before_discount = subtotal_minor + luggage_fee_minor + flexi_fee_minor;
    let promo = resolve_and_apply_promo_in_tx(
        tx,
        req.promo_code.as_deref(),
        order_before_discount,
        false,
    )
    .await?;
    let promo_code_id = promo.as_ref().map(|p| p.promo_code_id);
    let discount_minor = promo.as_ref().map(|p| p.discount_minor).unwrap_or(0);
    let total_amount_minor = (order_before_discount - discount_minor).max(0);

    let pnr = generate_prefixed_code(&pnr_prefix, 6);

    let booking_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO bookings (
            tenant_id, pnr, passenger_user_id, trip_id,
            from_stop_seq, to_stop_seq, hold_id, status,
            subtotal_minor, promo_code_id, discount_minor,
            luggage_bags_extra, luggage_fee_minor, flexi_ticket, flexi_fee_minor,
            total_amount_minor, currency, channel, ticket_template_id, notes, idempotency_key
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, 'PENDING_PAYMENT', $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20)
        RETURNING id
        "#,
    )
    .bind(tenant_id)
    .bind(&pnr)
    .bind(passenger_user_id)
    .bind(req.trip_id)
    .bind(req.from_stop_seq)
    .bind(req.to_stop_seq)
    .bind(hold_id)
    .bind(subtotal_minor)
    .bind(promo_code_id)
    .bind(discount_minor)
    .bind(luggage_bags_extra)
    .bind(luggage_fee_minor)
    .bind(flexi_ticket)
    .bind(flexi_fee_minor)
    .bind(total_amount_minor)
    .bind(&currency)
    .bind(&channel)
    .bind(template_id_opt)
    .bind(&req.notes)
    .bind(idem_key)
    .fetch_one(&mut **tx)
    .await?;

    // Store passenger & ticket customization metadata on pending tickets (QR signed once confirmed)
    for (idx, seat_req) in req.seats.iter().enumerate() {
        let (_, fare_minor, ref ticket_number) = seat_fares[idx];
        sqlx::query(
            r#"
            INSERT INTO tickets (
                tenant_id, booking_id, seat_id, passenger_name, passenger_phone,
                ticket_number, ticket_template_id, ticket_type_id, fare_minor,
                qr_payload, qr_signature, boarding_status
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, '', '', 'ISSUED')
            "#,
        )
        .bind(tenant_id)
        .bind(booking_id)
        .bind(seat_req.seat_id)
        .bind(seat_req.passenger_name.trim())
        .bind(&seat_req.passenger_phone)
        .bind(ticket_number)
        .bind(template_id_opt)
        .bind(seat_req.ticket_type_id)
        .bind(fare_minor)
        .execute(&mut **tx)
        .await?;
    }

    Ok(LockSeatsResponse {
        booking_id,
        hold_id,
        pnr,
        expires_at,
        subtotal_minor,
        luggage_bags_extra,
        luggage_fee_minor,
        flexi_ticket,
        flexi_fee_minor,
        discount_minor,
        total_amount_minor,
        currency,
    })
}

/// Pessimistically locks requested seats across all journey segments (`FOR UPDATE`),
/// preventing concurrent double-booking during payment checkout.
pub async fn lock_seats(
    pool: &PgPool,
    tenant_id: Uuid,
    passenger_user_id: Option<Uuid>,
    req: LockSeatsRequest,
) -> AppResult<LockSeatsResponse> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let locked = lock_seats_in_tx(&mut tx, tenant_id, passenger_user_id, &req).await?;
    tx.commit().await?;
    Ok(locked)
}

pub(crate) async fn confirm_booking_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: Uuid,
    booking_id: Uuid,
) -> AppResult<ConfirmBookingResponse> {
    let (pnr, trip_id, from_seq, to_seq, hold_id, status, promo_code_id, share_token): (
        String,
        Uuid,
        i32,
        i32,
        Option<Uuid>,
        String,
        Option<Uuid>,
        Option<String>,
    ) = sqlx::query_as(
        r#"
        SELECT pnr, trip_id, from_stop_seq, to_stop_seq, hold_id, status, promo_code_id, share_token
        FROM bookings
        WHERE id = $1
        FOR UPDATE
        "#,
    )
    .bind(booking_id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Booking not found".to_string()))?;

    if status == "CONFIRMED" {
        let existing: Vec<IssuedTicketDto> = sqlx::query_as(
            r#"
            SELECT id AS ticket_id, ticket_number, seat_id, passenger_name, fare_minor,
                   qr_payload, qr_signature, boarding_status
            FROM tickets WHERE booking_id = $1
            "#,
        )
        .bind(booking_id)
        .fetch_all(&mut **tx)
        .await?;
        return Ok(ConfirmBookingResponse {
            booking_id,
            pnr,
            status: "CONFIRMED".to_string(),
            tickets: existing,
        });
    }

    if status != "PENDING_PAYMENT" {
        return Err(AppError::Conflict(format!(
            "Booking cannot be confirmed from status {status}"
        )));
    }

    let hold_uuid = hold_id.ok_or_else(|| AppError::Conflict("Missing hold reference".to_string()))?;

    let expected_locked_segments: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(*) * (
            SELECT to_stop_seq - from_stop_seq
            FROM bookings
            WHERE id = $1
        )
        FROM tickets
        WHERE booking_id = $1
        "#,
    )
    .bind(booking_id)
    .fetch_one(&mut **tx)
    .await?;

    let valid_locked_segments: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(*)
        FROM seat_availability
        WHERE hold_id = $1 AND status = 'LOCKED' AND expires_at > NOW()
        "#,
    )
    .bind(hold_uuid)
    .fetch_one(&mut **tx)
    .await?;

    if expected_locked_segments == 0 || valid_locked_segments != expected_locked_segments {
        return Err(AppError::Conflict(
            "Seat hold expired before payment confirmation".to_string(),
        ));
    }

    let updated_avail = sqlx::query(
        r#"
        UPDATE seat_availability
        SET status = 'BOOKED',
            expires_at = NULL
        WHERE hold_id = $1
          AND status = 'LOCKED'
          AND expires_at > NOW()
        "#,
    )
    .bind(hold_uuid)
    .execute(&mut **tx)
    .await?;

    if updated_avail.rows_affected() != expected_locked_segments as u64 {
        return Err(AppError::Conflict(
            "Seat hold expired before payment confirmation".to_string(),
        ));
    }

    if let Some(pid) = promo_code_id {
        let (used_count, max_uses, is_active): (i32, Option<i32>, bool) = sqlx::query_as(
            "SELECT used_count, max_uses, is_active FROM promo_codes WHERE id = $1 FOR UPDATE",
        )
        .bind(pid)
        .fetch_one(&mut **tx)
        .await?;
        if !is_active || max_uses.is_some_and(|m| used_count >= m) {
            return Err(AppError::Conflict(
                "Promo code is no longer available or has reached its usage limit".to_string(),
            ));
        }
        sqlx::query("UPDATE promo_codes SET used_count = used_count + 1 WHERE id = $1")
            .bind(pid)
            .execute(&mut **tx)
            .await?;
    }

    let priv_key_bytes: Vec<u8> =
        sqlx::query_scalar("SELECT private_key_enc FROM tenants WHERE id = $1")
            .bind(tenant_id)
            .fetch_one(&mut **tx)
            .await?;

    let key_array: [u8; 32] = priv_key_bytes
        .try_into()
        .map_err(|_| AppError::Internal("Invalid tenant signing key length".to_string()))?;

    let departure_at: DateTime<Utc> =
        sqlx::query_scalar("SELECT departure_at FROM trips WHERE id = $1")
            .bind(trip_id)
            .fetch_one(&mut **tx)
            .await?;
    let qr_exp_unix = (departure_at + Duration::hours(48)).timestamp();

    let ticket_rows: Vec<(Uuid, Option<String>, Uuid, String, i64, String)> = sqlx::query_as(
        r#"
        SELECT tk.id, tk.ticket_number, tk.seat_id, tk.passenger_name, tk.fare_minor, s.seat_number
        FROM tickets tk
        JOIN seats s ON s.id = tk.seat_id
        WHERE tk.booking_id = $1
        "#,
    )
    .bind(booking_id)
    .fetch_all(&mut **tx)
    .await?;

    let mut issued = Vec::with_capacity(ticket_rows.len());
    for (ticket_id, ticket_number, seat_id, passenger_name, fare_minor, seat_number) in ticket_rows {
        let payload = TicketQrPayload {
            ticket_id,
            tenant_id,
            trip_id,
            seat_number,
            from_stop_seq: from_seq,
            to_stop_seq: to_seq,
            exp_unix: qr_exp_unix,
        };
        let (encoded, sig) = sign_qr_payload(&payload, &key_array)?;

        sqlx::query(
            r#"
            UPDATE tickets
            SET qr_payload = $2,
                qr_signature = $3
            WHERE id = $1
            "#,
        )
        .bind(ticket_id)
        .bind(&encoded)
        .bind(&sig)
        .execute(&mut **tx)
        .await?;

        issued.push(IssuedTicketDto {
            ticket_id,
            ticket_number,
            seat_id,
            passenger_name,
            fare_minor,
            qr_payload: encoded,
            qr_signature: sig,
            boarding_status: "ISSUED".to_string(),
        });
    }

    let final_share_token = share_token.unwrap_or_else(|| passenger_service::generate_share_token());
    sqlx::query(
        r#"
        UPDATE bookings
        SET status = 'CONFIRMED',
            payment_status = CASE WHEN payment_status IN ('UNPAID', 'PENDING') THEN 'PAID' ELSE payment_status END,
            share_token = COALESCE(share_token, $2),
            updated_at = NOW()
        WHERE id = $1
        "#,
    )
    .bind(booking_id)
    .bind(&final_share_token)
    .execute(&mut **tx)
    .await?;

    Ok(ConfirmBookingResponse {
        booking_id,
        pnr,
        status: "CONFIRMED".to_string(),
        tickets: issued,
    })
}

/// Finalizes a booking after payment succeeds (or terminal POS cash collection),
/// transitioning `LOCKED` segments to `BOOKED` and signing Ed25519 QR tickets.
pub async fn confirm_booking(
    pool: &PgPool,
    tenant_id: Uuid,
    booking_id: Uuid,
) -> AppResult<ConfirmBookingResponse> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let confirmed = confirm_booking_in_tx(&mut tx, tenant_id, booking_id).await?;
    tx.commit().await?;
    Ok(confirmed)
}

/// Atomically creates and confirms a walk-in Terminal POS booking with signed QR tickets.
pub async fn create_pos_booking(
    pool: &PgPool,
    tenant_id: Uuid,
    req: PosBookingRequest,
) -> AppResult<PosBookingResponse> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let lock_req = LockSeatsRequest {
        trip_id: req.trip_id,
        from_stop_seq: req.from_stop_seq,
        to_stop_seq: req.to_stop_seq,
        seats: req.seats,
        channel: Some("TERMINAL_POS".to_string()),
        ticket_template_id: req.ticket_template_id,
        notes: req.notes,
        promo_code: None,
        extra_luggage_bags: None,
        flexi_ticket: None,
        idempotency_key: None,
    };
    let locked = lock_seats_in_tx(&mut tx, tenant_id, None, &lock_req).await?;
    let confirmed = confirm_booking_in_tx(&mut tx, tenant_id, locked.booking_id).await?;
    tx.commit().await?;

    Ok(PosBookingResponse {
        booking_id: confirmed.booking_id,
        pnr: confirmed.pnr,
        status: confirmed.status,
        total_amount_minor: locked.total_amount_minor,
        currency: locked.currency,
        tickets: confirmed.tickets,
    })
}

/// Validates a passenger ticket QR code (used online or when syncing offline crew scans).
pub async fn validate_ticket(
    pool: &PgPool,
    tenant_id: Uuid,
    crew_user_id: Uuid,
    req: ValidateTicketRequest,
) -> AppResult<ValidateTicketResponse> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    let idem_key = req
        .idempotency_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if let Some(key) = idem_key {
        let existing: Option<(Uuid, String, String, bool)> = sqlx::query_as(
            r#"
            SELECT ticket_id, seat_number, boarding_status, already_boarded
            FROM crew_scan_idempotency
            WHERE idempotency_key = $1
            "#,
        )
        .bind(key)
        .fetch_optional(&mut *tx)
        .await?;

        if let Some((ticket_id, seat_number, boarding_status, already_boarded)) = existing {
            tx.commit().await?;
            return Ok(ValidateTicketResponse {
                ticket_id,
                seat_number,
                boarding_status,
                already_boarded,
            });
        }
    }

    let pub_key_bytes: Vec<u8> =
        sqlx::query_scalar("SELECT public_key_ed25519 FROM tenants WHERE id = $1")
            .bind(tenant_id)
            .fetch_one(&mut *tx)
            .await?;
    let pub_key: [u8; 32] = pub_key_bytes
        .try_into()
        .map_err(|_| AppError::Internal("Invalid tenant public key length".to_string()))?;

    let check_time = req.scanned_at.unwrap_or_else(Utc::now).timestamp();
    let payload = verify_qr_payload(&req.qr_payload, &req.qr_signature, &pub_key, check_time)?;

    if payload.tenant_id != tenant_id || payload.trip_id != req.trip_id {
        return Err(AppError::Forbidden(
            "Ticket does not belong to this trip or company".to_string(),
        ));
    }

    if let Some(current_seq) = req.current_stop_seq {
        if current_seq < payload.from_stop_seq || current_seq >= payload.to_stop_seq {
            return Err(AppError::Conflict(format!(
                "Ticket is valid for stops {} -> {}, not boarding at stop {}",
                payload.from_stop_seq, payload.to_stop_seq, current_seq
            )));
        }
    }

    let current_status: String = sqlx::query_scalar(
        "SELECT boarding_status FROM tickets WHERE id = $1 FOR UPDATE",
    )
    .bind(payload.ticket_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Ticket not found".to_string()))?;

    let response = if current_status == "BOARDED" {
        ValidateTicketResponse {
            ticket_id: payload.ticket_id,
            seat_number: payload.seat_number.clone(),
            boarding_status: "BOARDED".to_string(),
            already_boarded: true,
        }
    } else if current_status != "ISSUED" {
        return Err(AppError::Conflict(format!(
            "Ticket cannot be boarded from status {current_status}"
        )));
    } else {
        sqlx::query(
            r#"
            UPDATE tickets
            SET boarding_status = 'BOARDED',
                boarded_at = $2,
                validated_by = $3,
                offline_synced = $4
            WHERE id = $1
            "#,
        )
        .bind(payload.ticket_id)
        .bind(req.scanned_at.unwrap_or_else(Utc::now))
        .bind(crew_user_id)
        .bind(req.offline_synced.unwrap_or(false))
        .execute(&mut *tx)
        .await?;

        ValidateTicketResponse {
            ticket_id: payload.ticket_id,
            seat_number: payload.seat_number.clone(),
            boarding_status: "BOARDED".to_string(),
            already_boarded: false,
        }
    };

    if let Some(key) = idem_key {
        sqlx::query(
            r#"
            INSERT INTO crew_scan_idempotency (
                tenant_id, idempotency_key, trip_id, ticket_id,
                seat_number, boarding_status, already_boarded
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            ON CONFLICT (tenant_id, idempotency_key) DO NOTHING
            "#,
        )
        .bind(tenant_id)
        .bind(key)
        .bind(req.trip_id)
        .bind(response.ticket_id)
        .bind(&response.seat_number)
        .bind(&response.boarding_status)
        .bind(response.already_boarded)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;

    Ok(response)
}

/// Exports the trip passenger manifest + tenant Ed25519 public key so the crew
/// mobile app can verify QR tickets offline in highway dead zones.
pub async fn get_offline_manifest(
    pool: &PgPool,
    tenant_id: Uuid,
    trip_id: Uuid,
) -> AppResult<OfflineManifestResponse> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    let pub_key_bytes: Vec<u8> =
        sqlx::query_scalar("SELECT public_key_ed25519 FROM tenants WHERE id = $1")
            .bind(tenant_id)
            .fetch_one(&mut *tx)
            .await?;

    let tickets: Vec<ManifestTicketItem> = sqlx::query_as(
        r#"
        SELECT
            tk.id AS ticket_id,
            b.pnr,
            s.seat_number,
            tk.passenger_name,
            tk.passenger_phone,
            b.from_stop_seq,
            b.to_stop_seq,
            tk.boarding_status
        FROM tickets tk
        JOIN bookings b ON b.id = tk.booking_id
        JOIN seats s ON s.id = tk.seat_id
        WHERE b.trip_id = $1
          AND b.status = 'CONFIRMED'
        ORDER BY s.seat_number ASC
        "#,
    )
    .bind(trip_id)
    .fetch_all(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(OfflineManifestResponse {
        trip_id,
        tenant_id,
        tenant_public_key_ed25519_hex: pub_key_bytes.iter().map(|b| format!("{b:02x}")).collect(),
        generated_at: Utc::now(),
        tickets,
    })
}

/// Idempotently reconciles a batch of offline crew QR scans once connectivity returns.
pub async fn sync_offline_scans(
    pool: &PgPool,
    tenant_id: Uuid,
    crew_user_id: Uuid,
    scans: Vec<ValidateTicketRequest>,
) -> Vec<OfflineSyncResultItem> {
    let mut results = Vec::with_capacity(scans.len());
    for mut scan in scans {
        scan.offline_synced = Some(true);
        match validate_ticket(pool, tenant_id, crew_user_id, scan).await {
            Ok(res) => results.push(OfflineSyncResultItem {
                ticket_id: Some(res.ticket_id),
                ok: true,
                error: None,
            }),
            Err(err) => results.push(OfflineSyncResultItem {
                ticket_id: None,
                ok: false,
                error: Some(err.to_string()),
            }),
        }
    }
    results
}

/// Background cleanup task releasing expired seat holds across all active tenants
/// while respecting PostgreSQL Row-Level Security per tenant.
pub async fn release_expired_locks(pool: &PgPool) -> AppResult<u64> {
    let tenant_ids: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM tenants WHERE status = 'ACTIVE'")
            .fetch_all(pool)
            .await?;

    let mut total_released = 0u64;
    for tenant_id in tenant_ids {
        let mut tx = begin_tenant_tx(pool, tenant_id).await?;
        let res = sqlx::query(
            r#"
            UPDATE seat_availability
            SET status = 'AVAILABLE',
                hold_id = NULL,
                expires_at = NULL
            WHERE status = 'LOCKED'
              AND expires_at <= NOW()
            "#,
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        total_released += res.rows_affected();
    }

    Ok(total_released)
}
