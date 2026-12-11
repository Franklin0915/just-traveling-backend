use chrono::{DateTime, Duration, Utc};
use jt_core::{generate_tenant_keypair, hash_password, AppError, AppResult, Role};
use jt_db::begin_tenant_tx;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};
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

#[derive(Debug, Serialize, ToSchema)]
pub struct RouteCreated {
    pub route_id: Uuid,
    pub stops_count: usize,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateTripRequest {
    pub route_id: Uuid,
    pub bus_id: Uuid,
    pub driver_id: Option<Uuid>,
    pub conductor_id: Option<Uuid>,
    pub departure_at: DateTime<Utc>,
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

pub async fn create_bus(
    pool: &PgPool,
    tenant_id: Uuid,
    req: CreateBusRequest,
) -> AppResult<BusDto> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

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
    if !(-90.0..=90.0).contains(&req.lat) || !(-180.0..=180.0).contains(&req.lon) {
        return Err(AppError::Validation("Invalid GPS coordinates".to_string()));
    }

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
    .bind(&req.name)
    .bind(&req.city)
    .bind(&req.address)
    .bind(req.lon)
    .bind(req.lat)
    .bind(req.geofence_radius_m.unwrap_or(250))
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(stop)
}

pub async fn create_route(
    pool: &PgPool,
    tenant_id: Uuid,
    req: CreateRouteRequest,
) -> AppResult<RouteCreated> {
    if req.stops.len() < 2 {
        return Err(AppError::Validation("Route requires at least 2 stops".to_string()));
    }

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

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
    .bind(&req.code)
    .bind(&req.name)
    .bind(total_km)
    .bind(req.base_fare_minor)
    .fetch_one(&mut *tx)
    .await?;

    for stop in &req.stops {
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
        .execute(&mut *tx)
        .await?;
    }

    // Build route_geometry LineString directly from ordered stops in PostGIS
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
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(RouteCreated {
        route_id,
        stops_count: req.stops.len(),
    })
}

/// Creates a concrete trip, materializes planned `trip_stops`, and populates the
/// multi-segment `seat_availability` matrix for every bookable seat on the bus.
pub async fn create_trip(
    pool: &PgPool,
    tenant_id: Uuid,
    req: CreateTripRequest,
) -> AppResult<TripCreated> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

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
