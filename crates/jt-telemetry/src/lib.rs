use chrono::{DateTime, Duration, Utc};
use jt_core::{AppError, AppResult};
use jt_db::begin_tenant_tx;
use redis::aio::ConnectionManager;
use redis::AsyncCommands;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};
use tokio::sync::broadcast;
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct TelemetryPingRequest {
    pub bus_id: Uuid,
    pub lat: f64,
    pub lon: f64,
    pub speed_kmh: f32,
    pub heading_deg: Option<f32>,
    pub accuracy_m: Option<f32>,
    pub recorded_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TelemetryBatchResponse {
    pub trip_id: Uuid,
    pub accepted_count: usize,
    pub discarded_count: usize,
    pub latest_snapshot: Option<LiveTripSnapshot>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct StopEtaDto {
    pub stop_sequence: i32,
    pub stop_name: String,
    pub estimated_arrival: DateTime<Utc>,
    pub delay_minutes: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct LiveTripSnapshot {
    pub trip_id: Uuid,
    pub tenant_id: Uuid,
    pub bus_id: Uuid,
    pub lat: f64,
    pub lon: f64,
    pub raw_speed_kmh: f32,
    pub smoothed_speed_kmh: f32,
    pub heading_deg: Option<f32>,
    pub traffic_source: String, // "HYBRID_GOOGLE_ROUTES" or "GPS_EMA_FALLBACK"
    pub speeding_alert: bool,
    #[serde(default)]
    pub off_route_alert: bool,
    #[serde(default)]
    pub nearby_stop_sequence: Option<i32>,
    pub updated_at: DateTime<Utc>,
    pub next_stops_eta: Vec<StopEtaDto>,
}

/// Exponential Moving Average speed smoother to eliminate GPS speed spikes.
pub fn smooth_speed_ema(prev_speed_kmh: Option<f32>, current_speed_kmh: f32) -> f32 {
    let clamped = current_speed_kmh.clamp(0.0, 160.0);
    match prev_speed_kmh {
        Some(prev) => 0.3 * clamped + 0.7 * prev,
        None => clamped,
    }
}

/// Great-circle Haversine distance in kilometers (used as fallback when PostGIS line progress is unavailable).
pub fn haversine_km(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    const EARTH_RADIUS_KM: f64 = 6371.0;
    let d_lat = (lat2 - lat1).to_radians();
    let d_lon = (lon2 - lon1).to_radians();
    let a = (d_lat / 2.0).sin().powi(2)
        + lat1.to_radians().cos() * lat2.to_radians().cos() * (d_lon / 2.0).sin().powi(2);
    let c = 2.0 * a.sqrt().atan2((1.0 - a).sqrt());
    EARTH_RADIUS_KM * c
}

/// Queries Google Maps Routes API (`TRAFFIC_AWARE_OPTIMAL`) for real-time road duration in seconds.
pub async fn fetch_google_routes_duration_secs(
    http: &reqwest::Client,
    api_key: &str,
    origin_lat: f64,
    origin_lon: f64,
    dest_lat: f64,
    dest_lon: f64,
) -> Option<i64> {
    if api_key.trim().is_empty() {
        return None;
    }

    let body = serde_json::json!({
        "origin": { "location": { "latLng": { "latitude": origin_lat, "longitude": origin_lon } } },
        "destination": { "location": { "latLng": { "latitude": dest_lat, "longitude": dest_lon } } },
        "travelMode": "DRIVE",
        "routingPreference": "TRAFFIC_AWARE_OPTIMAL"
    });

    let resp = http
        .post("https://routes.googleapis.com/directions/v2:computeRoutes")
        .header("X-Goog-Api-Key", api_key)
        .header("X-Goog-FieldMask", "routes.duration,routes.distanceMeters")
        .json(&body)
        .send()
        .await
        .ok()?;

    if !resp.status().is_success() {
        return None;
    }

    let json: serde_json::Value = resp.json().await.ok()?;
    let dur_str = json["routes"][0]["duration"].as_str()?;
    // Google Routes API returns duration as e.g. "1234s"
    dur_str.trim_end_matches('s').parse::<i64>().ok()
}

pub struct TelemetryDeps<'a> {
    pub pool: &'a PgPool,
    pub redis: &'a mut ConnectionManager,
    pub http: &'a reqwest::Client,
    pub google_routes_api_key: &'a str,
    pub live_tx: &'a broadcast::Sender<LiveTripSnapshot>,
}

pub async fn ingest_telemetry_ping(
    deps: TelemetryDeps<'_>,
    tenant_id: Uuid,
    trip_id: Uuid,
    ping: TelemetryPingRequest,
) -> AppResult<LiveTripSnapshot> {
    let TelemetryDeps {
        pool,
        redis,
        http,
        google_routes_api_key,
        live_tx,
    } = deps;
    if !ping.lat.is_finite()
        || !ping.lon.is_finite()
        || !(-90.0..=90.0).contains(&ping.lat)
        || !(-180.0..=180.0).contains(&ping.lon)
    {
        return Err(AppError::Validation("Invalid GPS coordinates".to_string()));
    }
    if ping.accuracy_m.is_some_and(|acc| acc > 100.0) {
        return Err(AppError::Validation(
            "GPS accuracy too low (>100m); ping discarded".to_string(),
        ));
    }

    let recorded_at = ping.recorded_at.unwrap_or_else(Utc::now);
    let redis_key = format!("trip:{trip_id}:live");

    // Read previous smoothed speed from Redis if available
    let prev_json: Option<String> = redis.get(&redis_key).await.ok().flatten();
    let prev_speed = prev_json
        .and_then(|s| serde_json::from_str::<LiveTripSnapshot>(&s).ok())
        .map(|snap| snap.smoothed_speed_kmh);
    let smoothed_speed = smooth_speed_ema(prev_speed, ping.speed_kmh);

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    let max_speed_kmh: i32 = sqlx::query_scalar(
        "SELECT max_speed_kmh FROM tenant_configs WHERE tenant_id = $1",
    )
    .bind(tenant_id)
    .fetch_one(&mut *tx)
    .await?;

    let speeding_alert = ping.speed_kmh > max_speed_kmh as f32;

    let off_route_alert: bool = sqlx::query_scalar(
        r#"
        SELECT COALESCE(
            (
                SELECT ST_Distance(
                    r.route_geometry,
                    ST_SetSRID(ST_MakePoint($2, $3), 4326)::geography
                ) > 500.0
                FROM trips t
                JOIN routes r ON r.id = t.route_id
                WHERE t.id = $1 AND r.route_geometry IS NOT NULL
            ),
            FALSE
        )
        "#,
    )
    .bind(trip_id)
    .bind(ping.lon)
    .bind(ping.lat)
    .fetch_one(&mut *tx)
    .await?;

    let nearby_stop_sequence: Option<i32> = sqlx::query_scalar(
        r#"
        SELECT ts.stop_sequence
        FROM trip_stops ts
        JOIN stops s ON s.id = ts.stop_id
        WHERE ts.trip_id = $1
          AND ts.actual_arrival IS NULL
          AND ST_DWithin(
              s.location,
              ST_SetSRID(ST_MakePoint($2, $3), 4326)::geography,
              s.geofence_radius_m
          )
        ORDER BY ts.stop_sequence ASC
        LIMIT 1
        "#,
    )
    .bind(trip_id)
    .bind(ping.lon)
    .bind(ping.lat)
    .fetch_optional(&mut *tx)
    .await?;

    // Persist GPS telemetry row
    sqlx::query(
        r#"
        INSERT INTO telemetry_logs (
            tenant_id, trip_id, bus_id, location, speed_kmh, heading_deg, accuracy_m, recorded_at
        )
        VALUES (
            $1, $2, $3, ST_SetSRID(ST_MakePoint($4, $5), 4326)::geography, $6, $7, $8, $9
        )
        "#,
    )
    .bind(tenant_id)
    .bind(trip_id)
    .bind(ping.bus_id)
    .bind(ping.lon)
    .bind(ping.lat)
    .bind(ping.speed_kmh)
    .bind(ping.heading_deg)
    .bind(ping.accuracy_m)
    .bind(recorded_at)
    .execute(&mut *tx)
    .await?;

    // Fetch remaining uncompleted stops for this trip
    #[derive(FromRow)]
    struct UpcomingStopRow {
        stop_sequence: i32,
        stop_name: String,
        stop_lat: f64,
        stop_lon: f64,
        planned_arrival: DateTime<Utc>,
        dwell_minutes: i32,
    }

    let upcoming_stops: Vec<UpcomingStopRow> = sqlx::query_as(
        r#"
        SELECT
            ts.stop_sequence,
            s.name AS stop_name,
            ST_Y(s.location::geometry) AS stop_lat,
            ST_X(s.location::geometry) AS stop_lon,
            ts.planned_arrival,
            COALESCE(rs.dwell_minutes, 5) AS dwell_minutes
        FROM trip_stops ts
        JOIN stops s ON s.id = ts.stop_id
        JOIN trips t ON t.id = ts.trip_id
        LEFT JOIN route_stops rs ON rs.route_id = t.route_id AND rs.stop_sequence = ts.stop_sequence
        WHERE ts.trip_id = $1
          AND ts.actual_arrival IS NULL
        ORDER BY ts.stop_sequence ASC
        "#,
    )
    .bind(trip_id)
    .fetch_all(&mut *tx)
    .await?;

    let mut traffic_source = "GPS_EMA_FALLBACK".to_string();
    let mut google_next_leg_secs: Option<i64> = None;

    // Query Google Maps Routes API for the immediate next unvisited stop (cached 90s in Redis)
    if let Some(next_stop) = upcoming_stops.first() {
        let traffic_cache_key = format!("trip:{trip_id}:google_eta_stop:{}", next_stop.stop_sequence);
        let cached_secs: Option<i64> = redis.get(&traffic_cache_key).await.ok().flatten();

        if let Some(secs) = cached_secs {
            google_next_leg_secs = Some(secs);
            traffic_source = "HYBRID_GOOGLE_ROUTES_CACHED".to_string();
        } else if let Some(secs) = fetch_google_routes_duration_secs(
            http,
            google_routes_api_key,
            ping.lat,
            ping.lon,
            next_stop.stop_lat,
            next_stop.stop_lon,
        )
        .await
        {
            let _: Result<(), _> = redis.set_ex(&traffic_cache_key, secs, 90).await;
            google_next_leg_secs = Some(secs);
            traffic_source = "HYBRID_GOOGLE_ROUTES".to_string();
        }
    }

    // Effective cruise speed (avoid divide-by-zero when bus is idling at a red light)
    let effective_speed_kmh = f64::from(smoothed_speed.max(35.0));
    let mut cumulative_eta = recorded_at;
    let mut prev_lat = ping.lat;
    let mut prev_lon = ping.lon;
    let mut next_stops_eta = Vec::with_capacity(upcoming_stops.len());

    for (idx, stop) in upcoming_stops.iter().enumerate() {
        let leg_secs = if idx == 0 {
            if let Some(google_secs) = google_next_leg_secs {
                // Blend 70% Google live traffic + 30% GPS distance/EMA pace
                let dist_km = haversine_km(prev_lat, prev_lon, stop.stop_lat, stop.stop_lon) * 1.18;
                let gps_secs = ((dist_km / effective_speed_kmh) * 3600.0).round() as i64;
                ((google_secs as f64 * 0.7) + (gps_secs as f64 * 0.3)).round() as i64
            } else {
                let dist_km = haversine_km(prev_lat, prev_lon, stop.stop_lat, stop.stop_lon) * 1.18;
                ((dist_km / effective_speed_kmh) * 3600.0).round() as i64
            }
        } else {
            let dist_km = haversine_km(prev_lat, prev_lon, stop.stop_lat, stop.stop_lon) * 1.18;
            ((dist_km / effective_speed_kmh) * 3600.0).round() as i64
        };

        cumulative_eta += Duration::seconds(leg_secs);
        let delay_minutes = (cumulative_eta - stop.planned_arrival).num_minutes();

        sqlx::query(
            r#"
            UPDATE trip_stops
            SET estimated_arrival = $3
            WHERE trip_id = $1 AND stop_sequence = $2
            "#,
        )
        .bind(trip_id)
        .bind(stop.stop_sequence)
        .bind(cumulative_eta)
        .execute(&mut *tx)
        .await?;

        next_stops_eta.push(StopEtaDto {
            stop_sequence: stop.stop_sequence,
            stop_name: stop.stop_name.clone(),
            estimated_arrival: cumulative_eta,
            delay_minutes,
        });

        // Add planned dwell time before continuing to next stop
        cumulative_eta += Duration::minutes(i64::from(stop.dwell_minutes));
        prev_lat = stop.stop_lat;
        prev_lon = stop.stop_lon;
    }

    tx.commit().await?;

    let snapshot = LiveTripSnapshot {
        trip_id,
        tenant_id,
        bus_id: ping.bus_id,
        lat: ping.lat,
        lon: ping.lon,
        raw_speed_kmh: ping.speed_kmh,
        smoothed_speed_kmh: smoothed_speed,
        heading_deg: ping.heading_deg,
        traffic_source,
        speeding_alert,
        off_route_alert,
        nearby_stop_sequence,
        updated_at: recorded_at,
        next_stops_eta,
    };

    if let Ok(serialized) = serde_json::to_string(&snapshot) {
        let _: Result<(), _> = redis.set_ex(&redis_key, &serialized, 300).await;
        let _: Result<(), _> = redis.publish(format!("trip:{trip_id}:updates"), &serialized).await;
    }

    let _ = live_tx.send(snapshot.clone());

    Ok(snapshot)
}

/// Ingests a buffered batch of offline GPS breadcrumbs (chronologically sorted) so dead-zone
/// gaps are preserved in `telemetry_logs` while live ETA/Redis state updates from the newest ping.
pub async fn ingest_telemetry_batch(
    deps: TelemetryDeps<'_>,
    tenant_id: Uuid,
    trip_id: Uuid,
    mut pings: Vec<TelemetryPingRequest>,
) -> AppResult<TelemetryBatchResponse> {
    if pings.is_empty() {
        return Ok(TelemetryBatchResponse {
            trip_id,
            accepted_count: 0,
            discarded_count: 0,
            latest_snapshot: None,
        });
    }

    pings.sort_by_key(|p| p.recorded_at.unwrap_or_else(Utc::now));

    let mut valid_pings = Vec::with_capacity(pings.len());
    let mut discarded_count = 0usize;
    for p in pings {
        let valid_coords = p.lat.is_finite()
            && p.lon.is_finite()
            && (-90.0..=90.0).contains(&p.lat)
            && (-180.0..=180.0).contains(&p.lon);
        let valid_acc = !p.accuracy_m.is_some_and(|acc| acc > 100.0);
        if valid_coords && valid_acc {
            valid_pings.push(p);
        } else {
            discarded_count += 1;
        }
    }

    if valid_pings.is_empty() {
        return Ok(TelemetryBatchResponse {
            trip_id,
            accepted_count: 0,
            discarded_count,
            latest_snapshot: None,
        });
    }

    let latest = valid_pings.pop().expect("non-empty checked above");
    let accepted_historical = valid_pings.len();

    if !valid_pings.is_empty() {
        let mut tx = begin_tenant_tx(deps.pool, tenant_id).await?;
        for ping in valid_pings {
            let recorded_at = ping.recorded_at.unwrap_or_else(Utc::now);
            sqlx::query(
                r#"
                INSERT INTO telemetry_logs (
                    tenant_id, trip_id, bus_id, location, speed_kmh, heading_deg, accuracy_m, recorded_at
                )
                VALUES (
                    $1, $2, $3, ST_SetSRID(ST_MakePoint($4, $5), 4326)::geography, $6, $7, $8, $9
                )
                "#,
            )
            .bind(tenant_id)
            .bind(trip_id)
            .bind(ping.bus_id)
            .bind(ping.lon)
            .bind(ping.lat)
            .bind(ping.speed_kmh)
            .bind(ping.heading_deg)
            .bind(ping.accuracy_m)
            .bind(recorded_at)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
    }

    let latest_snapshot = ingest_telemetry_ping(deps, tenant_id, trip_id, latest).await?;

    Ok(TelemetryBatchResponse {
        trip_id,
        accepted_count: accepted_historical + 1,
        discarded_count,
        latest_snapshot: Some(latest_snapshot),
    })
}

pub async fn get_live_trip_snapshot(
    redis: &mut ConnectionManager,
    trip_id: Uuid,
) -> AppResult<Option<LiveTripSnapshot>> {
    let redis_key = format!("trip:{trip_id}:live");
    let raw: Option<String> = redis
        .get(&redis_key)
        .await
        .map_err(|e| AppError::Internal(format!("Redis read failed: {e}")))?;
    match raw {
        Some(json) => {
            let snap: LiveTripSnapshot = serde_json::from_str(&json)
                .map_err(|e| AppError::Internal(format!("Malformed snapshot JSON: {e}")))?;
            Ok(Some(snap))
        }
        None => Ok(None),
    }
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct FleetBusLiveItem {
    pub trip_id: Uuid,
    pub route_code: String,
    pub route_name: String,
    pub bus_id: Uuid,
    pub bus_plate: String,
    pub departure_at: DateTime<Utc>,
    pub status: String,
    pub live_snapshot: Option<LiveTripSnapshot>,
}

/// Returns active/upcoming trips for the tenant paired with their latest Redis live telemetry snapshot.
pub async fn get_fleet_live_snapshot(
    pool: &PgPool,
    redis: &mut ConnectionManager,
    tenant_id: Uuid,
) -> AppResult<Vec<FleetBusLiveItem>> {
    #[derive(FromRow)]
    struct ActiveTripRow {
        trip_id: Uuid,
        route_code: String,
        route_name: String,
        bus_id: Uuid,
        bus_plate: String,
        departure_at: DateTime<Utc>,
        status: String,
    }

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let trips: Vec<ActiveTripRow> = sqlx::query_as(
        r#"
        SELECT t.id AS trip_id, r.code AS route_code, r.name AS route_name,
               t.bus_id, b.plate_number AS bus_plate, t.departure_at, t.status
        FROM trips t
        JOIN routes r ON r.id = t.route_id
        JOIN buses b ON b.id = t.bus_id
        WHERE t.status IN ('SCHEDULED', 'BOARDING', 'IN_TRANSIT')
        ORDER BY t.departure_at ASC
        "#,
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    let mut items = Vec::with_capacity(trips.len());
    for trip in trips {
        let live_snapshot = get_live_trip_snapshot(redis, trip.trip_id).await?;
        items.push(FleetBusLiveItem {
            trip_id: trip.trip_id,
            route_code: trip.route_code,
            route_name: trip.route_name,
            bus_id: trip.bus_id,
            bus_plate: trip.bus_plate,
            departure_at: trip.departure_at,
            status: trip.status,
            live_snapshot,
        });
    }

    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ema_smooths_sudden_speed_drops() {
        let s1 = smooth_speed_ema(Some(80.0), 20.0);
        // 0.3 * 20 + 0.7 * 80 = 6 + 56 = 62
        assert!((s1 - 62.0).abs() < 0.01);
    }

    #[test]
    fn haversine_reasonable_distance() {
        // Accra to Kumasi rough coordinates (~200 km straight line)
        let d = haversine_km(5.6037, -0.1870, 6.6885, -1.6244);
        assert!(d > 180.0 && d < 220.0);
    }
}
