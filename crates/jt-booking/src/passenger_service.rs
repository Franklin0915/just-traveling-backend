use std::collections::{BTreeMap, BTreeSet, HashSet};

use chrono::{DateTime, Duration, Utc};
use jt_core::{sign_qr_payload, AppError, AppResult, TicketQrPayload};
use jt_db::{begin_tenant_tx, begin_user_tx};
use rand::Rng;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    compute_addon_fees, compute_seat_fare_minor, confirm_booking_in_tx, parse_pricing_addons,
    resolve_and_apply_promo_in_tx, search_trips_in_tx, IssuedTicketDto, SearchTripsParams,
    TripSearchItem,
};

// ============================================================================
// Security-Definer Cross-Tenant Resolvers
// ============================================================================

/// Returns all active operator tenant IDs.
pub async fn list_active_tenant_ids(pool: &PgPool) -> AppResult<Vec<Uuid>> {
    let ids: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM tenants WHERE status = 'ACTIVE' ORDER BY created_at ASC")
            .fetch_all(pool)
            .await?;
    Ok(ids)
}

/// Resolves the active tenant ID that owns a public `trip_id`.
pub async fn resolve_public_trip_tenant(pool: &PgPool, trip_id: Uuid) -> AppResult<Uuid> {
    let tenant_id: Option<Uuid> = sqlx::query_scalar("SELECT resolve_public_trip_tenant($1)")
        .bind(trip_id)
        .fetch_one(pool)
        .await?;
    tenant_id.ok_or_else(|| AppError::NotFound("Active trip not found".to_string()))
}

/// Resolves the tenant ID that owns a booking belonging to `user_id`.
pub async fn resolve_passenger_booking_tenant(
    pool: &PgPool,
    booking_id: Uuid,
    user_id: Uuid,
) -> AppResult<Uuid> {
    let tenant_id: Option<Uuid> =
        sqlx::query_scalar("SELECT resolve_passenger_booking_tenant($1, $2)")
            .bind(booking_id)
            .bind(user_id)
            .fetch_one(pool)
            .await?;
    tenant_id.ok_or_else(|| AppError::NotFound("Booking not found for this passenger".to_string()))
}

/// Resolves `(tenant_id, booking_id)` for a ticket owned by `user_id` via user-scoped RLS.
pub async fn resolve_passenger_ticket_tenant(
    pool: &PgPool,
    ticket_id: Uuid,
    user_id: Uuid,
) -> AppResult<(Uuid, Uuid)> {
    let mut tx = begin_user_tx(pool, user_id).await?;
    let found: Option<(Uuid, Uuid)> = sqlx::query_as(
        r#"
        SELECT tk.tenant_id, tk.booking_id
        FROM tickets tk
        JOIN bookings b ON b.id = tk.booking_id
        WHERE tk.id = $1 AND b.passenger_user_id = $2
        "#,
    )
    .bind(ticket_id)
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
    found.ok_or_else(|| AppError::NotFound("Ticket not found for this passenger".to_string()))
}

async fn resolve_share_token_target(
    pool: &PgPool,
    share_token: &str,
) -> AppResult<(Uuid, Uuid, Uuid)> {
    let clean = share_token.trim();
    if clean.is_empty() {
        return Err(AppError::Validation("share_token is required".to_string()));
    }
    let row: Option<(Uuid, Uuid, Uuid)> = sqlx::query_as(
        "SELECT booking_id, tenant_id, trip_id FROM resolve_booking_by_share_token($1)",
    )
    .bind(clean)
    .fetch_optional(pool)
    .await?;
    row.ok_or_else(|| AppError::NotFound("Shared trip link not found or expired".to_string()))
}

pub(crate) fn generate_share_token() -> String {
    const CHARS: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut rng = rand::thread_rng();
    let suffix: String = (0..28)
        .map(|_| CHARS[rng.gen_range(0..CHARS.len())] as char)
        .collect();
    format!("jt_{suffix}")
}

// ============================================================================
// Public Destination Discovery, Cross-Tenant Search, Trip Detail & Reviews
// ============================================================================

