use chrono::{DateTime, Duration, Utc};
use jt_core::{AppError, AppResult, Role};
use jt_db::begin_tenant_tx;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool, Postgres, Transaction};
use tokio::sync::broadcast;
use utoipa::ToSchema;
use uuid::Uuid;

// ============================================================================
// DTOs & Requests
// ============================================================================

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct AssignedCrewTripDto {
    pub trip_id: Uuid,
    pub route_id: Uuid,
    pub route_code: String,
    pub route_name: String,
    pub bus_id: Uuid,
    pub bus_plate: String,
    pub bus_class: String,
    pub layout_type: String,
    pub seat_capacity: i32,
    pub departure_at: DateTime<Utc>,
    pub status: String,
    pub my_role_on_trip: String,
    pub driver_id: Option<Uuid>,
    pub driver_name: Option<String>,
    pub co_driver_id: Option<Uuid>,
    pub co_driver_name: Option<String>,
    pub conductor_id: Option<Uuid>,
    pub conductor_name: Option<String>,
    pub booked_tickets_count: i64,
    pub boarded_tickets_count: i64,
    pub latest_inspection_status: Option<String>,
    pub latest_shift_action: Option<String>,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct CrewTripStopDto {
    pub stop_id: Uuid,
    pub stop_name: String,
    pub city: String,
    pub address: Option<String>,
    pub lat: f64,
    pub lon: f64,
    pub geofence_radius_m: i32,
    pub stop_sequence: i32,
    pub dwell_minutes: i32,
    pub planned_arrival: DateTime<Utc>,
    pub planned_departure: DateTime<Utc>,
    pub estimated_arrival: Option<DateTime<Utc>>,
    pub actual_arrival: Option<DateTime<Utc>>,
    pub actual_departure: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct StopHeadcountDto {
    pub stop_sequence: i32,
    pub stop_name: String,
    pub city: String,
    pub boarding_expected: i64,
    pub boarded_here: i64,
    pub no_show_here: i64,
    pub alighting_expected: i64,
    pub alighted_here: i64,
    pub expected_onboard_after_stop: i64,
    pub actual_onboard_now: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SubmitInspectionRequest {
    pub tires_ok: bool,
    pub brakes_ok: bool,
    pub lights_ok: bool,
    pub first_aid_kit_ok: bool,
    pub fire_extinguisher_ok: bool,
    pub mirrors_windshield_ok: bool,
    pub fuel_level_pct: i16,
    pub odometer_km: Option<i32>,
    pub overall_status: Option<String>, // PASSED, FAILED_MINOR, FAILED_CRITICAL
    pub checklist_extra: Option<serde_json::Value>,
    pub notes: Option<String>,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct CrewInspectionDto {
    pub id: Uuid,
    pub trip_id: Uuid,
    pub bus_id: Uuid,
    pub inspector_user_id: Uuid,
    pub inspector_name: String,
    pub tires_ok: bool,
    pub brakes_ok: bool,
    pub lights_ok: bool,
    pub first_aid_kit_ok: bool,
    pub fire_extinguisher_ok: bool,
    pub mirrors_windshield_ok: bool,
    pub fuel_level_pct: i16,
    pub odometer_km: Option<i32>,
    pub overall_status: String,
    pub checklist_extra: serde_json::Value,
    pub notes: Option<String>,
    pub inspected_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RecordShiftRequest {
    pub action: String, // START_SHIFT, HANDOVER, END_SHIFT
    pub handover_to_user_id: Option<Uuid>,
    pub odometer_km: Option<i32>,
    pub notes: Option<String>,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct CrewShiftLogDto {
    pub id: Uuid,
    pub trip_id: Uuid,
    pub crew_user_id: Uuid,
    pub crew_name: String,
    pub action: String,
    pub handover_to_user_id: Option<Uuid>,
    pub handover_to_name: Option<String>,
    pub odometer_km: Option<i32>,
    pub notes: Option<String>,
    pub recorded_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateCrewStopStatusRequest {
    pub action: String, // ARRIVED, DEPARTED
    pub recorded_at: Option<DateTime<Utc>>,
    pub auto_mark_alighted: Option<bool>,
    pub auto_mark_no_show: Option<bool>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CrewStopStatusResponse {
    pub trip_id: Uuid,
    pub trip_status: String,
    pub stop: CrewTripStopDto,
    pub alighted_count: u64,
    pub no_show_count: u64,
    pub headcount: StopHeadcountDto,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct CrewPassengerItemDto {
    pub ticket_id: Uuid,
    pub ticket_number: Option<String>,
    pub booking_id: Uuid,
    pub pnr: String,
    pub seat_number: String,
    pub passenger_name: String,
    pub passenger_phone: Option<String>,
    pub from_stop_seq: i32,
    pub to_stop_seq: i32,
    pub boarding_status: String,
    pub boarded_at: Option<DateTime<Utc>>,
    pub alighted_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdatePassengerBoardingRequest {
    pub action: String, // BOARD, ALIGHT, NO_SHOW
    pub current_stop_seq: Option<i32>,
    pub recorded_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct UpdatePassengerBoardingResponse {
    pub ticket_id: Uuid,
    pub seat_number: String,
    pub boarding_status: String,
    pub already_in_target_state: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ReportIncidentRequest {
    pub incident_type: String, // HEAVY_TRAFFIC, MECHANICAL_CHECK, POLICE_CHECKPOINT, WEATHER, ACCIDENT, BREAKDOWN, SOS, OTHER
    pub severity: Option<String>, // INFO, WARNING, CRITICAL, SOS
    pub estimated_delay_minutes: Option<i32>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateIncidentStatusRequest {
    pub status: String, // ACKNOWLEDGED, RESOLVED
    pub resolution_notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, FromRow, ToSchema)]
pub struct TripIncidentDto {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub trip_id: Uuid,
    pub bus_id: Uuid,
    pub bus_plate: String,
    pub route_name: String,
    pub reported_by: Uuid,
    pub reported_by_name: String,
    pub incident_type: String,
    pub severity: String,
    pub status: String,
    pub estimated_delay_minutes: Option<i32>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub description: Option<String>,
    pub resolved_by: Option<Uuid>,
    pub resolved_at: Option<DateTime<Utc>>,
    pub resolution_notes: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CrewTripDetailDto {
    pub trip: AssignedCrewTripDto,
    pub stops: Vec<CrewTripStopDto>,
    pub headcounts: Vec<StopHeadcountDto>,
    pub latest_inspection: Option<CrewInspectionDto>,
    pub recent_shifts: Vec<CrewShiftLogDto>,
    pub open_incidents_count: i64,
}

// ============================================================================
// Validation & Authorization Helpers
// ============================================================================

#[derive(Debug, FromRow)]
struct TripAccessRow {
    bus_id: Uuid,
    driver_id: Option<Uuid>,
    co_driver_id: Option<Uuid>,
    conductor_id: Option<Uuid>,
    status: String,
}

async fn ensure_crew_trip_access(
    tx: &mut Transaction<'_, Postgres>,
    trip_id: Uuid,
    user_id: Uuid,
    role: Role,
) -> AppResult<TripAccessRow> {
    let trip: TripAccessRow = sqlx::query_as(
        r#"
        SELECT bus_id, driver_id, co_driver_id, conductor_id, status
        FROM trips
        WHERE id = $1
        "#,
    )
    .bind(trip_id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Trip not found".to_string()))?;

    let is_assigned = trip.driver_id == Some(user_id)
        || trip.co_driver_id == Some(user_id)
        || trip.conductor_id == Some(user_id);

    if !is_assigned && !role.is_ops_staff() {
        return Err(AppError::Forbidden(
            "You are not assigned as crew on this trip".to_string(),
        ));
    }

    Ok(trip)
}

/// Public helper for sibling crates/handlers verifying a crew user is assigned to `trip_id`
/// (operations staff are always permitted).
pub async fn verify_crew_trip_access(
    pool: &PgPool,
    tenant_id: Uuid,
    trip_id: Uuid,
    user_id: Uuid,
    role: Role,
) -> AppResult<()> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    ensure_crew_trip_access(&mut tx, trip_id, user_id, role).await?;
    tx.commit().await?;
    Ok(())
}

fn normalize_inspection_status(
    requested: Option<&str>,
    all_checks_ok: bool,
) -> AppResult<String> {
    match requested.map(|s| s.trim().to_uppercase()) {
        Some(s) => {
            if !matches!(s.as_str(), "PASSED" | "FAILED_MINOR" | "FAILED_CRITICAL") {
                return Err(AppError::Validation(
                    "overall_status must be PASSED, FAILED_MINOR, or FAILED_CRITICAL".to_string(),
                ));
            }
            if s == "PASSED" && !all_checks_ok {
                return Err(AppError::Validation(
                    "overall_status cannot be PASSED when a safety checklist item failed"
                        .to_string(),
                ));
            }
            Ok(s)
        }
        None => Ok(if all_checks_ok {
            "PASSED".to_string()
        } else {
            "FAILED_MINOR".to_string()
        }),
    }
}

fn normalize_shift_action(action: &str) -> AppResult<String> {
    let normalized = action.trim().to_uppercase();
    if !matches!(
        normalized.as_str(),
        "START_SHIFT" | "HANDOVER" | "END_SHIFT"
    ) {
        return Err(AppError::Validation(
            "action must be START_SHIFT, HANDOVER, or END_SHIFT".to_string(),
        ));
    }
    Ok(normalized)
}

fn normalize_incident_type_and_severity(
    incident_type: &str,
    severity: Option<&str>,
) -> AppResult<(String, String)> {
    let norm_type = incident_type.trim().to_uppercase();
    if !matches!(
        norm_type.as_str(),
        "HEAVY_TRAFFIC"
            | "MECHANICAL_CHECK"
            | "POLICE_CHECKPOINT"
            | "WEATHER"
            | "ACCIDENT"
            | "BREAKDOWN"
            | "SOS"
            | "OTHER"
    ) {
        return Err(AppError::Validation(
            "incident_type must be one of HEAVY_TRAFFIC, MECHANICAL_CHECK, POLICE_CHECKPOINT, WEATHER, ACCIDENT, BREAKDOWN, SOS, OTHER"
                .to_string(),
        ));
    }

    let norm_severity = match severity.map(|s| s.trim().to_uppercase()) {
        Some(s) => {
            if !matches!(s.as_str(), "INFO" | "WARNING" | "CRITICAL" | "SOS") {
                return Err(AppError::Validation(
                    "severity must be INFO, WARNING, CRITICAL, or SOS".to_string(),
                ));
            }
            s
        }
        None => match norm_type.as_str() {
            "SOS" => "SOS".to_string(),
            "ACCIDENT" | "BREAKDOWN" => "CRITICAL".to_string(),
            _ => "WARNING".to_string(),
        },
    };

    Ok((norm_type, norm_severity))
}

#[derive(Debug, FromRow)]
struct HeadcountStopRow {
    stop_sequence: i32,
    stop_name: String,
    city: String,
}

#[derive(Debug, FromRow)]
struct HeadcountTicketRow {
    from_stop_seq: i32,
    to_stop_seq: i32,
    boarding_status: String,
}

fn compute_stop_headcounts(
    stops: &[HeadcountStopRow],
    tickets: &[HeadcountTicketRow],
) -> Vec<StopHeadcountDto> {
    stops
        .iter()
        .map(|s| {
            let seq = s.stop_sequence;
            let mut boarding_expected = 0i64;
            let mut boarded_here = 0i64;
            let mut no_show_here = 0i64;
            let mut alighting_expected = 0i64;
            let mut alighted_here = 0i64;
            let mut expected_onboard_after_stop = 0i64;
            let mut actual_onboard_now = 0i64;

            for tk in tickets {
                if tk.from_stop_seq == seq {
                    boarding_expected += 1;
                    match tk.boarding_status.as_str() {
                        "BOARDED" | "ALIGHTED" => boarded_here += 1,
                        "NO_SHOW" => no_show_here += 1,
                        _ => {}
                    }
                }
                if tk.to_stop_seq == seq {
                    if tk.boarding_status != "NO_SHOW" && tk.boarding_status != "CANCELLED" {
                        alighting_expected += 1;
                    }
                    if tk.boarding_status == "ALIGHTED" {
                        alighted_here += 1;
                    }
                }
                if tk.from_stop_seq <= seq && tk.to_stop_seq > seq {
                    if tk.boarding_status != "NO_SHOW" && tk.boarding_status != "CANCELLED" {
                        expected_onboard_after_stop += 1;
                    }
                    if tk.boarding_status == "BOARDED" {
                        actual_onboard_now += 1;
                    }
                }
            }

            StopHeadcountDto {
                stop_sequence: seq,
                stop_name: s.stop_name.clone(),
                city: s.city.clone(),
                boarding_expected,
                boarded_here,
                no_show_here,
                alighting_expected,
                alighted_here,
                expected_onboard_after_stop,
                actual_onboard_now,
            }
        })
        .collect()
}

// ============================================================================
// Assigned Trips & Trip Detail
// ============================================================================

pub async fn list_assigned_trips(
    pool: &PgPool,
    tenant_id: Uuid,
    user_id: Uuid,
    role: Role,
    status: Option<String>,
    include_all_for_ops: bool,
) -> AppResult<Vec<AssignedCrewTripDto>> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let status_filter = status
        .map(|s| s.trim().to_uppercase())
        .filter(|s| !s.is_empty());
    let show_all = include_all_for_ops && role.is_ops_staff();

    let trips: Vec<AssignedCrewTripDto> = sqlx::query_as(
        r#"
        SELECT
            t.id AS trip_id,
            t.route_id,
            r.code AS route_code,
            r.name AS route_name,
            t.bus_id,
            b.plate_number AS bus_plate,
            b.bus_class,
            sl.layout_type,
            b.seat_capacity,
            t.departure_at,
            t.status,
            CASE
                WHEN t.driver_id = $1 THEN 'DRIVER'
                WHEN t.co_driver_id = $1 THEN 'CO_DRIVER'
                WHEN t.conductor_id = $1 THEN 'CONDUCTOR'
                ELSE 'OPS_STAFF'
            END AS my_role_on_trip,
            t.driver_id,
            u_drv.full_name AS driver_name,
            t.co_driver_id,
            u_codrv.full_name AS co_driver_name,
            t.conductor_id,
            u_cond.full_name AS conductor_name,
            (
                SELECT COUNT(*)
                FROM tickets tk
                JOIN bookings bk ON bk.id = tk.booking_id
                WHERE bk.trip_id = t.id AND bk.status = 'CONFIRMED'
            ) AS booked_tickets_count,
            (
                SELECT COUNT(*)
                FROM tickets tk
                JOIN bookings bk ON bk.id = tk.booking_id
                WHERE bk.trip_id = t.id AND bk.status = 'CONFIRMED' AND tk.boarding_status = 'BOARDED'
            ) AS boarded_tickets_count,
            (
                SELECT ci.overall_status
                FROM crew_inspections ci
                WHERE ci.trip_id = t.id
                ORDER BY ci.inspected_at DESC
                LIMIT 1
            ) AS latest_inspection_status,
            (
                SELECT csl.action
                FROM crew_shift_logs csl
                WHERE csl.trip_id = t.id
                ORDER BY csl.recorded_at DESC
                LIMIT 1
            ) AS latest_shift_action
        FROM trips t
        JOIN routes r ON r.id = t.route_id
        JOIN buses b ON b.id = t.bus_id
        JOIN seat_layouts sl ON sl.id = b.layout_id
        LEFT JOIN users u_drv ON u_drv.id = t.driver_id
        LEFT JOIN users u_codrv ON u_codrv.id = t.co_driver_id
        LEFT JOIN users u_cond ON u_cond.id = t.conductor_id
        WHERE ($2 OR t.driver_id = $1 OR t.co_driver_id = $1 OR t.conductor_id = $1)
          AND ($3::text IS NULL OR t.status = $3)
        ORDER BY t.departure_at ASC
        "#,
    )
    .bind(user_id)
    .bind(show_all)
    .bind(status_filter)
    .fetch_all(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(trips)
}

async fn fetch_trip_stops_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    trip_id: Uuid,
) -> AppResult<Vec<CrewTripStopDto>> {
    let stops: Vec<CrewTripStopDto> = sqlx::query_as(
        r#"
        SELECT
            ts.stop_id,
            s.name AS stop_name,
            s.city,
            s.address,
            ST_Y(s.location::geometry) AS lat,
            ST_X(s.location::geometry) AS lon,
            s.geofence_radius_m,
            ts.stop_sequence,
            COALESCE(rs.dwell_minutes, 5) AS dwell_minutes,
            ts.planned_arrival,
            ts.planned_departure,
            ts.estimated_arrival,
            ts.actual_arrival,
            ts.actual_departure
        FROM trip_stops ts
        JOIN stops s ON s.id = ts.stop_id
        JOIN trips t ON t.id = ts.trip_id
        LEFT JOIN route_stops rs ON rs.route_id = t.route_id AND rs.stop_sequence = ts.stop_sequence
        WHERE ts.trip_id = $1
        ORDER BY ts.stop_sequence ASC
        "#,
    )
    .bind(trip_id)
    .fetch_all(&mut **tx)
    .await?;
    Ok(stops)
}

async fn fetch_headcounts_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    trip_id: Uuid,
) -> AppResult<Vec<StopHeadcountDto>> {
    let stops: Vec<HeadcountStopRow> = sqlx::query_as(
        r#"
        SELECT ts.stop_sequence, s.name AS stop_name, s.city
        FROM trip_stops ts
        JOIN stops s ON s.id = ts.stop_id
        WHERE ts.trip_id = $1
        ORDER BY ts.stop_sequence ASC
        "#,
    )
    .bind(trip_id)
    .fetch_all(&mut **tx)
    .await?;

    let tickets: Vec<HeadcountTicketRow> = sqlx::query_as(
        r#"
        SELECT bk.from_stop_seq, bk.to_stop_seq, tk.boarding_status
        FROM tickets tk
        JOIN bookings bk ON bk.id = tk.booking_id
        WHERE bk.trip_id = $1
          AND bk.status = 'CONFIRMED'
        "#,
    )
    .bind(trip_id)
    .fetch_all(&mut **tx)
    .await?;

    Ok(compute_stop_headcounts(&stops, &tickets))
}

pub async fn get_crew_trip_detail(
    pool: &PgPool,
    tenant_id: Uuid,
    user_id: Uuid,
    role: Role,
    trip_id: Uuid,
) -> AppResult<CrewTripDetailDto> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    ensure_crew_trip_access(&mut tx, trip_id, user_id, role).await?;

    let trip: AssignedCrewTripDto = sqlx::query_as(
        r#"
        SELECT
            t.id AS trip_id,
            t.route_id,
            r.code AS route_code,
            r.name AS route_name,
            t.bus_id,
            b.plate_number AS bus_plate,
            b.bus_class,
            sl.layout_type,
            b.seat_capacity,
            t.departure_at,
            t.status,
            CASE
                WHEN t.driver_id = $2 THEN 'DRIVER'
                WHEN t.co_driver_id = $2 THEN 'CO_DRIVER'
                WHEN t.conductor_id = $2 THEN 'CONDUCTOR'
                ELSE 'OPS_STAFF'
            END AS my_role_on_trip,
            t.driver_id,
            u_drv.full_name AS driver_name,
            t.co_driver_id,
            u_codrv.full_name AS co_driver_name,
            t.conductor_id,
            u_cond.full_name AS conductor_name,
            (
                SELECT COUNT(*)
                FROM tickets tk
                JOIN bookings bk ON bk.id = tk.booking_id
                WHERE bk.trip_id = t.id AND bk.status = 'CONFIRMED'
            ) AS booked_tickets_count,
            (
                SELECT COUNT(*)
                FROM tickets tk
                JOIN bookings bk ON bk.id = tk.booking_id
                WHERE bk.trip_id = t.id AND bk.status = 'CONFIRMED' AND tk.boarding_status = 'BOARDED'
            ) AS boarded_tickets_count,
            (
                SELECT ci.overall_status
                FROM crew_inspections ci
                WHERE ci.trip_id = t.id
                ORDER BY ci.inspected_at DESC
                LIMIT 1
            ) AS latest_inspection_status,
            (
                SELECT csl.action
                FROM crew_shift_logs csl
                WHERE csl.trip_id = t.id
                ORDER BY csl.recorded_at DESC
                LIMIT 1
            ) AS latest_shift_action
        FROM trips t
        JOIN routes r ON r.id = t.route_id
        JOIN buses b ON b.id = t.bus_id
        JOIN seat_layouts sl ON sl.id = b.layout_id
        LEFT JOIN users u_drv ON u_drv.id = t.driver_id
        LEFT JOIN users u_codrv ON u_codrv.id = t.co_driver_id
        LEFT JOIN users u_cond ON u_cond.id = t.conductor_id
        WHERE t.id = $1
        "#,
    )
    .bind(trip_id)
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await?;

    let stops = fetch_trip_stops_in_tx(&mut tx, trip_id).await?;
    let headcounts = fetch_headcounts_in_tx(&mut tx, trip_id).await?;

    let latest_inspection: Option<CrewInspectionDto> = sqlx::query_as(
        r#"
        SELECT
            ci.id, ci.trip_id, ci.bus_id, ci.inspector_user_id,
            u.full_name AS inspector_name,
            ci.tires_ok, ci.brakes_ok, ci.lights_ok,
            ci.first_aid_kit_ok, ci.fire_extinguisher_ok, ci.mirrors_windshield_ok,
            ci.fuel_level_pct, ci.odometer_km, ci.overall_status,
            ci.checklist_extra, ci.notes, ci.inspected_at
        FROM crew_inspections ci
        JOIN users u ON u.id = ci.inspector_user_id
        WHERE ci.trip_id = $1
        ORDER BY ci.inspected_at DESC
        LIMIT 1
        "#,
    )
    .bind(trip_id)
    .fetch_optional(&mut *tx)
    .await?;

    let recent_shifts: Vec<CrewShiftLogDto> = sqlx::query_as(
        r#"
        SELECT
            csl.id, csl.trip_id, csl.crew_user_id,
            u.full_name AS crew_name,
            csl.action, csl.handover_to_user_id,
            u_to.full_name AS handover_to_name,
            csl.odometer_km, csl.notes, csl.recorded_at
        FROM crew_shift_logs csl
        JOIN users u ON u.id = csl.crew_user_id
        LEFT JOIN users u_to ON u_to.id = csl.handover_to_user_id
        WHERE csl.trip_id = $1
        ORDER BY csl.recorded_at DESC
        LIMIT 20
        "#,
    )
    .bind(trip_id)
    .fetch_all(&mut *tx)
    .await?;

    let open_incidents_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM trip_incidents WHERE trip_id = $1 AND status <> 'RESOLVED'",
    )
    .bind(trip_id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(CrewTripDetailDto {
        trip,
        stops,
        headcounts,
        latest_inspection,
        recent_shifts,
        open_incidents_count,
    })
}

// ============================================================================
// Pre-Departure Inspections & Shift Handovers
// ============================================================================

pub async fn submit_inspection(
    pool: &PgPool,
    tenant_id: Uuid,
    user_id: Uuid,
    role: Role,
    trip_id: Uuid,
    req: SubmitInspectionRequest,
) -> AppResult<CrewInspectionDto> {
    if !(0..=100).contains(&req.fuel_level_pct) {
        return Err(AppError::Validation(
            "fuel_level_pct must be between 0 and 100".to_string(),
        ));
    }
    if req.odometer_km.is_some_and(|km| km < 0) {
        return Err(AppError::Validation(
            "odometer_km must be non-negative".to_string(),
        ));
    }

    let all_ok = req.tires_ok
        && req.brakes_ok
        && req.lights_ok
        && req.first_aid_kit_ok
        && req.fire_extinguisher_ok
        && req.mirrors_windshield_ok;
    let overall_status = normalize_inspection_status(req.overall_status.as_deref(), all_ok)?;
    let extra = req.checklist_extra.unwrap_or_else(|| serde_json::json!({}));

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let trip = ensure_crew_trip_access(&mut tx, trip_id, user_id, role).await?;

    let id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO crew_inspections (
            tenant_id, trip_id, bus_id, inspector_user_id,
            tires_ok, brakes_ok, lights_ok, first_aid_kit_ok,
            fire_extinguisher_ok, mirrors_windshield_ok,
            fuel_level_pct, odometer_km, overall_status, checklist_extra, notes
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)
        RETURNING id
        "#,
    )
    .bind(tenant_id)
    .bind(trip_id)
    .bind(trip.bus_id)
    .bind(user_id)
    .bind(req.tires_ok)
    .bind(req.brakes_ok)
    .bind(req.lights_ok)
    .bind(req.first_aid_kit_ok)
    .bind(req.fire_extinguisher_ok)
    .bind(req.mirrors_windshield_ok)
    .bind(req.fuel_level_pct)
    .bind(req.odometer_km)
    .bind(&overall_status)
    .bind(&extra)
    .bind(req.notes.as_deref().map(str::trim).filter(|s| !s.is_empty()))
    .fetch_one(&mut *tx)
    .await?;

    let dto: CrewInspectionDto = sqlx::query_as(
        r#"
        SELECT
            ci.id, ci.trip_id, ci.bus_id, ci.inspector_user_id,
            u.full_name AS inspector_name,
            ci.tires_ok, ci.brakes_ok, ci.lights_ok,
            ci.first_aid_kit_ok, ci.fire_extinguisher_ok, ci.mirrors_windshield_ok,
            ci.fuel_level_pct, ci.odometer_km, ci.overall_status,
            ci.checklist_extra, ci.notes, ci.inspected_at
        FROM crew_inspections ci
        JOIN users u ON u.id = ci.inspector_user_id
        WHERE ci.id = $1
        "#,
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(dto)
}

pub async fn list_trip_inspections(
    pool: &PgPool,
    tenant_id: Uuid,
    user_id: Uuid,
    role: Role,
    trip_id: Uuid,
) -> AppResult<Vec<CrewInspectionDto>> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    ensure_crew_trip_access(&mut tx, trip_id, user_id, role).await?;

    let items: Vec<CrewInspectionDto> = sqlx::query_as(
        r#"
        SELECT
            ci.id, ci.trip_id, ci.bus_id, ci.inspector_user_id,
            u.full_name AS inspector_name,
            ci.tires_ok, ci.brakes_ok, ci.lights_ok,
            ci.first_aid_kit_ok, ci.fire_extinguisher_ok, ci.mirrors_windshield_ok,
            ci.fuel_level_pct, ci.odometer_km, ci.overall_status,
            ci.checklist_extra, ci.notes, ci.inspected_at
        FROM crew_inspections ci
        JOIN users u ON u.id = ci.inspector_user_id
        WHERE ci.trip_id = $1
        ORDER BY ci.inspected_at DESC
        "#,
    )
    .bind(trip_id)
    .fetch_all(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(items)
}

pub async fn record_shift_event(
    pool: &PgPool,
    tenant_id: Uuid,
    user_id: Uuid,
    role: Role,
    trip_id: Uuid,
    req: RecordShiftRequest,
) -> AppResult<CrewShiftLogDto> {
    let action = normalize_shift_action(&req.action)?;
    if req.odometer_km.is_some_and(|km| km < 0) {
        return Err(AppError::Validation(
            "odometer_km must be non-negative".to_string(),
        ));
    }
    if action == "HANDOVER" && req.handover_to_user_id.is_none() {
        return Err(AppError::Validation(
            "handover_to_user_id is required when action is HANDOVER".to_string(),
        ));
    }

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let trip = ensure_crew_trip_access(&mut tx, trip_id, user_id, role).await?;

    if let Some(target_uid) = req.handover_to_user_id {
        let is_active_crew: bool = sqlx::query_scalar(
            r#"
            SELECT EXISTS(
                SELECT 1
                FROM tenant_memberships
                WHERE user_id = $1
                  AND is_active = TRUE
                  AND role IN ('DRIVER', 'CONDUCTOR', 'OPS_MANAGER', 'DISPATCHER', 'TENANT_OWNER')
            )
            "#,
        )
        .bind(target_uid)
        .fetch_one(&mut *tx)
        .await?;

        if !is_active_crew {
            return Err(AppError::NotFound(
                "handover_to_user_id is not an active crew/staff member of this tenant"
                    .to_string(),
            ));
        }
    }

    if action == "START_SHIFT" && trip.status == "SCHEDULED" {
        sqlx::query("UPDATE trips SET status = 'BOARDING' WHERE id = $1")
            .bind(trip_id)
            .execute(&mut *tx)
            .await?;
    }

    let id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO crew_shift_logs (
            tenant_id, trip_id, crew_user_id, action, handover_to_user_id, odometer_km, notes
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        RETURNING id
        "#,
    )
    .bind(tenant_id)
    .bind(trip_id)
    .bind(user_id)
    .bind(&action)
    .bind(req.handover_to_user_id)
    .bind(req.odometer_km)
    .bind(req.notes.as_deref().map(str::trim).filter(|s| !s.is_empty()))
    .fetch_one(&mut *tx)
    .await?;

    let dto: CrewShiftLogDto = sqlx::query_as(
        r#"
        SELECT
            csl.id, csl.trip_id, csl.crew_user_id,
            u.full_name AS crew_name,
            csl.action, csl.handover_to_user_id,
            u_to.full_name AS handover_to_name,
            csl.odometer_km, csl.notes, csl.recorded_at
        FROM crew_shift_logs csl
        JOIN users u ON u.id = csl.crew_user_id
        LEFT JOIN users u_to ON u_to.id = csl.handover_to_user_id
        WHERE csl.id = $1
        "#,
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(dto)
}

pub async fn list_shift_logs(
    pool: &PgPool,
    tenant_id: Uuid,
    user_id: Uuid,
    role: Role,
    trip_id: Uuid,
) -> AppResult<Vec<CrewShiftLogDto>> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    ensure_crew_trip_access(&mut tx, trip_id, user_id, role).await?;

    let items: Vec<CrewShiftLogDto> = sqlx::query_as(
        r#"
        SELECT
            csl.id, csl.trip_id, csl.crew_user_id,
            u.full_name AS crew_name,
            csl.action, csl.handover_to_user_id,
            u_to.full_name AS handover_to_name,
            csl.odometer_km, csl.notes, csl.recorded_at
        FROM crew_shift_logs csl
        JOIN users u ON u.id = csl.crew_user_id
        LEFT JOIN users u_to ON u_to.id = csl.handover_to_user_id
        WHERE csl.trip_id = $1
        ORDER BY csl.recorded_at DESC
        "#,
    )
    .bind(trip_id)
    .fetch_all(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(items)
}

// ============================================================================
// Stop Arrival / Departure Progression & Per-Stop Headcounts
// ============================================================================

pub async fn update_trip_stop_status(
    pool: &PgPool,
    tenant_id: Uuid,
    user_id: Uuid,
    role: Role,
    trip_id: Uuid,
    stop_sequence: i32,
    req: UpdateCrewStopStatusRequest,
) -> AppResult<CrewStopStatusResponse> {
    let action = req.action.trim().to_uppercase();
    if !matches!(action.as_str(), "ARRIVED" | "DEPARTED") {
        return Err(AppError::Validation(
            "action must be ARRIVED or DEPARTED".to_string(),
        ));
    }

    let now = req.recorded_at.unwrap_or_else(Utc::now);
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let trip = ensure_crew_trip_access(&mut tx, trip_id, user_id, role).await?;

    if trip.status == "CANCELLED" {
        return Err(AppError::Conflict(
            "Cannot update stop status on a cancelled trip".to_string(),
        ));
    }

    let max_stop_seq: i32 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(stop_sequence), 0) FROM trip_stops WHERE trip_id = $1",
    )
    .bind(trip_id)
    .fetch_one(&mut *tx)
    .await?;

    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM trip_stops WHERE trip_id = $1 AND stop_sequence = $2)",
    )
    .bind(trip_id)
    .bind(stop_sequence)
    .fetch_one(&mut *tx)
    .await?;

    if !exists {
        return Err(AppError::NotFound(format!(
            "Stop sequence {stop_sequence} not found on trip"
        )));
    }

    let mut alighted_count = 0u64;
    let mut no_show_count = 0u64;
    let mut next_trip_status = trip.status.clone();

    if action == "ARRIVED" {
        sqlx::query(
            r#"
            UPDATE trip_stops
            SET actual_arrival = COALESCE(actual_arrival, $3),
                estimated_arrival = COALESCE(actual_arrival, $3)
            WHERE trip_id = $1 AND stop_sequence = $2
            "#,
        )
        .bind(trip_id)
        .bind(stop_sequence)
        .bind(now)
        .execute(&mut *tx)
        .await?;

        if req.auto_mark_alighted.unwrap_or(true) {
            let res = sqlx::query(
                r#"
                UPDATE tickets tk
                SET boarding_status = 'ALIGHTED',
                    alighted_at = $3,
                    alighted_by = $4
                FROM bookings bk
                WHERE tk.booking_id = bk.id
                  AND bk.trip_id = $1
                  AND bk.status = 'CONFIRMED'
                  AND bk.to_stop_seq = $2
                  AND tk.boarding_status = 'BOARDED'
                "#,
            )
            .bind(trip_id)
            .bind(stop_sequence)
            .bind(now)
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
            alighted_count = res.rows_affected();
        }

        if stop_sequence >= max_stop_seq {
            next_trip_status = "COMPLETED".to_string();
        } else if next_trip_status == "SCHEDULED" {
            next_trip_status = "BOARDING".to_string();
        }
    } else {
        // DEPARTED
        sqlx::query(
            r#"
            UPDATE trip_stops
            SET actual_arrival = COALESCE(actual_arrival, $3),
                actual_departure = COALESCE(actual_departure, $3)
            WHERE trip_id = $1 AND stop_sequence = $2
            "#,
        )
        .bind(trip_id)
        .bind(stop_sequence)
        .bind(now)
        .execute(&mut *tx)
        .await?;

        if req.auto_mark_no_show.unwrap_or(false) {
            let res = sqlx::query(
                r#"
                UPDATE tickets tk
                SET boarding_status = 'NO_SHOW'
                FROM bookings bk
                WHERE tk.booking_id = bk.id
                  AND bk.trip_id = $1
                  AND bk.status = 'CONFIRMED'
                  AND bk.from_stop_seq = $2
                  AND tk.boarding_status = 'ISSUED'
                "#,
            )
            .bind(trip_id)
            .bind(stop_sequence)
            .execute(&mut *tx)
            .await?;
            no_show_count = res.rows_affected();
        }

        if stop_sequence < max_stop_seq {
            next_trip_status = "IN_TRANSIT".to_string();
        } else {
            next_trip_status = "COMPLETED".to_string();
        }
    }

    if next_trip_status != trip.status {
        sqlx::query("UPDATE trips SET status = $2 WHERE id = $1")
            .bind(trip_id)
            .bind(&next_trip_status)
            .execute(&mut *tx)
            .await?;
    }

    let stops = fetch_trip_stops_in_tx(&mut tx, trip_id).await?;
    let stop = stops
        .into_iter()
        .find(|s| s.stop_sequence == stop_sequence)
        .ok_or_else(|| AppError::NotFound("Stop not found after update".to_string()))?;

    let headcount = fetch_headcounts_in_tx(&mut tx, trip_id)
        .await?
        .into_iter()
        .find(|h| h.stop_sequence == stop_sequence)
        .ok_or_else(|| AppError::Internal("Headcount missing for stop".to_string()))?;

    tx.commit().await?;

    Ok(CrewStopStatusResponse {
        trip_id,
        trip_status: next_trip_status,
        stop,
        alighted_count,
        no_show_count,
        headcount,
    })
}

pub async fn get_trip_headcounts(
    pool: &PgPool,
    tenant_id: Uuid,
    user_id: Uuid,
    role: Role,
    trip_id: Uuid,
) -> AppResult<Vec<StopHeadcountDto>> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    ensure_crew_trip_access(&mut tx, trip_id, user_id, role).await?;
    let headcounts = fetch_headcounts_in_tx(&mut tx, trip_id).await?;
    tx.commit().await?;
    Ok(headcounts)
}

// ============================================================================
// Fallback PNR / Phone Passenger Lookup & Manual Boarding / Alighting
// ============================================================================

pub async fn search_trip_passengers(
    pool: &PgPool,
    tenant_id: Uuid,
    user_id: Uuid,
    role: Role,
    trip_id: Uuid,
    query: Option<String>,
) -> AppResult<Vec<CrewPassengerItemDto>> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    ensure_crew_trip_access(&mut tx, trip_id, user_id, role).await?;

    let q_filter = query
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{s}%"));

    let rows: Vec<CrewPassengerItemDto> = sqlx::query_as(
        r#"
        SELECT
            tk.id AS ticket_id,
            tk.ticket_number,
            bk.id AS booking_id,
            bk.pnr,
            s.seat_number,
            tk.passenger_name,
            tk.passenger_phone,
            bk.from_stop_seq,
            bk.to_stop_seq,
            tk.boarding_status,
            tk.boarded_at,
            tk.alighted_at
        FROM tickets tk
        JOIN bookings bk ON bk.id = tk.booking_id
        JOIN seats s ON s.id = tk.seat_id
        WHERE bk.trip_id = $1
          AND bk.status = 'CONFIRMED'
          AND (
              $2::text IS NULL
              OR bk.pnr ILIKE $2
              OR COALESCE(tk.ticket_number, '') ILIKE $2
              OR tk.passenger_name ILIKE $2
              OR COALESCE(tk.passenger_phone, '') ILIKE $2
              OR s.seat_number ILIKE $2
          )
        ORDER BY bk.from_stop_seq ASC, s.seat_number ASC
        "#,
    )
    .bind(trip_id)
    .bind(q_filter)
    .fetch_all(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(rows)
}

pub async fn update_passenger_boarding(
    pool: &PgPool,
    tenant_id: Uuid,
    user_id: Uuid,
    role: Role,
    ticket_id: Uuid,
    req: UpdatePassengerBoardingRequest,
) -> AppResult<UpdatePassengerBoardingResponse> {
    let action = req.action.trim().to_uppercase();
    if !matches!(action.as_str(), "BOARD" | "ALIGHT" | "NO_SHOW") {
        return Err(AppError::Validation(
            "action must be BOARD, ALIGHT, or NO_SHOW".to_string(),
        ));
    }

    let now = req.recorded_at.unwrap_or_else(Utc::now);
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    #[derive(FromRow)]
    struct TicketRow {
        trip_id: Uuid,
        from_stop_seq: i32,
        to_stop_seq: i32,
        seat_number: String,
        boarding_status: String,
    }

    let row: TicketRow = sqlx::query_as(
        r#"
        SELECT bk.trip_id, bk.from_stop_seq, bk.to_stop_seq, s.seat_number, tk.boarding_status
        FROM tickets tk
        JOIN bookings bk ON bk.id = tk.booking_id
        JOIN seats s ON s.id = tk.seat_id
        WHERE tk.id = $1
          AND bk.status = 'CONFIRMED'
        FOR UPDATE OF tk
        "#,
    )
    .bind(ticket_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Confirmed ticket not found".to_string()))?;

    ensure_crew_trip_access(&mut tx, row.trip_id, user_id, role).await?;

    let target_status = match action.as_str() {
        "BOARD" => {
            if let Some(current_seq) = req.current_stop_seq {
                if current_seq < row.from_stop_seq || current_seq >= row.to_stop_seq {
                    return Err(AppError::Conflict(format!(
                        "Ticket is valid for stops {} -> {}, not stop {}",
                        row.from_stop_seq, row.to_stop_seq, current_seq
                    )));
                }
            }
            if row.boarding_status == "BOARDED" {
                tx.commit().await?;
                return Ok(UpdatePassengerBoardingResponse {
                    ticket_id,
                    seat_number: row.seat_number,
                    boarding_status: "BOARDED".to_string(),
                    already_in_target_state: true,
                });
            }
            if row.boarding_status != "ISSUED" {
                return Err(AppError::Conflict(format!(
                    "Cannot board ticket from status {}",
                    row.boarding_status
                )));
            }
            sqlx::query(
                r#"
                UPDATE tickets
                SET boarding_status = 'BOARDED',
                    boarded_at = $2,
                    validated_by = $3
                WHERE id = $1
                "#,
            )
            .bind(ticket_id)
            .bind(now)
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
            "BOARDED"
        }
        "ALIGHT" => {
            if row.boarding_status == "ALIGHTED" {
                tx.commit().await?;
                return Ok(UpdatePassengerBoardingResponse {
                    ticket_id,
                    seat_number: row.seat_number,
                    boarding_status: "ALIGHTED".to_string(),
                    already_in_target_state: true,
                });
            }
            if row.boarding_status != "BOARDED" {
                return Err(AppError::Conflict(format!(
                    "Cannot mark ticket ALIGHTED from status {}",
                    row.boarding_status
                )));
            }
            sqlx::query(
                r#"
                UPDATE tickets
                SET boarding_status = 'ALIGHTED',
                    alighted_at = $2,
                    alighted_by = $3
                WHERE id = $1
                "#,
            )
            .bind(ticket_id)
            .bind(now)
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
            "ALIGHTED"
        }
        _ => {
            if row.boarding_status == "NO_SHOW" {
                tx.commit().await?;
                return Ok(UpdatePassengerBoardingResponse {
                    ticket_id,
                    seat_number: row.seat_number,
                    boarding_status: "NO_SHOW".to_string(),
                    already_in_target_state: true,
                });
            }
            if row.boarding_status != "ISSUED" {
                return Err(AppError::Conflict(format!(
                    "Cannot mark ticket NO_SHOW from status {}",
                    row.boarding_status
                )));
            }
            sqlx::query("UPDATE tickets SET boarding_status = 'NO_SHOW' WHERE id = $1")
                .bind(ticket_id)
                .execute(&mut *tx)
                .await?;
            "NO_SHOW"
        }
    };

    tx.commit().await?;

    Ok(UpdatePassengerBoardingResponse {
        ticket_id,
        seat_number: row.seat_number,
        boarding_status: target_status.to_string(),
        already_in_target_state: false,
    })
}

// ============================================================================
// On-Road Incidents, Delay Broadcasts & SOS Alerts
// ============================================================================

async fn fetch_incident_dto(
    tx: &mut Transaction<'_, Postgres>,
    incident_id: Uuid,
) -> AppResult<TripIncidentDto> {
    sqlx::query_as(
        r#"
        SELECT
            ti.id,
            ti.tenant_id,
            ti.trip_id,
            ti.bus_id,
            b.plate_number AS bus_plate,
            r.name AS route_name,
            ti.reported_by,
            u.full_name AS reported_by_name,
            ti.incident_type,
            ti.severity,
            ti.status,
            ti.estimated_delay_minutes,
            ST_Y(ti.location::geometry) AS lat,
            ST_X(ti.location::geometry) AS lon,
            ti.description,
            ti.resolved_by,
            ti.resolved_at,
            ti.resolution_notes,
            ti.created_at
        FROM trip_incidents ti
        JOIN trips t ON t.id = ti.trip_id
        JOIN routes r ON r.id = t.route_id
        JOIN buses b ON b.id = ti.bus_id
        JOIN users u ON u.id = ti.reported_by
        WHERE ti.id = $1
        "#,
    )
    .bind(incident_id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Incident not found".to_string()))
}

pub async fn report_trip_incident(
    pool: &PgPool,
    incident_tx: &broadcast::Sender<TripIncidentDto>,
    tenant_id: Uuid,
    user_id: Uuid,
    role: Role,
    trip_id: Uuid,
    req: ReportIncidentRequest,
) -> AppResult<TripIncidentDto> {
    let (incident_type, severity) =
        normalize_incident_type_and_severity(&req.incident_type, req.severity.as_deref())?;

    if req.estimated_delay_minutes.is_some_and(|m| m < 0) {
        return Err(AppError::Validation(
            "estimated_delay_minutes must be non-negative".to_string(),
        ));
    }

    let coords = match (req.lat, req.lon) {
        (Some(lat), Some(lon)) => {
            if !lat.is_finite()
                || !lon.is_finite()
                || !(-90.0..=90.0).contains(&lat)
                || !(-180.0..=180.0).contains(&lon)
            {
                return Err(AppError::Validation(
                    "Invalid GPS coordinates for incident".to_string(),
                ));
            }
            Some((lat, lon))
        }
        (None, None) => None,
        _ => {
            return Err(AppError::Validation(
                "Both lat and lon must be provided together".to_string(),
            ));
        }
    };

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let trip = ensure_crew_trip_access(&mut tx, trip_id, user_id, role).await?;

    let incident_id: Uuid = match coords {
        Some((lat, lon)) => {
            sqlx::query_scalar(
                r#"
                INSERT INTO trip_incidents (
                    tenant_id, trip_id, bus_id, reported_by,
                    incident_type, severity, estimated_delay_minutes, location, description
                )
                VALUES (
                    $1, $2, $3, $4,
                    $5, $6, $7, ST_SetSRID(ST_MakePoint($8, $9), 4326)::geography, $10
                )
                RETURNING id
                "#,
            )
            .bind(tenant_id)
            .bind(trip_id)
            .bind(trip.bus_id)
            .bind(user_id)
            .bind(&incident_type)
            .bind(&severity)
            .bind(req.estimated_delay_minutes)
            .bind(lon)
            .bind(lat)
            .bind(req.description.as_deref().map(str::trim).filter(|s| !s.is_empty()))
            .fetch_one(&mut *tx)
            .await?
        }
        None => {
            sqlx::query_scalar(
                r#"
                INSERT INTO trip_incidents (
                    tenant_id, trip_id, bus_id, reported_by,
                    incident_type, severity, estimated_delay_minutes, description
                )
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
                RETURNING id
                "#,
            )
            .bind(tenant_id)
            .bind(trip_id)
            .bind(trip.bus_id)
            .bind(user_id)
            .bind(&incident_type)
            .bind(&severity)
            .bind(req.estimated_delay_minutes)
            .bind(req.description.as_deref().map(str::trim).filter(|s| !s.is_empty()))
            .fetch_one(&mut *tx)
            .await?
        }
    };

    // Propagate announced delay onto remaining unvisited trip stops so passengers/dispatch see updated ETAs immediately
    if let Some(delay_mins) = req.estimated_delay_minutes.filter(|m| *m > 0) {
        let delta = Duration::minutes(i64::from(delay_mins));
        sqlx::query(
            r#"
            UPDATE trip_stops
            SET estimated_arrival = COALESCE(estimated_arrival, planned_arrival) + $2
            WHERE trip_id = $1
              AND actual_arrival IS NULL
            "#,
        )
        .bind(trip_id)
        .bind(delta)
        .execute(&mut *tx)
        .await?;
    }

    let dto = fetch_incident_dto(&mut tx, incident_id).await?;
    tx.commit().await?;

    let _ = incident_tx.send(dto.clone());
    Ok(dto)
}

pub async fn list_trip_incidents(
    pool: &PgPool,
    tenant_id: Uuid,
    user_id: Uuid,
    role: Role,
    trip_id: Uuid,
) -> AppResult<Vec<TripIncidentDto>> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    ensure_crew_trip_access(&mut tx, trip_id, user_id, role).await?;

    let items: Vec<TripIncidentDto> = sqlx::query_as(
        r#"
        SELECT
            ti.id, ti.tenant_id, ti.trip_id, ti.bus_id,
            b.plate_number AS bus_plate, r.name AS route_name,
            ti.reported_by, u.full_name AS reported_by_name,
            ti.incident_type, ti.severity, ti.status,
            ti.estimated_delay_minutes,
            ST_Y(ti.location::geometry) AS lat,
            ST_X(ti.location::geometry) AS lon,
            ti.description, ti.resolved_by, ti.resolved_at, ti.resolution_notes, ti.created_at
        FROM trip_incidents ti
        JOIN trips t ON t.id = ti.trip_id
        JOIN routes r ON r.id = t.route_id
        JOIN buses b ON b.id = ti.bus_id
        JOIN users u ON u.id = ti.reported_by
        WHERE ti.trip_id = $1
        ORDER BY ti.created_at DESC
        "#,
    )
    .bind(trip_id)
    .fetch_all(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(items)
}

pub async fn list_tenant_incidents(
    pool: &PgPool,
    tenant_id: Uuid,
    status: Option<String>,
) -> AppResult<Vec<TripIncidentDto>> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let status_filter = status
        .map(|s| s.trim().to_uppercase())
        .filter(|s| !s.is_empty());

    let items: Vec<TripIncidentDto> = sqlx::query_as(
        r#"
        SELECT
            ti.id, ti.tenant_id, ti.trip_id, ti.bus_id,
            b.plate_number AS bus_plate, r.name AS route_name,
            ti.reported_by, u.full_name AS reported_by_name,
            ti.incident_type, ti.severity, ti.status,
            ti.estimated_delay_minutes,
            ST_Y(ti.location::geometry) AS lat,
            ST_X(ti.location::geometry) AS lon,
            ti.description, ti.resolved_by, ti.resolved_at, ti.resolution_notes, ti.created_at
        FROM trip_incidents ti
        JOIN trips t ON t.id = ti.trip_id
        JOIN routes r ON r.id = t.route_id
        JOIN buses b ON b.id = ti.bus_id
        JOIN users u ON u.id = ti.reported_by
        WHERE ($1::text IS NULL OR ti.status = $1)
        ORDER BY ti.created_at DESC
        LIMIT 100
        "#,
    )
    .bind(status_filter)
    .fetch_all(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(items)
}

pub async fn update_incident_status(
    pool: &PgPool,
    incident_tx: &broadcast::Sender<TripIncidentDto>,
    tenant_id: Uuid,
    ops_user_id: Uuid,
    incident_id: Uuid,
    req: UpdateIncidentStatusRequest,
) -> AppResult<TripIncidentDto> {
    let status = req.status.trim().to_uppercase();
    if !matches!(status.as_str(), "ACKNOWLEDGED" | "RESOLVED") {
        return Err(AppError::Validation(
            "status must be ACKNOWLEDGED or RESOLVED".to_string(),
        ));
    }

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    let updated = sqlx::query(
        r#"
        UPDATE trip_incidents
        SET status = $2,
            resolved_by = CASE WHEN $2 = 'RESOLVED' THEN $3 ELSE resolved_by END,
            resolved_at = CASE WHEN $2 = 'RESOLVED' THEN NOW() ELSE resolved_at END,
            resolution_notes = COALESCE($4, resolution_notes)
        WHERE id = $1
        "#,
    )
    .bind(incident_id)
    .bind(&status)
    .bind(ops_user_id)
    .bind(
        req.resolution_notes
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
    )
    .execute(&mut *tx)
    .await?;

    if updated.rows_affected() == 0 {
        return Err(AppError::NotFound("Incident not found".to_string()));
    }

    let dto = fetch_incident_dto(&mut tx, incident_id).await?;
    tx.commit().await?;

    let _ = incident_tx.send(dto.clone());
    Ok(dto)
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspection_status_prevents_passed_when_checks_fail() {
        assert_eq!(
            normalize_inspection_status(None, true).unwrap(),
            "PASSED"
        );
        assert_eq!(
            normalize_inspection_status(None, false).unwrap(),
            "FAILED_MINOR"
        );
        assert!(normalize_inspection_status(Some("PASSED"), false).is_err());
        assert_eq!(
            normalize_inspection_status(Some("failed_critical"), false).unwrap(),
            "FAILED_CRITICAL"
        );
    }

    #[test]
    fn incident_defaults_severity_by_type() {
        assert_eq!(
            normalize_incident_type_and_severity("sos", None).unwrap(),
            ("SOS".to_string(), "SOS".to_string())
        );
        assert_eq!(
            normalize_incident_type_and_severity("breakdown", None).unwrap(),
            ("BREAKDOWN".to_string(), "CRITICAL".to_string())
        );
        assert_eq!(
            normalize_incident_type_and_severity("heavy_traffic", None).unwrap(),
            ("HEAVY_TRAFFIC".to_string(), "WARNING".to_string())
        );
    }

    #[test]
    fn stop_headcounts_track_multi_segment_boarding_and_alighting() {
        let stops = vec![
            HeadcountStopRow {
                stop_sequence: 1,
                stop_name: "Accra".into(),
                city: "Accra".into(),
            },
            HeadcountStopRow {
                stop_sequence: 2,
                stop_name: "Nkawkaw".into(),
                city: "Nkawkaw".into(),
            },
            HeadcountStopRow {
                stop_sequence: 3,
                stop_name: "Kumasi".into(),
                city: "Kumasi".into(),
            },
        ];

        let tickets = vec![
            // Stop 1 -> 3, currently boarded
            HeadcountTicketRow {
                from_stop_seq: 1,
                to_stop_seq: 3,
                boarding_status: "BOARDED".into(),
            },
            // Stop 1 -> 2, already alighted at stop 2
            HeadcountTicketRow {
                from_stop_seq: 1,
                to_stop_seq: 2,
                boarding_status: "ALIGHTED".into(),
            },
            // Stop 2 -> 3, still issued (waiting at Nkawkaw)
            HeadcountTicketRow {
                from_stop_seq: 2,
                to_stop_seq: 3,
                boarding_status: "ISSUED".into(),
            },
            // Stop 1 -> 3, marked no-show at Accra
            HeadcountTicketRow {
                from_stop_seq: 1,
                to_stop_seq: 3,
                boarding_status: "NO_SHOW".into(),
            },
        ];

        let counts = compute_stop_headcounts(&stops, &tickets);
        assert_eq!(counts.len(), 3);

        // Stop 1: 3 expected boarding, 2 boarded (1 BOARDED, 1 ALIGHTED), 1 no-show, 2 expected onboard after stop, 1 currently boarded
        assert_eq!(counts[0].boarding_expected, 3);
        assert_eq!(counts[0].boarded_here, 2);
        assert_eq!(counts[0].no_show_here, 1);
        assert_eq!(counts[0].expected_onboard_after_stop, 2);
        assert_eq!(counts[0].actual_onboard_now, 1);

        // Stop 2: 1 boarding expected (ISSUED), 1 alighting expected (ALIGHTED)
        assert_eq!(counts[1].boarding_expected, 1);
        assert_eq!(counts[1].alighting_expected, 1);
        assert_eq!(counts[1].alighted_here, 1);
        assert_eq!(counts[1].expected_onboard_after_stop, 2);
        assert_eq!(counts[1].actual_onboard_now, 1);

        // Stop 3: 2 alighting expected (1 BOARDED, 1 ISSUED; NO_SHOW excluded), 0 onboard after final stop
        assert_eq!(counts[2].alighting_expected, 2);
        assert_eq!(counts[2].expected_onboard_after_stop, 0);
        assert_eq!(counts[2].actual_onboard_now, 0);
    }
}
