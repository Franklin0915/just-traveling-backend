use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Duration, Utc};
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

#[derive(Debug, Deserialize, ToSchema)]
pub struct SeatDefinitionInput {
    pub seat_number: String,
    pub deck: Option<i16>,
    pub row_idx: i16,
    pub col_idx: i16,
    pub seat_position: String, // WINDOW, AISLE, MIDDLE, SINGLE
    pub seat_tier: Option<String>,
    pub price_multiplier: Option<f64>,
    pub is_bookable: Option<bool>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateSeatLayoutRequest {
    pub name: String,
    pub rows_count: i32,
    pub cols_count: i32,
    pub decks_count: Option<i32>,
    pub layout_meta: Option<serde_json::Value>,
    pub seats: Vec<SeatDefinitionInput>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SeatLayoutCreated {
    pub layout_id: Uuid,
    pub seats_created: usize,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SeatLayoutSummaryDto {
    pub id: Uuid,
    pub name: String,
    pub rows_count: i32,
    pub cols_count: i32,
    pub decks_count: i32,
    pub layout_meta: serde_json::Value,
    pub seats_count: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateBusRequest {
    pub layout_id: Uuid,
    pub plate_number: String,
    pub fleet_code: Option<String>,
    pub model: Option<String>,
    pub amenities: Vec<String>,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct BusDto {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub layout_id: Uuid,
    pub plate_number: String,
    pub fleet_code: Option<String>,
    pub model: Option<String>,
    pub amenities: Vec<String>,
    pub status: String,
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
    pub driver_id: Option<Uuid>,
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

    tx.commit().await?;

    Ok(OnboardTenantResponse {
        tenant_id,
        owner_user_id,
        slug: req.slug.trim().to_lowercase(),
        public_key_ed25519_hex: pub_key.iter().map(|b| format!("{b:02x}")).collect(),
    })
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

pub async fn create_seat_layout(
    pool: &PgPool,
    tenant_id: Uuid,
    req: CreateSeatLayoutRequest,
) -> AppResult<SeatLayoutCreated> {
    if req.seats.is_empty() {
        return Err(AppError::Validation("Seat layout must contain at least one seat".to_string()));
    }

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    let layout_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO seat_layouts (tenant_id, name, rows_count, cols_count, decks_count, layout_meta)
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING id
        "#,
    )
    .bind(tenant_id)
    .bind(&req.name)
    .bind(req.rows_count)
    .bind(req.cols_count)
    .bind(req.decks_count.unwrap_or(1))
    .bind(req.layout_meta.unwrap_or_else(|| serde_json::json!({})))
    .fetch_one(&mut *tx)
    .await?;

    for seat in &req.seats {
        let mult = Decimal::try_from(seat.price_multiplier.unwrap_or(1.0))
            .map_err(|_| AppError::Validation("Invalid price_multiplier".to_string()))?;

        sqlx::query(
            r#"
            INSERT INTO seats (
                tenant_id, layout_id, seat_number, deck, row_idx, col_idx,
                seat_position, seat_tier, price_multiplier, is_bookable
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
            "#,
        )
        .bind(tenant_id)
        .bind(layout_id)
        .bind(&seat.seat_number)
        .bind(seat.deck.unwrap_or(1))
        .bind(seat.row_idx)
        .bind(seat.col_idx)
        .bind(seat.seat_position.to_uppercase())
        .bind(seat.seat_tier.as_deref().unwrap_or("STANDARD").to_uppercase())
        .bind(mult)
        .bind(seat.is_bookable.unwrap_or(true))
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    Ok(SeatLayoutCreated {
        layout_id,
        seats_created: req.seats.len(),
    })
}

pub async fn list_seat_layouts(
    pool: &PgPool,
    tenant_id: Uuid,
) -> AppResult<Vec<SeatLayoutSummaryDto>> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let layouts: Vec<SeatLayoutSummaryDto> = sqlx::query_as(
        r#"
        SELECT sl.id, sl.name, sl.rows_count, sl.cols_count, sl.decks_count, sl.layout_meta,
               COUNT(s.id) AS seats_count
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

pub async fn create_bus(
    pool: &PgPool,
    tenant_id: Uuid,
    req: CreateBusRequest,
) -> AppResult<BusDto> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    // Explicit tenant-scoped check because PostgreSQL FK triggers bypass RLS.
    let layout_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM seat_layouts WHERE id = $1)")
            .bind(req.layout_id)
            .fetch_one(&mut *tx)
            .await?;
    if !layout_exists {
        return Err(AppError::NotFound(
            "Seat layout not found for this tenant".to_string(),
        ));
    }

    let bus: BusDto = sqlx::query_as(
        r#"
        INSERT INTO buses (tenant_id, layout_id, plate_number, fleet_code, model, amenities)
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING id, tenant_id, layout_id, plate_number, fleet_code, model, amenities, status
        "#,
    )
    .bind(tenant_id)
    .bind(req.layout_id)
    .bind(&req.plate_number)
    .bind(&req.fleet_code)
    .bind(&req.model)
    .bind(&req.amenities)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(bus)
}

pub async fn list_buses(pool: &PgPool, tenant_id: Uuid) -> AppResult<Vec<BusDto>> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let buses: Vec<BusDto> = sqlx::query_as(
        r#"
        SELECT id, tenant_id, layout_id, plate_number, fleet_code, model, amenities, status
        FROM buses
        ORDER BY created_at DESC
        "#,
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(buses)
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

/// Creates a concrete trip, materializes planned `trip_stops`, and populates the
/// multi-segment `seat_availability` matrix for every bookable seat on the bus.
pub async fn create_trip(
    pool: &PgPool,
    tenant_id: Uuid,
    req: CreateTripRequest,
) -> AppResult<TripCreated> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    // Explicit tenant-scoped checks because PostgreSQL FK triggers bypass RLS.
    let route_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM routes WHERE id = $1)")
            .bind(req.route_id)
            .fetch_one(&mut *tx)
            .await?;
    if !route_exists {
        return Err(AppError::NotFound(
            "Route not found for this tenant".to_string(),
        ));
    }

    let bus_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM buses WHERE id = $1)")
            .bind(req.bus_id)
            .fetch_one(&mut *tx)
            .await?;
    if !bus_exists {
        return Err(AppError::NotFound(
            "Bus not found for this tenant".to_string(),
        ));
    }

    for (label, user_opt) in [("driver_id", req.driver_id), ("conductor_id", req.conductor_id)] {
        if let Some(uid) = user_opt {
            let member_exists: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM tenant_memberships WHERE user_id = $1 AND is_active = TRUE)",
            )
            .bind(uid)
            .fetch_one(&mut *tx)
            .await?;
            if !member_exists {
                return Err(AppError::NotFound(format!(
                    "{label} is not an active member of this tenant"
                )));
            }
        }
    }

    let trip_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO trips (tenant_id, route_id, bus_id, driver_id, conductor_id, departure_at)
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING id
        "#,
    )
    .bind(tenant_id)
    .bind(req.route_id)
    .bind(req.bus_id)
    .bind(req.driver_id)
    .bind(req.conductor_id)
    .bind(req.departure_at)
    .fetch_one(&mut *tx)
    .await?;

    let route_stops: Vec<(Uuid, i32, i32, i32)> = sqlx::query_as(
        r#"
        SELECT stop_id, stop_sequence, offset_minutes, dwell_minutes
        FROM route_stops
        WHERE route_id = $1
        ORDER BY stop_sequence ASC
        "#,
    )
    .bind(req.route_id)
    .fetch_all(&mut *tx)
    .await?;

    if route_stops.len() < 2 {
        return Err(AppError::Validation("Route must have at least 2 stops".to_string()));
    }

    for (stop_id, seq, offset_mins, dwell_mins) in &route_stops {
        let planned_arr = req.departure_at + Duration::minutes(i64::from(*offset_mins));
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
        .execute(&mut *tx)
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
    .bind(req.bus_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(TripCreated {
        trip_id,
        segments_count,
        inventory_rows_created: inserted.rows_affected() as usize,
    })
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
               t.bus_id, b.plate_number AS bus_plate, t.driver_id, t.conductor_id,
               t.departure_at, t.status
        FROM trips t
        JOIN routes r ON r.id = t.route_id
        JOIN buses b ON b.id = t.bus_id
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

    let trip: TripDto = sqlx::query_as(
        r#"
        SELECT t.id, t.tenant_id, t.route_id, r.code AS route_code, r.name AS route_name,
               t.bus_id, b.plate_number AS bus_plate, t.driver_id, t.conductor_id,
               t.departure_at, t.status
        FROM trips t
        JOIN routes r ON r.id = t.route_id
        JOIN buses b ON b.id = t.bus_id
        WHERE t.id = $1
        "#,
    )
    .bind(trip_id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(trip)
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
}