#[derive(Debug, Serialize, ToSchema)]
pub struct DestinationCityDto {
    pub city: String,
    pub stop_names: Vec<String>,
    pub operators_count: i64,
    pub upcoming_trips_count: i64,
    pub min_fare_minor: Option<i64>,
    pub currencies: Vec<String>,
    pub origin_cities: Vec<String>,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct PublicTripStopDto {
    pub stop_sequence: i32,
    pub stop_id: Uuid,
    pub stop_name: String,
    pub city: String,
    pub address: Option<String>,
    pub planned_arrival: DateTime<Utc>,
    pub planned_departure: DateTime<Utc>,
    pub estimated_arrival: Option<DateTime<Utc>>,
    pub fare_from_start_minor: i64,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct PublicTripTicketTypeDto {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub description: Option<String>,
    pub fare_multiplier: f64,
    pub discount_minor: i64,
    pub luggage_allowance_kg: i32,
    pub is_refundable: bool,
    pub is_reschedulable: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TripAddonPricingDto {
    pub extra_luggage_fee_minor: i64,
    pub flexi_fee_percent: i64,
    pub flexi_fee_fixed_minor: Option<i64>,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct PublicReviewItemDto {
    pub id: Uuid,
    pub trip_id: Uuid,
    pub overall_rating: i16,
    pub driver_rating: Option<i16>,
    pub bus_rating: Option<i16>,
    pub comment: Option<String>,
    pub passenger_first_name: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TripReviewsSummaryDto {
    pub trip_id: Uuid,
    pub tenant_id: Uuid,
    pub average_overall_rating: Option<f64>,
    pub average_driver_rating: Option<f64>,
    pub average_bus_rating: Option<f64>,
    pub review_count: i64,
    pub reviews: Vec<PublicReviewItemDto>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PublicTripDetailDto {
    pub trip_id: Uuid,
    pub tenant_id: Uuid,
    pub operator_name: String,
    pub operator_slug: String,
    pub operator_verified: bool,
    pub currency: String,
    pub status: String,
    pub departure_at: DateTime<Utc>,
    pub route_id: Uuid,
    pub route_code: String,
    pub route_name: String,
    pub total_distance_km: f64,
    pub bus_id: Uuid,
    pub bus_plate: String,
    pub bus_class: String,
    pub class_fare_multiplier: f64,
    pub layout_type: String,
    pub seat_capacity: i32,
    pub amenities: Vec<String>,
    pub stops: Vec<PublicTripStopDto>,
    pub ticket_types: Vec<PublicTripTicketTypeDto>,
    pub addon_pricing: TripAddonPricingDto,
    pub refund_policy: serde_json::Value,
    pub average_rating: Option<f64>,
    pub review_count: i64,
    pub recent_reviews: Vec<PublicReviewItemDto>,
}

pub(crate) fn sort_trip_search_items(items: &mut [TripSearchItem], sort_by: Option<&str>) {
    match sort_by.map(str::trim).map(str::to_uppercase).as_deref() {
        Some("FARE_ASC") => items.sort_by_key(|i| (i.base_segment_fare_minor, i.departure_at)),
        Some("FARE_DESC") => items.sort_by(|a, b| {
            b.base_segment_fare_minor
                .cmp(&a.base_segment_fare_minor)
                .then_with(|| a.departure_at.cmp(&b.departure_at))
        }),
        Some("DURATION_ASC") => items.sort_by_key(|i| (i.duration_minutes.unwrap_or(i64::MAX), i.departure_at)),
        _ => items.sort_by_key(|i| i.departure_at),
    }
}

/// Lists destination cities with active stops and upcoming departures across all
/// active operators (or filtered to a specific `tenant_id` and/or `from_city`).
pub async fn list_public_destinations(
    pool: &PgPool,
    tenant_id_opt: Option<Uuid>,
    from_city: Option<String>,
    q: Option<String>,
) -> AppResult<Vec<DestinationCityDto>> {
    let tenant_ids = match tenant_id_opt {
        Some(tid) => {
            let active: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM tenants WHERE id = $1 AND status = 'ACTIVE')",
            )
            .bind(tid)
            .fetch_one(pool)
            .await?;
            if !active {
                return Err(AppError::NotFound("Active operator not found".to_string()));
            }
            vec![tid]
        }
        None => list_active_tenant_ids(pool).await?,
    };

    let from_filter = from_city
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase);
    let q_filter = q
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase);

    struct AggCity {
        display_city: String,
        stop_names: BTreeSet<String>,
        operators: HashSet<Uuid>,
        trips: HashSet<Uuid>,
        min_fare_minor: Option<i64>,
        currencies: BTreeSet<String>,
        origin_cities: BTreeSet<String>,
    }

    let mut map: BTreeMap<String, AggCity> = BTreeMap::new();

    #[derive(FromRow)]
    struct SegmentRow {
        trip_id: Uuid,
        currency: String,
        from_city: String,
        to_city: String,
        to_stop_name: String,
        segment_fare_minor: i64,
    }

    for tid in tenant_ids {
        let mut tx = begin_tenant_tx(pool, tid).await?;
        let rows: Vec<SegmentRow> = sqlx::query_as(
            r#"
            SELECT
                t.id AS trip_id,
                tc.currency,
                s_from.city AS from_city,
                s_to.city AS to_city,
                s_to.name AS to_stop_name,
                ROUND(
                    GREATEST(rs_to.fare_from_start_minor - rs_from.fare_from_start_minor, 0)::numeric
                    * COALESCE(rba.fare_multiplier_override, b.class_fare_multiplier, 1.00)
                )::bigint AS segment_fare_minor
            FROM trips t
            JOIN tenant_configs tc ON tc.tenant_id = t.tenant_id
            JOIN routes r ON r.id = t.route_id
            JOIN buses b ON b.id = t.bus_id
            LEFT JOIN route_bus_assignments rba ON rba.route_id = r.id AND rba.bus_id = b.id
            JOIN trip_stops ts_from ON ts_from.trip_id = t.id
            JOIN stops s_from ON s_from.id = ts_from.stop_id
            JOIN trip_stops ts_to ON ts_to.trip_id = t.id
            JOIN stops s_to ON s_to.id = ts_to.stop_id
            JOIN route_stops rs_from ON rs_from.route_id = r.id AND rs_from.stop_sequence = ts_from.stop_sequence
            JOIN route_stops rs_to ON rs_to.route_id = r.id AND rs_to.stop_sequence = ts_to.stop_sequence
            WHERE t.status IN ('SCHEDULED', 'BOARDING')
              AND ts_from.planned_departure >= NOW() - INTERVAL '1 hour'
              AND ts_from.stop_sequence < ts_to.stop_sequence
            "#,
        )
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;

        for row in rows {
            if let Some(ref f_city) = from_filter {
                if row.from_city.trim().to_lowercase() != *f_city {
                    continue;
                }
            }
            if let Some(ref q_str) = q_filter {
                let city_match = row.to_city.to_lowercase().contains(q_str);
                let stop_match = row.to_stop_name.to_lowercase().contains(q_str);
                if !city_match && !stop_match {
                    continue;
                }
            }

            let key = row.to_city.trim().to_lowercase();
            let entry = map.entry(key).or_insert_with(|| AggCity {
                display_city: row.to_city.trim().to_string(),
                stop_names: BTreeSet::new(),
                operators: HashSet::new(),
                trips: HashSet::new(),
                min_fare_minor: None,
                currencies: BTreeSet::new(),
                origin_cities: BTreeSet::new(),
            });
            entry.stop_names.insert(row.to_stop_name);
            entry.operators.insert(tid);
            entry.trips.insert(row.trip_id);
            entry.currencies.insert(row.currency);
            entry.origin_cities.insert(row.from_city);
            entry.min_fare_minor = Some(match entry.min_fare_minor {
                Some(prev) => prev.min(row.segment_fare_minor),
                None => row.segment_fare_minor,
            });
        }
    }

    let mut result: Vec<DestinationCityDto> = map
        .into_values()
        .map(|agg| DestinationCityDto {
            city: agg.display_city,
            stop_names: agg.stop_names.into_iter().collect(),
            operators_count: agg.operators.len() as i64,
            upcoming_trips_count: agg.trips.len() as i64,
            min_fare_minor: agg.min_fare_minor,
            currencies: agg.currencies.into_iter().collect(),
            origin_cities: agg.origin_cities.into_iter().collect(),
        })
        .collect();

    result.sort_by(|a, b| {
        b.upcoming_trips_count
            .cmp(&a.upcoming_trips_count)
            .then_with(|| a.city.cmp(&b.city))
    });
    Ok(result)
}

/// Searches trips across all active bus operators (or a single tenant if specified).
pub async fn search_trips_across_operators(
    pool: &PgPool,
    tenant_id_opt: Option<Uuid>,
    params: SearchTripsParams,
) -> AppResult<Vec<TripSearchItem>> {
    if params.from_city.trim().is_empty() || params.to_city.trim().is_empty() {
        return Err(AppError::Validation(
            "from_city and to_city are required".to_string(),
        ));
    }

    let tenant_ids = match tenant_id_opt {
        Some(tid) => vec![tid],
        None => list_active_tenant_ids(pool).await?,
    };

    let mut all = Vec::new();
    for tid in tenant_ids {
        let mut tx = begin_tenant_tx(pool, tid).await?;
        let mut items = search_trips_in_tx(&mut tx, &params).await?;
        tx.commit().await?;
        all.append(&mut items);
    }

    sort_trip_search_items(&mut all, params.sort_by.as_deref());
    Ok(all)
}

async fn fetch_trip_reviews_in_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    trip_id: Uuid,
    tenant_id: Uuid,
) -> AppResult<TripReviewsSummaryDto> {
    #[derive(FromRow)]
    struct RatingAggRow {
        average_overall_rating: Option<f64>,
        average_driver_rating: Option<f64>,
        average_bus_rating: Option<f64>,
        review_count: i64,
    }

    let agg: RatingAggRow = sqlx::query_as(
        r#"
        SELECT
            AVG(overall_rating)::float8 AS average_overall_rating,
            AVG(driver_rating)::float8 AS average_driver_rating,
            AVG(bus_rating)::float8 AS average_bus_rating,
            COUNT(*) AS review_count
        FROM trip_reviews
        WHERE tenant_id = $1
          AND trip_id = $2
        "#,
    )
    .bind(tenant_id)
    .bind(trip_id)
    .fetch_one(&mut **tx)
    .await?;

    let reviews: Vec<PublicReviewItemDto> = sqlx::query_as(
        r#"
        SELECT
            tr.id,
            tr.trip_id,
            tr.overall_rating,
            tr.driver_rating,
            tr.bus_rating,
            tr.comment,
            SPLIT_PART(u.full_name, ' ', 1) AS passenger_first_name,
            tr.created_at
        FROM trip_reviews tr
        JOIN users u ON u.id = tr.passenger_user_id
        WHERE tr.tenant_id = $1
          AND tr.trip_id = $2
        ORDER BY tr.created_at DESC
        LIMIT 20
        "#,
    )
    .bind(tenant_id)
    .bind(trip_id)
    .fetch_all(&mut **tx)
    .await?;

    Ok(TripReviewsSummaryDto {
        trip_id,
        tenant_id,
        average_overall_rating: agg.average_overall_rating,
        average_driver_rating: agg.average_driver_rating,
        average_bus_rating: agg.average_bus_rating,
        review_count: agg.review_count,
        reviews,
    })
}

/// Returns public trip details (operator, stops, ticket types, add-on pricing, refund policy, reviews).
pub async fn get_public_trip_detail(pool: &PgPool, trip_id: Uuid) -> AppResult<PublicTripDetailDto> {
    let tenant_id = resolve_public_trip_tenant(pool, trip_id).await?;
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    #[derive(FromRow)]
    struct HeaderRow {
        operator_name: String,
        operator_slug: String,
        operator_verified: bool,
        currency: String,
        status: String,
        departure_at: DateTime<Utc>,
        route_id: Uuid,
        route_code: String,
        route_name: String,
        total_distance_km: f64,
        bus_id: Uuid,
        bus_plate: String,
        bus_class: String,
        class_fare_multiplier: f64,
        layout_type: String,
        seat_capacity: i32,
        amenities: Vec<String>,
        pricing_rules: serde_json::Value,
        refund_policy: serde_json::Value,
    }

    let h: HeaderRow = sqlx::query_as(
        r#"
        SELECT
            tn.name AS operator_name,
            tn.slug AS operator_slug,
            (tn.verification_status = 'VERIFIED') AS operator_verified,
            tc.currency,
            t.status,
            t.departure_at,
            r.id AS route_id,
            r.code AS route_code,
            r.name AS route_name,
            r.total_distance_km::float8 AS total_distance_km,
            b.id AS bus_id,
            b.plate_number AS bus_plate,
            b.bus_class,
            COALESCE(rba.fare_multiplier_override, b.class_fare_multiplier)::float8 AS class_fare_multiplier,
            sl.layout_type,
            b.seat_capacity,
            b.amenities,
            tc.pricing_rules,
            tc.refund_policy
        FROM trips t
        JOIN tenants tn ON tn.id = t.tenant_id
        JOIN tenant_configs tc ON tc.tenant_id = t.tenant_id
        JOIN routes r ON r.id = t.route_id
        JOIN buses b ON b.id = t.bus_id
        JOIN seat_layouts sl ON sl.id = b.layout_id
        LEFT JOIN route_bus_assignments rba ON rba.route_id = r.id AND rba.bus_id = b.id
        WHERE t.id = $1
        "#,
    )
    .bind(trip_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Trip not found".to_string()))?;

    let stops: Vec<PublicTripStopDto> = sqlx::query_as(
        r#"
        SELECT
            ts.stop_sequence,
            ts.stop_id,
            s.name AS stop_name,
            s.city,
            s.address,
            ts.planned_arrival,
            ts.planned_departure,
            ts.estimated_arrival,
            ROUND(rs.fare_from_start_minor::numeric * $2)::bigint AS fare_from_start_minor
        FROM trip_stops ts
        JOIN stops s ON s.id = ts.stop_id
        JOIN trips t ON t.id = ts.trip_id
        JOIN route_stops rs ON rs.route_id = t.route_id AND rs.stop_sequence = ts.stop_sequence
        WHERE ts.trip_id = $1
        ORDER BY ts.stop_sequence ASC
        "#,
    )
    .bind(trip_id)
    .bind(Decimal::from_f64_retain(h.class_fare_multiplier).unwrap_or(Decimal::ONE))
    .fetch_all(&mut *tx)
    .await?;

    let ticket_types: Vec<PublicTripTicketTypeDto> = sqlx::query_as(
        r#"
        SELECT id, code, name, description, fare_multiplier::float8 AS fare_multiplier,
               discount_minor, luggage_allowance_kg, is_refundable, is_reschedulable
        FROM ticket_types
        WHERE is_active = TRUE
        ORDER BY fare_multiplier DESC, created_at ASC
        "#,
    )
    .fetch_all(&mut *tx)
    .await?;

    let reviews_summary = fetch_trip_reviews_in_tx(&mut tx, trip_id, tenant_id).await?;
    tx.commit().await?;

    let addons = parse_pricing_addons(&h.pricing_rules);

    Ok(PublicTripDetailDto {
        trip_id,
        tenant_id,
        operator_name: h.operator_name,
        operator_slug: h.operator_slug,
        operator_verified: h.operator_verified,
        currency: h.currency,
        status: h.status,
        departure_at: h.departure_at,
        route_id: h.route_id,
        route_code: h.route_code,
        route_name: h.route_name,
        total_distance_km: h.total_distance_km,
        bus_id: h.bus_id,
        bus_plate: h.bus_plate,
        bus_class: h.bus_class,
        class_fare_multiplier: h.class_fare_multiplier,
        layout_type: h.layout_type,
        seat_capacity: h.seat_capacity,
        amenities: h.amenities,
        stops,
        ticket_types,
        addon_pricing: TripAddonPricingDto {
            extra_luggage_fee_minor: addons.extra_luggage_fee_minor,
            flexi_fee_percent: addons.flexi_fee_percent,
            flexi_fee_fixed_minor: addons.flexi_fee_fixed_minor,
        },
        refund_policy: h.refund_policy,
        average_rating: reviews_summary.average_overall_rating,
        review_count: reviews_summary.review_count,
        recent_reviews: reviews_summary.reviews,
    })
}

/// Returns public ratings and reviews for a trip's operator.
pub async fn get_public_trip_reviews(
    pool: &PgPool,
    trip_id: Uuid,
) -> AppResult<TripReviewsSummaryDto> {
    let tenant_id = resolve_public_trip_tenant(pool, trip_id).await?;
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let summary = fetch_trip_reviews_in_tx(&mut tx, trip_id, tenant_id).await?;
    tx.commit().await?;
    Ok(summary)
}

// ============================================================================
// Fare Quote & Promo Validation
// ============================================================================

#[derive(Debug, Deserialize, ToSchema)]
pub struct QuoteSeatInput {
    pub seat_id: Uuid,
    pub ticket_type_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct QuoteBookingRequest {
    pub trip_id: Uuid,
    pub from_stop_seq: i32,
    pub to_stop_seq: i32,
    pub seats: Vec<QuoteSeatInput>,
    pub promo_code: Option<String>,
    pub extra_luggage_bags: Option<i32>,
    pub flexi_ticket: Option<bool>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct QuoteSeatBreakdown {
    pub seat_id: Uuid,
    pub seat_number: String,
    pub seat_tier: String,
    pub ticket_type_id: Option<Uuid>,
    pub fare_minor: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AppliedPromoDto {
    pub code: String,
    pub discount_type: String,
    pub discount_value: i64,
    pub discount_minor: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct QuoteBookingResponse {
    pub trip_id: Uuid,
    pub tenant_id: Uuid,
    pub currency: String,
    pub base_segment_fare_minor: i64,
    pub seats: Vec<QuoteSeatBreakdown>,
    pub subtotal_minor: i64,
    pub luggage_bags_extra: i32,
    pub luggage_fee_minor: i64,
    pub flexi_ticket: bool,
    pub flexi_fee_minor: i64,
    pub promo_applied: Option<AppliedPromoDto>,
    pub discount_minor: i64,
    pub total_amount_minor: i64,
}

/// Computes an exact itemized fare quote (per-seat tiers, ticket types, luggage/flexi add-ons,
/// and promo code discount) without locking seats.
pub async fn quote_booking(
    pool: &PgPool,
    tenant_id_opt: Option<Uuid>,
    req: QuoteBookingRequest,
) -> AppResult<QuoteBookingResponse> {
    if req.from_stop_seq >= req.to_stop_seq {
        return Err(AppError::Validation(
            "from_stop_seq must be less than to_stop_seq".to_string(),
        ));
    }
    if req.seats.is_empty() {
        return Err(AppError::Validation(
            "At least one seat must be included in the quote".to_string(),
        ));
    }
    let mut seen = HashSet::with_capacity(req.seats.len());
    for s in &req.seats {
        if !seen.insert(s.seat_id) {
            return Err(AppError::Validation(
                "Duplicate seat_id in quote request".to_string(),
            ));
        }
    }

    let resolved_tenant = resolve_public_trip_tenant(pool, req.trip_id).await?;
    if let Some(explicit) = tenant_id_opt {
        if explicit != resolved_tenant {
            return Err(AppError::NotFound("Trip not found for operator".to_string()));
        }
    }
    let tenant_id = resolved_tenant;

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let (currency, max_seats, pricing_rules): (String, i32, serde_json::Value) = sqlx::query_as(
        "SELECT currency, max_seats_per_order, pricing_rules FROM tenant_configs WHERE tenant_id = $1",
    )
    .bind(tenant_id)
    .fetch_one(&mut *tx)
    .await?;

    if req.seats.len() > max_seats as usize {
        return Err(AppError::Validation(format!(
            "Cannot book more than {max_seats} seats per order"
        )));
    }

    let (raw_base_fare_minor, layout_id, class_fare_mult): (i64, Uuid, f64) = sqlx::query_as(
        r#"
        SELECT GREATEST(rs_to.fare_from_start_minor - rs_from.fare_from_start_minor, 0),
               b.layout_id,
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
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Active trip or route segment not found".to_string()))?;

    let mut seat_breakdowns = Vec::with_capacity(req.seats.len());
    let mut subtotal_minor = 0i64;

    for s in &req.seats {
        #[derive(FromRow)]
        struct SeatInfoRow {
            seat_number: String,
            seat_tier: String,
            price_multiplier: f64,
            is_bookable: bool,
        }
        let info: SeatInfoRow = sqlx::query_as(
            r#"
            SELECT seat_number, seat_tier, price_multiplier::float8 AS price_multiplier, is_bookable
            FROM seats
            WHERE id = $1 AND layout_id = $2
            "#,
        )
        .bind(s.seat_id)
        .bind(layout_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("Seat not found on this trip's bus".to_string()))?;

        if !info.is_bookable {
            return Err(AppError::Validation(format!(
                "Seat {} is not bookable",
                info.seat_number
            )));
        }

        let (type_mult, type_discount): (f64, i64) = if let Some(tt_id) = s.ticket_type_id {
            let found: Option<(f64, i64)> = sqlx::query_as(
                "SELECT fare_multiplier::float8, discount_minor FROM ticket_types WHERE id = $1 AND is_active = TRUE",
            )
            .bind(tt_id)
            .fetch_optional(&mut *tx)
            .await?;
            found.ok_or_else(|| {
                AppError::NotFound("Active ticket type not found for this tenant".to_string())
            })?
        } else {
            (1.0, 0)
        };

        let fare = compute_seat_fare_minor(
            raw_base_fare_minor,
            class_fare_mult,
            info.price_multiplier,
            type_mult,
            type_discount,
        );
        subtotal_minor += fare;
        seat_breakdowns.push(QuoteSeatBreakdown {
            seat_id: s.seat_id,
            seat_number: info.seat_number,
            seat_tier: info.seat_tier,
            ticket_type_id: s.ticket_type_id,
            fare_minor: fare,
        });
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
        &mut tx,
        req.promo_code.as_deref(),
        order_before_discount,
        false,
    )
    .await?;

    tx.commit().await?;

    let discount_minor = promo.as_ref().map(|p| p.discount_minor).unwrap_or(0);
    let total_amount_minor = (order_before_discount - discount_minor).max(0);
    let base_segment_fare_minor =
        ((raw_base_fare_minor as f64) * class_fare_mult).round() as i64;

    Ok(QuoteBookingResponse {
        trip_id: req.trip_id,
        tenant_id,
        currency,
        base_segment_fare_minor,
        seats: seat_breakdowns,
        subtotal_minor,
        luggage_bags_extra,
        luggage_fee_minor,
        flexi_ticket,
        flexi_fee_minor,
        promo_applied: promo.map(|p| AppliedPromoDto {
            code: p.code,
            discount_type: p.discount_type,
            discount_value: p.discount_value,
            discount_minor: p.discount_minor,
        }),
        discount_minor,
        total_amount_minor,
    })
}

// ============================================================================
// Passenger Checkout & Payment
// ============================================================================

#[derive(Debug, Deserialize, ToSchema)]
pub struct CheckoutBookingRequest {
    pub payment_method: String, // CARD, MOBILE_MONEY, WALLET, FREE
    pub provider: Option<String>,
    pub payment_token: Option<String>,
    pub promo_code: Option<String>,
    pub extra_luggage_bags: Option<i32>,
    pub flexi_ticket: Option<bool>,
    pub idempotency_key: Option<String>,
    pub simulate_failure: Option<bool>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CheckoutBookingResponse {
    pub booking_id: Uuid,
    pub tenant_id: Uuid,
    pub pnr: String,
    pub status: String,
    pub payment_status: String,
    pub payment_method: String,
    pub provider: String,
    pub payment_reference: String,
    pub transaction_id: Uuid,
    pub subtotal_minor: i64,
    pub luggage_bags_extra: i32,
    pub luggage_fee_minor: i64,
    pub flexi_ticket: bool,
    pub flexi_fee_minor: i64,
    pub discount_minor: i64,
    pub total_amount_minor: i64,
    pub currency: String,
    pub share_token: Option<String>,
    pub tickets: Vec<IssuedTicketDto>,
}

/// Executes passenger payment checkout for a locked `PENDING_PAYMENT` booking:
/// validates ownership & hold expiry, applies optional add-ons/promo, records a
/// `payment_transactions` audit row (idempotently when `idempotency_key` is provided),
/// confirms seat availability, and issues Ed25519 QR tickets.
pub async fn checkout_booking(
    pool: &PgPool,
    user_id: Uuid,
    booking_id: Uuid,
    req: CheckoutBookingRequest,
) -> AppResult<CheckoutBookingResponse> {
    let payment_method = req.payment_method.trim().to_uppercase();
    if !matches!(
        payment_method.as_str(),
        "CARD" | "MOBILE_MONEY" | "WALLET" | "FREE"
    ) {
        return Err(AppError::Validation(
            "payment_method must be CARD, MOBILE_MONEY, WALLET, or FREE".to_string(),
        ));
    }
    let provider = req
        .provider
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("SANDBOX")
        .to_uppercase();

    let tenant_id = resolve_passenger_booking_tenant(pool, booking_id, user_id).await?;
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    if payment_method != "FREE" {
        let payment_connected: bool = sqlx::query_scalar(
            r#"
            SELECT EXISTS(
                SELECT 1
                FROM tenant_payment_accounts
                WHERE tenant_id = $1
                  AND provider = 'PAYSTACK'
                  AND status = 'CONNECTED'
                  AND paystack_subaccount_code IS NOT NULL
            )
            "#,
        )
        .bind(tenant_id)
        .fetch_one(&mut *tx)
        .await?;

        if !payment_connected {
            return Err(AppError::Conflict(
                "Payments are not configured for this transport company yet".to_string(),
            ));
        }
    }

    let idem_key = req
        .idempotency_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    #[derive(FromRow)]
    struct BookingCheckoutRow {
        pnr: String,
        passenger_user_id: Option<Uuid>,
        hold_id: Option<Uuid>,
        from_stop_seq: i32,
        to_stop_seq: i32,
        status: String,
        subtotal_minor: i64,
        promo_code_id: Option<Uuid>,
        discount_minor: i64,
        luggage_bags_extra: i32,
        luggage_fee_minor: i64,
        flexi_ticket: bool,
        flexi_fee_minor: i64,
        total_amount_minor: i64,
        currency: String,
        share_token: Option<String>,
    }

    let booking: BookingCheckoutRow = sqlx::query_as(
        r#"
        SELECT pnr, passenger_user_id, hold_id, from_stop_seq, to_stop_seq, status,
               subtotal_minor, promo_code_id, discount_minor,
               luggage_bags_extra, luggage_fee_minor, flexi_ticket, flexi_fee_minor,
               total_amount_minor, currency, share_token
        FROM bookings
        WHERE id = $1
        FOR UPDATE
        "#,
    )
    .bind(booking_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Booking not found".to_string()))?;

    if booking.passenger_user_id != Some(user_id) {
        return Err(AppError::Forbidden(
            "You do not own this booking".to_string(),
        ));
    }

    if let Some(key) = idem_key {
        #[derive(FromRow)]
        struct ExistingTxRow {
            id: Uuid,
            booking_id: Uuid,
            payment_method: String,
            provider: String,
            external_ref: Option<String>,
            amount_minor: i64,
            currency: String,
            status: String,
        }
        if let Some(prev_tx) = sqlx::query_as::<_, ExistingTxRow>(
            r#"
            SELECT id, booking_id, payment_method, provider, external_ref, amount_minor, currency, status
            FROM payment_transactions
            WHERE idempotency_key = $1
            "#,
        )
        .bind(key)
        .fetch_optional(&mut *tx)
        .await?
        {
            if prev_tx.booking_id != booking_id {
                return Err(AppError::Conflict(
                    "idempotency_key was already used for a different booking".to_string(),
                ));
            }
            let tickets: Vec<IssuedTicketDto> = if booking.status == "CONFIRMED" {
                sqlx::query_as(
                    r#"
                    SELECT id AS ticket_id, ticket_number, seat_id, passenger_name, fare_minor,
                           qr_payload, qr_signature, boarding_status
                    FROM tickets WHERE booking_id = $1
                    "#,
                )
                .bind(booking_id)
                .fetch_all(&mut *tx)
                .await?
            } else {
                Vec::new()
            };
            let mapped_payment_status = match prev_tx.status.as_str() {
                "SUCCEEDED" => "PAID",
                "REFUNDED" => "REFUNDED",
                "FAILED" => "FAILED",
                _ => "PENDING",
            };
            tx.commit().await?;
            return Ok(CheckoutBookingResponse {
                booking_id,
                tenant_id,
                pnr: booking.pnr,
                status: booking.status,
                payment_status: mapped_payment_status.to_string(),
                payment_method: prev_tx.payment_method,
                provider: prev_tx.provider,
                payment_reference: prev_tx.external_ref.unwrap_or_default(),
                transaction_id: prev_tx.id,
                subtotal_minor: booking.subtotal_minor,
                luggage_bags_extra: booking.luggage_bags_extra,
                luggage_fee_minor: booking.luggage_fee_minor,
                flexi_ticket: booking.flexi_ticket,
                flexi_fee_minor: booking.flexi_fee_minor,
                discount_minor: booking.discount_minor,
                total_amount_minor: prev_tx.amount_minor,
                currency: prev_tx.currency,
                share_token: booking.share_token,
                tickets,
            });
        }
    }

    if booking.status == "CONFIRMED" {
        return Err(AppError::Conflict(
            "Booking is already paid and confirmed".to_string(),
        ));
    }
    if booking.status != "PENDING_PAYMENT" {
        return Err(AppError::Conflict(format!(
            "Booking cannot be checked out from status {}",
            booking.status
        )));
    }

    let hold_uuid = booking
        .hold_id
        .ok_or_else(|| AppError::Conflict("Missing seat hold reference".to_string()))?;

    let valid_hold_segments: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(*)
        FROM seat_availability
        WHERE hold_id = $1 AND status = 'LOCKED' AND expires_at > NOW()
        "#,
    )
    .bind(hold_uuid)
    .fetch_one(&mut *tx)
    .await?;

    let ticket_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM tickets WHERE booking_id = $1",
    )
    .bind(booking_id)
    .fetch_one(&mut *tx)
    .await?;
    let expected_hold_segments = ticket_count * i64::from(booking.to_stop_seq - booking.from_stop_seq);

    if expected_hold_segments <= 0 || valid_hold_segments != expected_hold_segments {
        sqlx::query("UPDATE bookings SET status = 'EXPIRED', updated_at = NOW() WHERE id = $1")
            .bind(booking_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        return Err(AppError::Conflict(
            "Seat hold expired before payment; please re-select your seats".to_string(),
        ));
    }

    // Recompute add-ons / promo if provided at checkout
    let pricing_rules: serde_json::Value =
        sqlx::query_scalar("SELECT pricing_rules FROM tenant_configs WHERE tenant_id = $1")
            .bind(tenant_id)
            .fetch_one(&mut *tx)
            .await?;
    let addons_cfg = parse_pricing_addons(&pricing_rules);

    let subtotal_minor = if booking.subtotal_minor > 0 {
        booking.subtotal_minor
    } else {
        booking.total_amount_minor
    };

    let req_bags = req.extra_luggage_bags.or(Some(booking.luggage_bags_extra));
    let req_flexi = req.flexi_ticket.or(Some(booking.flexi_ticket));
    let (luggage_bags_extra, luggage_fee_minor, flexi_ticket, flexi_fee_minor) =
        compute_addon_fees(subtotal_minor, req_bags, req_flexi, &addons_cfg)?;

    let order_before_discount = subtotal_minor + luggage_fee_minor + flexi_fee_minor;

    let (promo_code_id, discount_minor) = if req.promo_code.is_some() {
        let p = resolve_and_apply_promo_in_tx(
            &mut tx,
            req.promo_code.as_deref(),
            order_before_discount,
            true,
        )
        .await?;
        (
            p.as_ref().map(|x| x.promo_code_id),
            p.as_ref().map(|x| x.discount_minor).unwrap_or(0),
        )
    } else if let Some(existing_pid) = booking.promo_code_id {
        let existing_code: Option<String> =
            sqlx::query_scalar("SELECT code FROM promo_codes WHERE id = $1")
                .bind(existing_pid)
                .fetch_optional(&mut *tx)
                .await?;
        if let Some(code) = existing_code {
            let p = resolve_and_apply_promo_in_tx(
                &mut tx,
                Some(&code),
                order_before_discount,
                true,
            )
            .await?;
            (
                p.as_ref().map(|x| x.promo_code_id),
                p.as_ref().map(|x| x.discount_minor).unwrap_or(0),
            )
        } else {
            (None, 0)
        }
    } else {
        (None, 0)
    };

    let total_amount_minor = (order_before_discount - discount_minor).max(0);
    if payment_method == "FREE" && total_amount_minor > 0 {
        return Err(AppError::Validation(
            "FREE payment_method is only allowed when total_amount_minor is 0".to_string(),
        ));
    }

    let payment_ref = format!(
        "PAY-{}",
        Uuid::new_v4().to_string()[..12].to_uppercase()
    );
    let simulate_failure = req.simulate_failure.unwrap_or(false)
        || req
            .payment_token
            .as_deref()
            .is_some_and(|t| t.trim().eq_ignore_ascii_case("tok_fail"));

    if simulate_failure {
        let tx_id: Uuid = sqlx::query_scalar(
            r#"
            INSERT INTO payment_transactions (
                tenant_id, booking_id, passenger_user_id, payment_method, provider,
                external_ref, idempotency_key, amount_minor, currency, status
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'FAILED')
            RETURNING id
            "#,
        )
        .bind(tenant_id)
        .bind(booking_id)
        .bind(user_id)
        .bind(&payment_method)
        .bind(&provider)
        .bind(&payment_ref)
        .bind(idem_key)
        .bind(total_amount_minor)
        .bind(&booking.currency)
        .fetch_one(&mut *tx)
        .await?;

        sqlx::query(
            r#"
            UPDATE bookings
            SET subtotal_minor = $2,
                promo_code_id = $3,
                discount_minor = $4,
                luggage_bags_extra = $5,
                luggage_fee_minor = $6,
                flexi_ticket = $7,
                flexi_fee_minor = $8,
                total_amount_minor = $9,
                payment_method = $10,
                payment_status = 'FAILED',
                payment_reference = $11,
                updated_at = NOW()
            WHERE id = $1
            "#,
        )
        .bind(booking_id)
        .bind(subtotal_minor)
        .bind(promo_code_id)
        .bind(discount_minor)
        .bind(luggage_bags_extra)
        .bind(luggage_fee_minor)
        .bind(flexi_ticket)
        .bind(flexi_fee_minor)
        .bind(total_amount_minor)
        .bind(&payment_method)
        .bind(&payment_ref)
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;

        return Ok(CheckoutBookingResponse {
            booking_id,
            tenant_id,
            pnr: booking.pnr,
            status: "PENDING_PAYMENT".to_string(),
            payment_status: "FAILED".to_string(),
            payment_method,
            provider,
            payment_reference: payment_ref,
            transaction_id: tx_id,
            subtotal_minor,
            luggage_bags_extra,
            luggage_fee_minor,
            flexi_ticket,
            flexi_fee_minor,
            discount_minor,
            total_amount_minor,
            currency: booking.currency,
            share_token: booking.share_token,
            tickets: Vec::new(),
        });
    }

    let share_token = booking.share_token.unwrap_or_else(generate_share_token);

    sqlx::query(
        r#"
        UPDATE bookings
        SET subtotal_minor = $2,
            promo_code_id = $3,
            discount_minor = $4,
            luggage_bags_extra = $5,
            luggage_fee_minor = $6,
            flexi_ticket = $7,
            flexi_fee_minor = $8,
            total_amount_minor = $9,
            payment_method = $10,
            payment_status = 'PAID',
            payment_reference = $11,
            share_token = $12,
            updated_at = NOW()
        WHERE id = $1
        "#,
    )
    .bind(booking_id)
    .bind(subtotal_minor)
    .bind(promo_code_id)
    .bind(discount_minor)
    .bind(luggage_bags_extra)
    .bind(luggage_fee_minor)
    .bind(flexi_ticket)
    .bind(flexi_fee_minor)
    .bind(total_amount_minor)
    .bind(&payment_method)
    .bind(&payment_ref)
    .bind(&share_token)
    .execute(&mut *tx)
    .await?;

    let tx_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO payment_transactions (
            tenant_id, booking_id, passenger_user_id, payment_method, provider,
            external_ref, idempotency_key, amount_minor, currency, status
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'SUCCEEDED')
        RETURNING id
        "#,
    )
    .bind(tenant_id)
    .bind(booking_id)
    .bind(user_id)
    .bind(&payment_method)
    .bind(&provider)
    .bind(&payment_ref)
    .bind(idem_key)
    .bind(total_amount_minor)
    .bind(&booking.currency)
    .fetch_one(&mut *tx)
    .await?;

    let confirmed = confirm_booking_in_tx(&mut tx, tenant_id, booking_id).await?;
    tx.commit().await?;

    Ok(CheckoutBookingResponse {
        booking_id,
        tenant_id,
        pnr: confirmed.pnr,
        status: confirmed.status,
        payment_status: "PAID".to_string(),
        payment_method,
        provider,
        payment_reference: payment_ref,
        transaction_id: tx_id,
        subtotal_minor,
        luggage_bags_extra,
        luggage_fee_minor,
        flexi_ticket,
        flexi_fee_minor,
        discount_minor,
        total_amount_minor,
        currency: booking.currency,
        share_token: Some(share_token),
        tickets: confirmed.tickets,
    })
}

// ============================================================================
// My Bookings, Detail, Share-My-Trip, Self-Service Cancel/Reschedule, Reviews
// ============================================================================

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct PassengerBookingSummaryDto {
    pub booking_id: Uuid,
    pub tenant_id: Uuid,
    pub operator_name: String,
    pub pnr: String,
    pub status: String,
    pub payment_status: String,
    pub trip_id: Uuid,
    pub trip_status: String,
    pub route_name: String,
    pub origin_stop: String,
    pub origin_city: String,
    pub destination_stop: String,
    pub destination_city: String,
    pub departure_at: DateTime<Utc>,
    pub bus_plate: String,
    pub bus_class: String,
    pub seat_numbers: Vec<String>,
    pub ticket_count: i64,
    pub total_amount_minor: i64,
    pub currency: String,
    pub share_token: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct PassengerTicketDetailDto {
    pub ticket_id: Uuid,
    pub ticket_number: Option<String>,
    pub seat_id: Uuid,
    pub seat_number: String,
    pub seat_tier: String,
    pub passenger_name: String,
    pub passenger_phone: Option<String>,
    pub ticket_type_id: Option<Uuid>,
    pub fare_minor: i64,
    pub qr_payload: String,
    pub qr_signature: String,
    pub boarding_status: String,
    pub boarded_at: Option<DateTime<Utc>>,
    pub alighted_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct TripReviewDto {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub booking_id: Uuid,
    pub trip_id: Uuid,
    pub passenger_user_id: Uuid,
    pub overall_rating: i16,
    pub driver_rating: Option<i16>,
    pub bus_rating: Option<i16>,
    pub comment: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PassengerBookingDetailDto {
    pub booking_id: Uuid,
    pub tenant_id: Uuid,
    pub operator_name: String,
    pub pnr: String,
    pub status: String,
    pub payment_status: String,
    pub payment_method: Option<String>,
    pub payment_reference: Option<String>,
    pub channel: String,
    pub trip_id: Uuid,
    pub trip_status: String,
    pub route_name: String,
    pub from_stop_seq: i32,
    pub origin_stop: String,
    pub origin_city: String,
    pub to_stop_seq: i32,
    pub destination_stop: String,
    pub destination_city: String,
    pub departure_at: DateTime<Utc>,
    pub bus_plate: String,
    pub bus_class: String,
    pub layout_type: String,
    pub subtotal_minor: i64,
    pub luggage_bags_extra: i32,
    pub luggage_fee_minor: i64,
    pub flexi_ticket: bool,
    pub flexi_fee_minor: i64,
    pub discount_minor: i64,
    pub total_amount_minor: i64,
    pub refund_amount_minor: i64,
    pub currency: String,
    pub share_token: Option<String>,
    pub cancellation_reason: Option<String>,
    pub cancelled_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub tickets: Vec<PassengerTicketDetailDto>,
    pub review: Option<TripReviewDto>,
}

/// Lists all bookings owned by the authenticated passenger across every operator.
pub async fn list_passenger_bookings(
    pool: &PgPool,
    user_id: Uuid,
    status_filter: Option<String>,
    upcoming_only: Option<bool>,
) -> AppResult<Vec<PassengerBookingSummaryDto>> {
    let mut user_tx = begin_user_tx(pool, user_id).await?;
    let tenant_ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT tenant_id FROM bookings WHERE passenger_user_id = $1",
    )
    .bind(user_id)
    .fetch_all(&mut *user_tx)
    .await?;
    user_tx.commit().await?;

    let status_norm = status_filter
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_uppercase);
    let upcoming = upcoming_only.unwrap_or(false);
    let now = Utc::now();

    let mut all = Vec::new();
    for tid in tenant_ids {
        let mut tx = begin_tenant_tx(pool, tid).await?;
        let rows: Vec<PassengerBookingSummaryDto> = sqlx::query_as(
            r#"
            SELECT
                b.id AS booking_id,
                b.tenant_id,
                tn.name AS operator_name,
                b.pnr,
                b.status,
                b.payment_status,
                t.id AS trip_id,
                t.status AS trip_status,
                r.name AS route_name,
                s_from.name AS origin_stop,
                s_from.city AS origin_city,
                s_to.name AS destination_stop,
                s_to.city AS destination_city,
                ts_from.planned_departure AS departure_at,
                bu.plate_number AS bus_plate,
                bu.bus_class,
                COALESCE(ARRAY_AGG(s.seat_number ORDER BY s.seat_number) FILTER (WHERE s.id IS NOT NULL), '{}') AS seat_numbers,
                COUNT(tk.id) AS ticket_count,
                b.total_amount_minor,
                b.currency,
                b.share_token,
                b.created_at
            FROM bookings b
            JOIN tenants tn ON tn.id = b.tenant_id
            JOIN trips t ON t.id = b.trip_id
            JOIN routes r ON r.id = t.route_id
            JOIN buses bu ON bu.id = t.bus_id
            JOIN trip_stops ts_from ON ts_from.trip_id = t.id AND ts_from.stop_sequence = b.from_stop_seq
            JOIN stops s_from ON s_from.id = ts_from.stop_id
            JOIN trip_stops ts_to ON ts_to.trip_id = t.id AND ts_to.stop_sequence = b.to_stop_seq
            JOIN stops s_to ON s_to.id = ts_to.stop_id
            LEFT JOIN tickets tk ON tk.booking_id = b.id
            LEFT JOIN seats s ON s.id = tk.seat_id
            WHERE b.passenger_user_id = $1
            GROUP BY b.id, tn.name, t.id, r.name, s_from.name, s_from.city, s_to.name, s_to.city,
                     ts_from.planned_departure, bu.plate_number, bu.bus_class
            ORDER BY b.created_at DESC
            "#,
        )
        .bind(user_id)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;

        for row in rows {
            if let Some(ref st) = status_norm {
                if row.status != *st {
                    continue;
                }
            }
            if upcoming
                && (row.departure_at < now
                    || matches!(row.status.as_str(), "CANCELLED" | "REFUNDED" | "EXPIRED"))
            {
                continue;
            }
            all.push(row);
        }
    }

    all.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(all)
}

/// Returns full details, signed QR tickets, and fare breakdown for a passenger's booking.
pub async fn get_passenger_booking_detail(
    pool: &PgPool,
    user_id: Uuid,
    booking_id: Uuid,
) -> AppResult<PassengerBookingDetailDto> {
    let tenant_id = resolve_passenger_booking_tenant(pool, booking_id, user_id).await?;
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    #[derive(FromRow)]
    struct HeaderRow {
        tenant_id: Uuid,
        operator_name: String,
        pnr: String,
        status: String,
        payment_status: String,
        payment_method: Option<String>,
        payment_reference: Option<String>,
        channel: String,
        trip_id: Uuid,
        trip_status: String,
        route_name: String,
        from_stop_seq: i32,
        origin_stop: String,
        origin_city: String,
        to_stop_seq: i32,
        destination_stop: String,
        destination_city: String,
        departure_at: DateTime<Utc>,
        bus_plate: String,
        bus_class: String,
        layout_type: String,
        subtotal_minor: i64,
        luggage_bags_extra: i32,
        luggage_fee_minor: i64,
        flexi_ticket: bool,
        flexi_fee_minor: i64,
        discount_minor: i64,
        total_amount_minor: i64,
        refund_amount_minor: i64,
        currency: String,
        share_token: Option<String>,
        cancellation_reason: Option<String>,
        cancelled_at: Option<DateTime<Utc>>,
        created_at: DateTime<Utc>,
    }

    let h: HeaderRow = sqlx::query_as(
        r#"
        SELECT
            b.tenant_id,
            tn.name AS operator_name,
            b.pnr,
            b.status,
            b.payment_status,
            b.payment_method,
            b.payment_reference,
            b.channel,
            t.id AS trip_id,
            t.status AS trip_status,
            r.name AS route_name,
            b.from_stop_seq,
            s_from.name AS origin_stop,
            s_from.city AS origin_city,
            b.to_stop_seq,
            s_to.name AS destination_stop,
            s_to.city AS destination_city,
            ts_from.planned_departure AS departure_at,
            bu.plate_number AS bus_plate,
            bu.bus_class,
            sl.layout_type,
            b.subtotal_minor,
            b.luggage_bags_extra,
            b.luggage_fee_minor,
            b.flexi_ticket,
            b.flexi_fee_minor,
            b.discount_minor,
            b.total_amount_minor,
            b.refund_amount_minor,
            b.currency,
            b.share_token,
            b.cancellation_reason,
            b.cancelled_at,
            b.created_at
        FROM bookings b
        JOIN tenants tn ON tn.id = b.tenant_id
        JOIN trips t ON t.id = b.trip_id
        JOIN routes r ON r.id = t.route_id
        JOIN buses bu ON bu.id = t.bus_id
        JOIN seat_layouts sl ON sl.id = bu.layout_id
        JOIN trip_stops ts_from ON ts_from.trip_id = t.id AND ts_from.stop_sequence = b.from_stop_seq
        JOIN stops s_from ON s_from.id = ts_from.stop_id
        JOIN trip_stops ts_to ON ts_to.trip_id = t.id AND ts_to.stop_sequence = b.to_stop_seq
        JOIN stops s_to ON s_to.id = ts_to.stop_id
        WHERE b.id = $1 AND b.passenger_user_id = $2
        "#,
    )
    .bind(booking_id)
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Booking not found".to_string()))?;

    let tickets: Vec<PassengerTicketDetailDto> = sqlx::query_as(
        r#"
        SELECT
            tk.id AS ticket_id,
            tk.ticket_number,
            tk.seat_id,
            s.seat_number,
            s.seat_tier,
            tk.passenger_name,
            tk.passenger_phone,
            tk.ticket_type_id,
            tk.fare_minor,
            tk.qr_payload,
            tk.qr_signature,
            tk.boarding_status,
            tk.boarded_at,
            tk.alighted_at
        FROM tickets tk
        JOIN seats s ON s.id = tk.seat_id
        WHERE tk.booking_id = $1
        ORDER BY s.seat_number ASC
        "#,
    )
    .bind(booking_id)
    .fetch_all(&mut *tx)
    .await?;

    let review: Option<TripReviewDto> = sqlx::query_as(
        r#"
        SELECT id, tenant_id, booking_id, trip_id, passenger_user_id,
               overall_rating, driver_rating, bus_rating, comment, created_at
        FROM trip_reviews
        WHERE booking_id = $1
        "#,
    )
    .bind(booking_id)
    .fetch_optional(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(PassengerBookingDetailDto {
        booking_id,
        tenant_id: h.tenant_id,
        operator_name: h.operator_name,
        pnr: h.pnr,
        status: h.status,
        payment_status: h.payment_status,
        payment_method: h.payment_method,
        payment_reference: h.payment_reference,
        channel: h.channel,
        trip_id: h.trip_id,
        trip_status: h.trip_status,
        route_name: h.route_name,
        from_stop_seq: h.from_stop_seq,
        origin_stop: h.origin_stop,
        origin_city: h.origin_city,
        to_stop_seq: h.to_stop_seq,
        destination_stop: h.destination_stop,
        destination_city: h.destination_city,
        departure_at: h.departure_at,
        bus_plate: h.bus_plate,
        bus_class: h.bus_class,
        layout_type: h.layout_type,
        subtotal_minor: h.subtotal_minor,
        luggage_bags_extra: h.luggage_bags_extra,
        luggage_fee_minor: h.luggage_fee_minor,
        flexi_ticket: h.flexi_ticket,
        flexi_fee_minor: h.flexi_fee_minor,
        discount_minor: h.discount_minor,
        total_amount_minor: h.total_amount_minor,
        refund_amount_minor: h.refund_amount_minor,
        currency: h.currency,
        share_token: h.share_token,
        cancellation_reason: h.cancellation_reason,
        cancelled_at: h.cancelled_at,
        created_at: h.created_at,
        tickets,
        review,
    })
}

// ============================================================================
// Share-My-Trip
// ============================================================================

#[derive(Debug, Serialize, ToSchema)]
pub struct ShareTripResponse {
    pub booking_id: Uuid,
    pub share_token: Option<String>,
    pub share_path: Option<String>,
    pub active: bool,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SharedTripStopDto {
    pub stop_sequence: i32,
    pub stop_name: String,
    pub city: String,
    pub planned_arrival: DateTime<Utc>,
    pub estimated_arrival: Option<DateTime<Utc>>,
    pub actual_arrival: Option<DateTime<Utc>>,
    pub actual_departure: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SharedTripViewDto {
    pub trip_id: Uuid,
    pub operator_name: String,
    pub route_name: String,
    pub trip_status: String,
    pub bus_plate: String,
    pub bus_class: String,
    pub origin_stop: String,
    pub origin_city: String,
    pub destination_stop: String,
    pub destination_city: String,
    pub departure_at: DateTime<Utc>,
    pub estimated_arrival: Option<DateTime<Utc>>,
    pub passenger_first_names: Vec<String>,
    pub stops: Vec<SharedTripStopDto>,
}

/// Generates (or returns) a shareable live tracking token for family & friends.
pub async fn create_or_get_share_link(
    pool: &PgPool,
    user_id: Uuid,
    booking_id: Uuid,
) -> AppResult<ShareTripResponse> {
    let tenant_id = resolve_passenger_booking_tenant(pool, booking_id, user_id).await?;
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    let row: Option<(String, Option<String>)> = sqlx::query_as(
        "SELECT status, share_token FROM bookings WHERE id = $1 AND passenger_user_id = $2 FOR UPDATE",
    )
    .bind(booking_id)
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?;

    let (status, existing_token) =
        row.ok_or_else(|| AppError::NotFound("Booking not found".to_string()))?;

    if !matches!(status.as_str(), "CONFIRMED" | "PENDING_PAYMENT") {
        return Err(AppError::Conflict(format!(
            "Cannot share a booking in status {status}"
        )));
    }

    let token = match existing_token {
        Some(t) => t,
        None => {
            let new_tok = generate_share_token();
            sqlx::query("UPDATE bookings SET share_token = $2, updated_at = NOW() WHERE id = $1")
                .bind(booking_id)
                .bind(&new_tok)
                .execute(&mut *tx)
                .await?;
            new_tok
        }
    };

    tx.commit().await?;

    Ok(ShareTripResponse {
        booking_id,
        share_path: Some(format!("/api/v1/public/share/{token}")),
        share_token: Some(token),
        active: true,
    })
}

/// Revokes the active Share-My-Trip link on a passenger booking.
pub async fn revoke_share_link(
    pool: &PgPool,
    user_id: Uuid,
    booking_id: Uuid,
) -> AppResult<ShareTripResponse> {
    let tenant_id = resolve_passenger_booking_tenant(pool, booking_id, user_id).await?;
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    let res = sqlx::query(
        "UPDATE bookings SET share_token = NULL, updated_at = NOW() WHERE id = $1 AND passenger_user_id = $2",
    )
    .bind(booking_id)
    .bind(user_id)
    .execute(&mut *tx)
    .await?;

    if res.rows_affected() == 0 {
        return Err(AppError::NotFound("Booking not found".to_string()));
    }
    tx.commit().await?;

    Ok(ShareTripResponse {
        booking_id,
        share_token: None,
        share_path: None,
        active: false,
    })
}

/// Resolves a public Share-My-Trip view without exposing sensitive PII (phone numbers or QR secrets).
pub async fn get_shared_trip_view(pool: &PgPool, share_token: &str) -> AppResult<SharedTripViewDto> {
    let (booking_id, tenant_id, trip_id) = resolve_share_token_target(pool, share_token).await?;
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    #[derive(FromRow)]
    struct ShareHeaderRow {
        operator_name: String,
        route_name: String,
        trip_status: String,
        bus_plate: String,
        bus_class: String,
        origin_stop: String,
        origin_city: String,
        destination_stop: String,
        destination_city: String,
        departure_at: DateTime<Utc>,
        estimated_arrival: Option<DateTime<Utc>>,
    }

    let h: ShareHeaderRow = sqlx::query_as(
        r#"
        SELECT
            tn.name AS operator_name,
            r.name AS route_name,
            t.status AS trip_status,
            bu.plate_number AS bus_plate,
            bu.bus_class,
            s_from.name AS origin_stop,
            s_from.city AS origin_city,
            s_to.name AS destination_stop,
            s_to.city AS destination_city,
            ts_from.planned_departure AS departure_at,
            COALESCE(ts_to.estimated_arrival, ts_to.planned_arrival) AS estimated_arrival
        FROM bookings b
        JOIN tenants tn ON tn.id = b.tenant_id
        JOIN trips t ON t.id = b.trip_id
        JOIN routes r ON r.id = t.route_id
        JOIN buses bu ON bu.id = t.bus_id
        JOIN trip_stops ts_from ON ts_from.trip_id = t.id AND ts_from.stop_sequence = b.from_stop_seq
        JOIN stops s_from ON s_from.id = ts_from.stop_id
        JOIN trip_stops ts_to ON ts_to.trip_id = t.id AND ts_to.stop_sequence = b.to_stop_seq
        JOIN stops s_to ON s_to.id = ts_to.stop_id
        WHERE b.id = $1 AND b.trip_id = $2
        "#,
    )
    .bind(booking_id)
    .bind(trip_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Shared trip not found".to_string()))?;

    let passenger_first_names: Vec<String> = sqlx::query_scalar(
        r#"
        SELECT DISTINCT SPLIT_PART(passenger_name, ' ', 1)
        FROM tickets
        WHERE booking_id = $1 AND boarding_status != 'CANCELLED'
        ORDER BY 1
        "#,
    )
    .bind(booking_id)
    .fetch_all(&mut *tx)
    .await?;

    let stops: Vec<SharedTripStopDto> = sqlx::query_as(
        r#"
        SELECT
            ts.stop_sequence,
            s.name AS stop_name,
            s.city,
            ts.planned_arrival,
            ts.estimated_arrival,
            ts.actual_arrival,
            ts.actual_departure
        FROM trip_stops ts
        JOIN stops s ON s.id = ts.stop_id
        WHERE ts.trip_id = $1
        ORDER BY ts.stop_sequence ASC
        "#,
    )
    .bind(trip_id)
    .fetch_all(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(SharedTripViewDto {
        trip_id,
        operator_name: h.operator_name,
        route_name: h.route_name,
        trip_status: h.trip_status,
        bus_plate: h.bus_plate,
        bus_class: h.bus_class,
        origin_stop: h.origin_stop,
        origin_city: h.origin_city,
        destination_stop: h.destination_stop,
        destination_city: h.destination_city,
        departure_at: h.departure_at,
        estimated_arrival: h.estimated_arrival,
        passenger_first_names,
        stops,
    })
}

// ============================================================================
// Self-Service Cancellation & Policy-Driven Refund
// ============================================================================

#[derive(Debug, Deserialize, ToSchema)]
pub struct PassengerCancelRequest {
    pub reason: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PassengerCancelResponse {
    pub booking_id: Uuid,
    pub pnr: String,
    pub status: String,
    pub payment_status: String,
    pub refund_percent: i64,
    pub refund_amount_minor: i64,
    pub currency: String,
}

/// Evaluates the tenant's `refund_policy` tiers (or default tiers when `[]`),
/// ensuring Flexi-Ticket holders receive 100% refund prior to departure.
pub fn evaluate_refund_percent(
    refund_policy: &serde_json::Value,
    hours_until_departure: f64,
    flexi_ticket: bool,
) -> i64 {
    if hours_until_departure <= 0.0 {
        return 0;
    }

    let mut matched_percent: Option<i64> = None;
    if let Some(arr) = refund_policy.as_array() {
        let mut best_threshold = f64::NEG_INFINITY;
        for item in arr {
            let min_h = item
                .get("min_hours_before_departure")
                .and_then(|v| v.as_f64());
            let pct = item.get("refund_percent").and_then(|v| v.as_i64());
            if let (Some(h), Some(p)) = (min_h, pct) {
                if hours_until_departure >= h && h >= best_threshold {
                    best_threshold = h;
                    matched_percent = Some(p.clamp(0, 100));
                }
            }
        }
    }

    let base_pct = matched_percent.unwrap_or_else(|| {
        if hours_until_departure >= 24.0 {
            100
        } else if hours_until_departure >= 6.0 {
            50
        } else {
            0
        }
    });

    if flexi_ticket {
        base_pct.max(100)
    } else {
        base_pct.clamp(0, 100)
    }
}

/// Allows a passenger to cancel their booking, release seat inventory, and receive
/// a policy-driven refund before boarding/departure.
pub async fn cancel_passenger_booking(
    pool: &PgPool,
    user_id: Uuid,
    booking_id: Uuid,
    req: PassengerCancelRequest,
) -> AppResult<PassengerCancelResponse> {
    let tenant_id = resolve_passenger_booking_tenant(pool, booking_id, user_id).await?;
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    #[derive(FromRow)]
    struct CancelBookingRow {
        pnr: String,
        passenger_user_id: Option<Uuid>,
        trip_id: Uuid,
        from_stop_seq: i32,
        to_stop_seq: i32,
        status: String,
        payment_status: String,
        payment_method: Option<String>,
        total_amount_minor: i64,
        flexi_ticket: bool,
        currency: String,
        trip_status: String,
        departure_at: DateTime<Utc>,
    }

    let row: CancelBookingRow = sqlx::query_as(
        r#"
        SELECT
            b.pnr, b.passenger_user_id, b.trip_id, b.from_stop_seq, b.to_stop_seq,
            b.status, b.payment_status, b.payment_method, b.total_amount_minor,
            b.flexi_ticket, b.currency,
            t.status AS trip_status, ts_from.planned_departure AS departure_at
        FROM bookings b
        JOIN trips t ON t.id = b.trip_id
        JOIN trip_stops ts_from ON ts_from.trip_id = t.id AND ts_from.stop_sequence = b.from_stop_seq
        WHERE b.id = $1
        FOR UPDATE OF b
        "#,
    )
    .bind(booking_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Booking not found".to_string()))?;

    if row.passenger_user_id != Some(user_id) {
        return Err(AppError::Forbidden(
            "You do not own this booking".to_string(),
        ));
    }

    if matches!(row.status.as_str(), "CANCELLED" | "REFUNDED" | "EXPIRED") {
        return Err(AppError::Conflict(format!(
            "Booking is already in status {}",
            row.status
        )));
    }
    if !matches!(row.trip_status.as_str(), "SCHEDULED" | "BOARDING") {
        return Err(AppError::Conflict(format!(
            "Cannot self-cancel after trip status reached {}",
            row.trip_status
        )));
    }

    let boarded_exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM tickets WHERE booking_id = $1 AND boarding_status IN ('BOARDED', 'ALIGHTED'))",
    )
    .bind(booking_id)
    .fetch_one(&mut *tx)
    .await?;
    if boarded_exists {
        return Err(AppError::Conflict(
            "Cannot cancel a booking after a passenger has boarded".to_string(),
        ));
    }

    if !row.flexi_ticket {
        let non_refundable: bool = sqlx::query_scalar(
            r#"
            SELECT EXISTS(
                SELECT 1
                FROM tickets tk
                JOIN ticket_types tt ON tt.id = tk.ticket_type_id
                WHERE tk.booking_id = $1 AND tt.is_refundable = FALSE
            )
            "#,
        )
        .bind(booking_id)
        .fetch_one(&mut *tx)
        .await?;
        if non_refundable {
            return Err(AppError::Conflict(
                "One or more tickets in this booking use a non-refundable fare type".to_string(),
            ));
        }
    }

    let refund_policy: serde_json::Value =
        sqlx::query_scalar("SELECT refund_policy FROM tenant_configs WHERE tenant_id = $1")
            .bind(tenant_id)
            .fetch_one(&mut *tx)
            .await?;

    let hours_until = (row.departure_at - Utc::now()).num_seconds() as f64 / 3600.0;
    let (refund_percent, refund_amount_minor, next_status, next_payment_status) =
        if row.payment_status == "PAID" && row.status == "CONFIRMED" {
            let pct = evaluate_refund_percent(&refund_policy, hours_until, row.flexi_ticket);
            let amt = ((row.total_amount_minor as f64) * (pct as f64) / 100.0).round() as i64;
            if amt > 0 {
                (pct, amt, "REFUNDED".to_string(), "REFUNDED".to_string())
            } else {
                (0, 0, "CANCELLED".to_string(), row.payment_status.clone())
            }
        } else {
            (0, 0, "CANCELLED".to_string(), row.payment_status.clone())
        };

    let seat_ids: Vec<Uuid> =
        sqlx::query_scalar("SELECT seat_id FROM tickets WHERE booking_id = $1")
            .bind(booking_id)
            .fetch_all(&mut *tx)
            .await?;

    sqlx::query(
        r#"
        UPDATE seat_availability
        SET status = 'AVAILABLE', hold_id = NULL, expires_at = NULL
        WHERE trip_id = $1
          AND seat_id = ANY($2)
          AND segment_seq >= $3 AND segment_seq < $4
          AND status IN ('BOOKED', 'LOCKED')
        "#,
    )
    .bind(row.trip_id)
    .bind(&seat_ids)
    .bind(row.from_stop_seq)
    .bind(row.to_stop_seq)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "UPDATE tickets SET boarding_status = 'CANCELLED', updated_at = NOW() WHERE booking_id = $1 AND boarding_status = 'ISSUED'",
    )
    .bind(booking_id)
    .execute(&mut *tx)
    .await?;

    let reason_clean = req
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    sqlx::query(
        r#"
        UPDATE bookings
        SET status = $2,
            payment_status = $3,
            refund_amount_minor = $4,
            cancelled_at = NOW(),
            cancellation_reason = $5,
            share_token = NULL,
            updated_at = NOW()
        WHERE id = $1
        "#,
    )
    .bind(booking_id)
    .bind(&next_status)
    .bind(&next_payment_status)
    .bind(refund_amount_minor)
    .bind(&reason_clean)
    .execute(&mut *tx)
    .await?;

    if refund_amount_minor > 0 {
        let pm = row
            .payment_method
            .as_deref()
            .filter(|m| matches!(*m, "CARD" | "MOBILE_MONEY" | "WALLET" | "CASH" | "FREE"))
            .unwrap_or("CARD");
        sqlx::query(
            r#"
            INSERT INTO payment_transactions (
                tenant_id, booking_id, passenger_user_id, payment_method, provider,
                external_ref, amount_minor, currency, status
            )
            VALUES ($1, $2, $3, $4, 'SANDBOX', $5, $6, $7, 'REFUNDED')
            "#,
        )
        .bind(tenant_id)
        .bind(booking_id)
        .bind(user_id)
        .bind(pm)
        .bind(format!("REF-{}", Uuid::new_v4().to_string()[..10].to_uppercase()))
        .bind(refund_amount_minor)
        .bind(&row.currency)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;

    Ok(PassengerCancelResponse {
        booking_id,
        pnr: row.pnr,
        status: next_status,
        payment_status: next_payment_status,
        refund_percent,
        refund_amount_minor,
        currency: row.currency,
    })
}

// ============================================================================
// Self-Service Rescheduling
// ============================================================================

#[derive(Debug, Deserialize, ToSchema)]
pub struct RescheduleBookingRequest {
    pub new_trip_id: Uuid,
    pub new_from_stop_seq: Option<i32>,
    pub new_to_stop_seq: Option<i32>,
    pub seat_ids: Vec<Uuid>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RescheduleBookingResponse {
    pub booking_id: Uuid,
    pub pnr: String,
    pub old_trip_id: Uuid,
    pub new_trip_id: Uuid,
    pub old_total_amount_minor: i64,
    pub new_total_amount_minor: i64,
    pub fare_difference_minor: i64,
    pub currency: String,
    pub tickets: Vec<IssuedTicketDto>,
}

/// Moves a confirmed passenger booking to another upcoming trip of the same operator,
/// atomically swapping seat inventory and re-signing Ed25519 QR tickets.
pub async fn reschedule_passenger_booking(
    pool: &PgPool,
    user_id: Uuid,
    booking_id: Uuid,
    req: RescheduleBookingRequest,
) -> AppResult<RescheduleBookingResponse> {
    if req.seat_ids.is_empty() {
        return Err(AppError::Validation(
            "seat_ids must include one seat per ticket in the booking".to_string(),
        ));
    }
    let mut seen_new_seats = HashSet::with_capacity(req.seat_ids.len());
    for sid in &req.seat_ids {
        if !seen_new_seats.insert(*sid) {
            return Err(AppError::Validation(
                "Duplicate seat_id in reschedule request".to_string(),
            ));
        }
    }

    let tenant_id = resolve_passenger_booking_tenant(pool, booking_id, user_id).await?;
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    #[derive(FromRow)]
    struct OldBookingRow {
        pnr: String,
        passenger_user_id: Option<Uuid>,
        trip_id: Uuid,
        from_stop_seq: i32,
        to_stop_seq: i32,
        status: String,
        flexi_ticket: bool,
        luggage_fee_minor: i64,
        flexi_fee_minor: i64,
        discount_minor: i64,
        total_amount_minor: i64,
        payment_method: Option<String>,
        currency: String,
        old_trip_status: String,
    }

    let old: OldBookingRow = sqlx::query_as(
        r#"
        SELECT
            b.pnr, b.passenger_user_id, b.trip_id, b.from_stop_seq, b.to_stop_seq,
            b.status, b.flexi_ticket, b.luggage_fee_minor, b.flexi_fee_minor,
            b.discount_minor, b.total_amount_minor, b.payment_method, b.currency,
            t.status AS old_trip_status
        FROM bookings b
        JOIN trips t ON t.id = b.trip_id
        WHERE b.id = $1
        FOR UPDATE OF b
        "#,
    )
    .bind(booking_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Booking not found".to_string()))?;

    if old.passenger_user_id != Some(user_id) {
        return Err(AppError::Forbidden(
            "You do not own this booking".to_string(),
        ));
    }
    if old.status != "CONFIRMED" {
        return Err(AppError::Conflict(format!(
            "Only CONFIRMED bookings can be rescheduled (current status: {})",
            old.status
        )));
    }
    if !matches!(old.old_trip_status.as_str(), "SCHEDULED" | "BOARDING") {
        return Err(AppError::Conflict(
            "Cannot reschedule after the original trip has departed".to_string(),
        ));
    }

    #[derive(FromRow)]
    struct OldTicketRow {
        id: Uuid,
        ticket_number: Option<String>,
        seat_id: Uuid,
        passenger_name: String,
        ticket_type_id: Option<Uuid>,
        boarding_status: String,
    }

    let old_tickets: Vec<OldTicketRow> = sqlx::query_as(
        r#"
        SELECT id, ticket_number, seat_id, passenger_name, ticket_type_id, boarding_status
        FROM tickets
        WHERE booking_id = $1
        ORDER BY created_at ASC
        "#,
    )
    .bind(booking_id)
    .fetch_all(&mut *tx)
    .await?;

    if old_tickets
        .iter()
        .any(|t| matches!(t.boarding_status.as_str(), "BOARDED" | "ALIGHTED" | "CANCELLED"))
    {
        return Err(AppError::Conflict(
            "Cannot reschedule tickets that are already boarded, alighted, or cancelled".to_string(),
        ));
    }
    if req.seat_ids.len() != old_tickets.len() {
        return Err(AppError::Validation(format!(
            "Expected {} seat_ids to match the booking's tickets, got {}",
            old_tickets.len(),
            req.seat_ids.len()
        )));
    }

    if !old.flexi_ticket {
        let non_reschedulable: bool = sqlx::query_scalar(
            r#"
            SELECT EXISTS(
                SELECT 1
                FROM tickets tk
                JOIN ticket_types tt ON tt.id = tk.ticket_type_id
                WHERE tk.booking_id = $1 AND tt.is_reschedulable = FALSE
            )
            "#,
        )
        .bind(booking_id)
        .fetch_one(&mut *tx)
        .await?;
        if non_reschedulable {
            return Err(AppError::Conflict(
                "One or more tickets use a non-reschedulable fare type".to_string(),
            ));
        }
    }

    let new_from_seq = req.new_from_stop_seq.unwrap_or(old.from_stop_seq);
    let new_to_seq = req.new_to_stop_seq.unwrap_or(old.to_stop_seq);
    if new_from_seq >= new_to_seq {
        return Err(AppError::Validation(
            "new_from_stop_seq must be less than new_to_stop_seq".to_string(),
        ));
    }

    #[derive(FromRow)]
    struct NewTripRow {
        layout_id: Uuid,
        departure_at: DateTime<Utc>,
        raw_base_fare_minor: i64,
        class_fare_mult: f64,
    }

    let new_trip: NewTripRow = sqlx::query_as(
        r#"
        SELECT
            b.layout_id,
            t.departure_at,
            GREATEST(rs_to.fare_from_start_minor - rs_from.fare_from_start_minor, 0) AS raw_base_fare_minor,
            COALESCE(rba.fare_multiplier_override, b.class_fare_multiplier)::float8 AS class_fare_mult
        FROM trips t
        JOIN buses b ON b.id = t.bus_id
        LEFT JOIN route_bus_assignments rba ON rba.route_id = t.route_id AND rba.bus_id = b.id
        JOIN route_stops rs_from ON rs_from.route_id = t.route_id AND rs_from.stop_sequence = $2
        JOIN route_stops rs_to ON rs_to.route_id = t.route_id AND rs_to.stop_sequence = $3
        WHERE t.id = $1
          AND t.status IN ('SCHEDULED', 'BOARDING')
          AND t.departure_at > NOW()
        "#,
    )
    .bind(req.new_trip_id)
    .bind(new_from_seq)
    .bind(new_to_seq)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| {
        AppError::NotFound("Target trip for rescheduling not found, departed, or inactive".to_string())
    })?;

    // Release old seat inventory
    let old_seat_ids: Vec<Uuid> = old_tickets.iter().map(|t| t.seat_id).collect();
    sqlx::query(
        r#"
        UPDATE seat_availability
        SET status = 'AVAILABLE', hold_id = NULL, expires_at = NULL
        WHERE trip_id = $1
          AND seat_id = ANY($2)
          AND segment_seq >= $3 AND segment_seq < $4
          AND status = 'BOOKED'
        "#,
    )
    .bind(old.trip_id)
    .bind(&old_seat_ids)
    .bind(old.from_stop_seq)
    .bind(old.to_stop_seq)
    .execute(&mut *tx)
    .await?;

    let expected_segments = (new_to_seq - new_from_seq) as usize;
    let now = Utc::now();

    let priv_key_bytes: Vec<u8> =
        sqlx::query_scalar("SELECT private_key_enc FROM tenants WHERE id = $1")
            .bind(tenant_id)
            .fetch_one(&mut *tx)
            .await?;
    let key_array: [u8; 32] = priv_key_bytes
        .try_into()
        .map_err(|_| AppError::Internal("Invalid tenant signing key length".to_string()))?;
    let qr_exp_unix = (new_trip.departure_at + Duration::hours(48)).timestamp();

    let mut new_subtotal_minor = 0i64;
    let mut updated_tickets = Vec::with_capacity(old_tickets.len());

    for (idx, old_tk) in old_tickets.iter().enumerate() {
        let new_seat_id = req.seat_ids[idx];

        let locked_rows: Vec<(i64, String, Option<DateTime<Utc>>)> = sqlx::query_as(
            r#"
            SELECT id, status, expires_at
            FROM seat_availability
            WHERE trip_id = $1
              AND seat_id = $2
              AND segment_seq >= $3 AND segment_seq < $4
            ORDER BY segment_seq ASC
            FOR UPDATE
            "#,
        )
        .bind(req.new_trip_id)
        .bind(new_seat_id)
        .bind(new_from_seq)
        .bind(new_to_seq)
        .fetch_all(&mut *tx)
        .await?;

        if locked_rows.len() != expected_segments {
            return Err(AppError::NotFound(
                "Seat inventory missing on target trip".to_string(),
            ));
        }

        let all_avail = locked_rows.iter().all(|(_, st, exp)| {
            st == "AVAILABLE" || (st == "LOCKED" && exp.is_some_and(|t| t <= now))
        });
        if !all_avail {
            return Err(AppError::Conflict(
                "One or more selected seats on the target trip are already booked or held"
                    .to_string(),
            ));
        }

        let (seat_number, seat_mult, is_bookable): (String, Decimal, bool) = sqlx::query_as(
            "SELECT seat_number, price_multiplier, is_bookable FROM seats WHERE id = $1 AND layout_id = $2",
        )
        .bind(new_seat_id)
        .bind(new_trip.layout_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("Selected seat does not belong to target bus".to_string()))?;

        if !is_bookable {
            return Err(AppError::Validation(format!(
                "Seat {seat_number} is not bookable"
            )));
        }

        sqlx::query(
            r#"
            UPDATE seat_availability
            SET status = 'BOOKED', hold_id = NULL, expires_at = NULL
            WHERE trip_id = $1 AND seat_id = $2 AND segment_seq >= $3 AND segment_seq < $4
            "#,
        )
        .bind(req.new_trip_id)
        .bind(new_seat_id)
        .bind(new_from_seq)
        .bind(new_to_seq)
        .execute(&mut *tx)
        .await?;

        let (type_mult, type_discount): (f64, i64) = if let Some(tt_id) = old_tk.ticket_type_id {
            sqlx::query_as(
                "SELECT fare_multiplier::float8, discount_minor FROM ticket_types WHERE id = $1",
            )
            .bind(tt_id)
            .fetch_optional(&mut *tx)
            .await?
            .unwrap_or((1.0, 0))
        } else {
            (1.0, 0)
        };

        let new_fare = compute_seat_fare_minor(
            new_trip.raw_base_fare_minor,
            new_trip.class_fare_mult,
            seat_mult.to_f64().unwrap_or(1.0),
            type_mult,
            type_discount,
        );
        new_subtotal_minor += new_fare;

        let payload = TicketQrPayload {
            ticket_id: old_tk.id,
            tenant_id,
            trip_id: req.new_trip_id,
            seat_number,
            from_stop_seq: new_from_seq,
            to_stop_seq: new_to_seq,
            exp_unix: qr_exp_unix,
        };
        let (encoded, sig) = sign_qr_payload(&payload, &key_array)?;

        sqlx::query(
            r#"
            UPDATE tickets
            SET seat_id = $2,
                fare_minor = $3,
                qr_payload = $4,
                qr_signature = $5,
                updated_at = NOW()
            WHERE id = $1
            "#,
        )
        .bind(old_tk.id)
        .bind(new_seat_id)
        .bind(new_fare)
        .bind(&encoded)
        .bind(&sig)
        .execute(&mut *tx)
        .await?;

        updated_tickets.push(IssuedTicketDto {
            ticket_id: old_tk.id,
            ticket_number: old_tk.ticket_number.clone(),
            seat_id: new_seat_id,
            passenger_name: old_tk.passenger_name.clone(),
            fare_minor: new_fare,
            qr_payload: encoded,
            qr_signature: sig,
            boarding_status: old_tk.boarding_status.clone(),
        });
    }

    let new_total_amount_minor =
        (new_subtotal_minor + old.luggage_fee_minor + old.flexi_fee_minor - old.discount_minor)
            .max(0);
    let fare_difference_minor = new_total_amount_minor - old.total_amount_minor;

    sqlx::query(
        r#"
        UPDATE bookings
        SET trip_id = $2,
            from_stop_seq = $3,
            to_stop_seq = $4,
            subtotal_minor = $5,
            total_amount_minor = $6,
            updated_at = NOW()
        WHERE id = $1
        "#,
    )
    .bind(booking_id)
    .bind(req.new_trip_id)
    .bind(new_from_seq)
    .bind(new_to_seq)
    .bind(new_subtotal_minor)
    .bind(new_total_amount_minor)
    .execute(&mut *tx)
    .await?;

    if fare_difference_minor > 0 {
        let pm = old
            .payment_method
            .as_deref()
            .filter(|m| matches!(*m, "CARD" | "MOBILE_MONEY" | "WALLET" | "CASH" | "FREE"))
            .unwrap_or("CARD");
        sqlx::query(
            r#"
            INSERT INTO payment_transactions (
                tenant_id, booking_id, passenger_user_id, payment_method, provider,
                external_ref, amount_minor, currency, status
            )
            VALUES ($1, $2, $3, $4, 'SANDBOX', $5, $6, $7, 'SUCCEEDED')
            "#,
        )
        .bind(tenant_id)
        .bind(booking_id)
        .bind(user_id)
        .bind(pm)
        .bind(format!("RESCH-{}", Uuid::new_v4().to_string()[..10].to_uppercase()))
        .bind(fare_difference_minor)
        .bind(&old.currency)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;

    Ok(RescheduleBookingResponse {
        booking_id,
        pnr: old.pnr,
        old_trip_id: old.trip_id,
        new_trip_id: req.new_trip_id,
        old_total_amount_minor: old.total_amount_minor,
        new_total_amount_minor,
        fare_difference_minor,
        currency: old.currency,
        tickets: updated_tickets,
    })
}

// ============================================================================
// Post-Trip Passenger Ratings & Reviews
// ============================================================================

#[derive(Debug, Deserialize, ToSchema)]
pub struct SubmitTripReviewRequest {
    pub overall_rating: i16,
    pub driver_rating: Option<i16>,
    pub bus_rating: Option<i16>,
    pub comment: Option<String>,
}

fn validate_rating(name: &str, value: i16) -> AppResult<()> {
    if !(1..=5).contains(&value) {
        return Err(AppError::Validation(format!(
            "{name} must be between 1 and 5"
        )));
    }
    Ok(())
}

/// Submits a post-trip passenger rating & review for a completed or boarded booking.
pub async fn submit_trip_review(
    pool: &PgPool,
    user_id: Uuid,
    booking_id: Uuid,
    req: SubmitTripReviewRequest,
) -> AppResult<TripReviewDto> {
    validate_rating("overall_rating", req.overall_rating)?;
    if let Some(dr) = req.driver_rating {
        validate_rating("driver_rating", dr)?;
    }
    if let Some(br) = req.bus_rating {
        validate_rating("bus_rating", br)?;
    }

    let tenant_id = resolve_passenger_booking_tenant(pool, booking_id, user_id).await?;
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    #[derive(FromRow)]
    struct ReviewBookingRow {
        passenger_user_id: Option<Uuid>,
        trip_id: Uuid,
        status: String,
        trip_status: String,
        any_boarded: bool,
    }

    let row: ReviewBookingRow = sqlx::query_as(
        r#"
        SELECT
            b.passenger_user_id,
            b.trip_id,
            b.status,
            t.status AS trip_status,
            EXISTS(
                SELECT 1 FROM tickets tk
                WHERE tk.booking_id = b.id AND tk.boarding_status IN ('BOARDED', 'ALIGHTED')
            ) AS any_boarded
        FROM bookings b
        JOIN trips t ON t.id = b.trip_id
        WHERE b.id = $1
        "#,
    )
    .bind(booking_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Booking not found".to_string()))?;

    if row.passenger_user_id != Some(user_id) {
        return Err(AppError::Forbidden(
            "You do not own this booking".to_string(),
        ));
    }
    if row.status != "CONFIRMED" {
        return Err(AppError::Conflict(
            "Only confirmed bookings can be reviewed".to_string(),
        ));
    }
    if row.trip_status != "COMPLETED" && !row.any_boarded {
        return Err(AppError::Conflict(
            "You can submit a review once you have boarded or the trip is completed".to_string(),
        ));
    }

    let clean_comment = req
        .comment
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let dto: TripReviewDto = sqlx::query_as(
        r#"
        INSERT INTO trip_reviews (
            tenant_id, booking_id, trip_id, passenger_user_id,
            overall_rating, driver_rating, bus_rating, comment
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        RETURNING id, tenant_id, booking_id, trip_id, passenger_user_id,
                  overall_rating, driver_rating, bus_rating, comment, created_at
        "#,
    )
    .bind(tenant_id)
    .bind(booking_id)
    .bind(row.trip_id)
    .bind(user_id)
    .bind(req.overall_rating)
    .bind(req.driver_rating)
    .bind(req.bus_rating)
    .bind(clean_comment)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(dto)
}

/// Lists all trip reviews submitted by the authenticated passenger across operators.
pub async fn list_passenger_reviews(pool: &PgPool, user_id: Uuid) -> AppResult<Vec<TripReviewDto>> {
    let mut user_tx = begin_user_tx(pool, user_id).await?;
    let tenant_ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT tenant_id FROM bookings WHERE passenger_user_id = $1",
    )
    .bind(user_id)
    .fetch_all(&mut *user_tx)
    .await?;
    user_tx.commit().await?;

    let mut reviews = Vec::new();
    for tid in tenant_ids {
        let mut tx = begin_tenant_tx(pool, tid).await?;
        let mut rows: Vec<TripReviewDto> = sqlx::query_as(
            r#"
            SELECT id, tenant_id, booking_id, trip_id, passenger_user_id,
                   overall_rating, driver_rating, bus_rating, comment, created_at
            FROM trip_reviews
            WHERE passenger_user_id = $1
            ORDER BY created_at DESC
            "#,
        )
        .bind(user_id)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        reviews.append(&mut rows);
    }

    reviews.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(reviews)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addon_and_seat_fare_calculations_are_consistent() {
        let cfg = parse_pricing_addons(&serde_json::json!({
            "extra_luggage_fee_minor": 1500,
            "flexi_fee_percent": 15
        }));
        let seat_fare = compute_seat_fare_minor(10000, 1.3, 1.1, 0.8, 500);
        // 10000 * 1.3 * 1.1 * 0.8 = 11440 - 500 = 10940
        assert_eq!(seat_fare, 10940);

        let (bags, lug_fee, flexi, flexi_fee) =
            compute_addon_fees(20000, Some(2), Some(true), &cfg).unwrap();
        assert_eq!(bags, 2);
        assert_eq!(lug_fee, 3000);
        assert!(flexi);
        assert_eq!(flexi_fee, 3000);
    }

    #[test]
    fn refund_policy_tiers_and_flexi_override_work() {
        let default_policy = serde_json::json!([]);
        assert_eq!(evaluate_refund_percent(&default_policy, 30.0, false), 100);
        assert_eq!(evaluate_refund_percent(&default_policy, 12.0, false), 50);
        assert_eq!(evaluate_refund_percent(&default_policy, 2.0, false), 0);
        assert_eq!(evaluate_refund_percent(&default_policy, 2.0, true), 100);
        assert_eq!(evaluate_refund_percent(&default_policy, -1.0, true), 0);

        let custom_policy = serde_json::json!([
            { "min_hours_before_departure": 48, "refund_percent": 90 },
            { "min_hours_before_departure": 12, "refund_percent": 40 }
        ]);
        assert_eq!(evaluate_refund_percent(&custom_policy, 50.0, false), 90);
        assert_eq!(evaluate_refund_percent(&custom_policy, 24.0, false), 40);
        assert_eq!(evaluate_refund_percent(&custom_policy, 4.0, false), 0);
        assert_eq!(evaluate_refund_percent(&custom_policy, 4.0, true), 100);
    }

    #[test]
    fn share_token_is_url_safe_and_fits_column() {
        let tok = generate_share_token();
        assert!(tok.starts_with("jt_"));
        assert!(tok.len() <= 64);
        assert!(tok.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
    }
}
