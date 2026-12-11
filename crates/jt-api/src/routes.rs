use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, Query, State,
    },
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::{delete, get, post, put},
    Json, Router,
};
use chrono::NaiveDate;
use jt_booking::{
    confirm_booking, create_pos_booking, get_offline_manifest, get_trip_seat_map, lock_seats,
    search_trips, sync_offline_scans, validate_ticket, ConfirmBookingResponse, LockSeatsRequest,
    LockSeatsResponse, OfflineManifestResponse, OfflineSyncResultItem, PosBookingRequest,
    PosBookingResponse, SearchTripsParams, SeatMapItem, TripSearchItem, ValidateTicketRequest,
    ValidateTicketResponse,
};
use jt_core::{issue_jwt, verify_password, AppError, AppResult, Role};
use jt_ops::{
    assign_trip_crew, block_trip_seats, create_bus, create_route, create_schedule,
    create_seat_layout, create_staff_member, create_stop, create_trip, delete_bus, delete_route,
    delete_schedule, delete_seat_layout, delete_stop, generate_trips_from_schedule, get_bus,
    get_route, get_seat_layout, get_stop, get_tenant_config, list_buses, list_routes,
    list_schedules, list_seat_layouts, list_staff_members, list_stops, list_trips, onboard_tenant,
    unblock_trip_seats, update_bus, update_route, update_staff_member, update_stop,
    update_tenant_config, update_trip_status, AssignTripCrewRequest, BusDto, CreateBusRequest,
    CreateRouteRequest, CreateScheduleRequest, CreateSeatLayoutRequest, CreateStaffRequest,
    CreateStopRequest, CreateTripRequest, GenerateTripsRequest, GenerateTripsResponse,
    OnboardTenantRequest, OnboardTenantResponse, RouteCreated, RouteDto, RouteStopDto,
    ScheduleDto, SeatBlockRequest, SeatBlockResponse, SeatDto, SeatLayoutCreated,
    SeatLayoutDetailDto, SeatLayoutSummaryDto, StaffMemberDto, StopDto, TenantConfigDto,
    TripCreated, TripDto, UpdateBusRequest, UpdateRouteRequest, UpdateStaffRequest,
    UpdateStopRequest, UpdateTenantConfigRequest, UpdateTripStatusRequest,
};
use jt_telemetry::{
    get_fleet_live_snapshot, get_live_trip_snapshot, ingest_telemetry_ping, FleetBusLiveItem,
    LiveTripSnapshot, TelemetryDeps, TelemetryPingRequest,
};
use serde::{Deserialize, Serialize};
use utoipa::{OpenApi, ToSchema};
use utoipa_scalar::{Scalar, Servable};
use uuid::Uuid;

use crate::{
    auth_extractor::{require_crew, require_ops_staff, AuthUser},
    state::AppState,
};

#[derive(Debug, Deserialize, ToSchema)]
pub struct LoginRequest {
    pub tenant_slug: String,
    pub email: String,
    pub password: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LoginResponse {
    pub access_token: String,
    pub tenant_id: Uuid,
    pub user_id: Uuid,
    pub role: Role,
}

#[derive(Debug, Deserialize)]
pub struct PublicSearchQuery {
    pub tenant_id: Option<Uuid>,
    pub from_city: String,
    pub to_city: String,
    pub date: NaiveDate,
}

#[derive(Debug, Deserialize)]
pub struct SeatMapQuery {
    pub tenant_id: Option<Uuid>,
    pub from_stop_seq: i32,
    pub to_stop_seq: i32,
}

#[derive(Debug, Deserialize)]
pub struct StopListQuery {
    pub city: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct TripListQuery {
    pub status: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct StaffListQuery {
    pub role: Option<Role>,
}

#[derive(Debug, Deserialize)]
pub struct PublicStopsQuery {
    pub tenant_id: Option<Uuid>,
    pub city: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PublicRoutesQuery {
    pub tenant_id: Option<Uuid>,
}

fn resolve_public_tenant_id(headers: &HeaderMap, query_tenant: Option<Uuid>) -> AppResult<Uuid> {
    if let Some(id) = query_tenant {
        return Ok(id);
    }
    headers
        .get("X-Tenant-Id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or_else(|| {
            AppError::Validation("Provide tenant_id query param or X-Tenant-Id header".to_string())
        })
}

#[utoipa::path(get, path = "/health", responses((status = 200, description = "Service health check")))]
async fn health_check() -> impl IntoResponse {
    (
        StatusCode::OK,
        Json(serde_json::json!({ "status": "ok", "service": "just-traveling-backend" })),
    )
}

#[utoipa::path(
    post,
    path = "/api/v1/public/tenants/onboard",
    request_body = OnboardTenantRequest,
    responses((status = 201, body = OnboardTenantResponse))
)]
async fn handle_onboard_tenant(
    State(state): State<AppState>,
    Json(req): Json<OnboardTenantRequest>,
) -> AppResult<(StatusCode, Json<OnboardTenantResponse>)> {
    let res = onboard_tenant(&state.db, req).await?;
    Ok((StatusCode::CREATED, Json(res)))
}

#[utoipa::path(
    post,
    path = "/api/v1/auth/login",
    request_body = LoginRequest,
    responses((status = 200, body = LoginResponse))
)]
async fn handle_login(
    State(state): State<AppState>,
    Json(req): Json<LoginRequest>,
) -> AppResult<Json<LoginResponse>> {
    let mut tx = state.db.begin().await?;

    let tenant_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM tenants WHERE LOWER(slug) = LOWER($1) AND status = 'ACTIVE'",
    )
    .bind(req.tenant_slug.trim())
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::Unauthorized("Invalid credentials".to_string()))?;

    // Set tenant context inside transaction so RLS on tenant_memberships permits lookup
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(tenant_id.to_string())
        .execute(&mut *tx)
        .await?;

    let row: Option<(Uuid, String, String)> = sqlx::query_as(
        r#"
        SELECT u.id, u.password_hash, tm.role
        FROM users u
        JOIN tenant_memberships tm ON tm.user_id = u.id AND tm.is_active = TRUE
        WHERE LOWER(u.email) = LOWER($1)
          AND tm.tenant_id = $2
        "#,
    )
    .bind(req.email.trim())
    .bind(tenant_id)
    .fetch_optional(&mut *tx)
    .await?;

    tx.commit().await?;

    let (user_id, password_hash, role_str) =
        row.ok_or_else(|| AppError::Unauthorized("Invalid credentials".to_string()))?;

    if !verify_password(&req.password, &password_hash)? {
        return Err(AppError::Unauthorized("Invalid credentials".to_string()));
    }

    let role: Role = serde_json::from_value(serde_json::Value::String(role_str))
        .map_err(|_| AppError::Internal("Unknown membership role".to_string()))?;

    let token = issue_jwt(
        user_id,
        tenant_id,
        role,
        &state.jwt_secret,
        &state.jwt_issuer,
        24,
    )?;

    Ok(Json(LoginResponse {
        access_token: token,
        tenant_id,
        user_id,
        role,
    }))
}

#[utoipa::path(
    get,
    path = "/api/v1/ops/config",
    responses((status = 200, body = TenantConfigDto))
)]
async fn handle_get_config(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
) -> AppResult<Json<TenantConfigDto>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(get_tenant_config(&state.db, ctx.tenant_id).await?))
}

#[utoipa::path(
    put,
    path = "/api/v1/ops/config",
    request_body = UpdateTenantConfigRequest,
    responses((status = 200, body = TenantConfigDto))
)]
async fn handle_update_config(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Json(req): Json<UpdateTenantConfigRequest>,
) -> AppResult<Json<TenantConfigDto>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(update_tenant_config(&state.db, ctx.tenant_id, req).await?))
}

#[utoipa::path(
    post,
    path = "/api/v1/ops/seat-layouts",
    request_body = CreateSeatLayoutRequest,
    responses((status = 201, body = SeatLayoutCreated))
)]
async fn handle_create_seat_layout(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Json(req): Json<CreateSeatLayoutRequest>,
) -> AppResult<(StatusCode, Json<SeatLayoutCreated>)> {
    require_ops_staff(ctx.role)?;
    let res = create_seat_layout(&state.db, ctx.tenant_id, req).await?;
    Ok((StatusCode::CREATED, Json(res)))
}

#[utoipa::path(
    get,
    path = "/api/v1/ops/seat-layouts",
    responses((status = 200, body = [SeatLayoutSummaryDto]))
)]
async fn handle_list_seat_layouts(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
) -> AppResult<Json<Vec<SeatLayoutSummaryDto>>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(list_seat_layouts(&state.db, ctx.tenant_id).await?))
}

#[utoipa::path(
    get,
    path = "/api/v1/ops/seat-layouts/{layout_id}",
    responses((status = 200, body = SeatLayoutDetailDto))
)]
async fn handle_get_seat_layout(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(layout_id): Path<Uuid>,
) -> AppResult<Json<SeatLayoutDetailDto>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(get_seat_layout(&state.db, ctx.tenant_id, layout_id).await?))
}

#[utoipa::path(
    delete,
    path = "/api/v1/ops/seat-layouts/{layout_id}",
    responses((status = 204, description = "Seat layout deleted"))
)]
async fn handle_delete_seat_layout(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(layout_id): Path<Uuid>,
) -> AppResult<StatusCode> {
    require_ops_staff(ctx.role)?;
    delete_seat_layout(&state.db, ctx.tenant_id, layout_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/api/v1/ops/buses",
    request_body = CreateBusRequest,
    responses((status = 201, body = BusDto))
)]
async fn handle_create_bus(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Json(req): Json<CreateBusRequest>,
) -> AppResult<(StatusCode, Json<BusDto>)> {
    require_ops_staff(ctx.role)?;
    let res = create_bus(&state.db, ctx.tenant_id, req).await?;
    Ok((StatusCode::CREATED, Json(res)))
}

#[utoipa::path(
    get,
    path = "/api/v1/ops/buses",
    responses((status = 200, body = [BusDto]))
)]
async fn handle_list_buses(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
) -> AppResult<Json<Vec<BusDto>>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(list_buses(&state.db, ctx.tenant_id).await?))
}

#[utoipa::path(
    get,
    path = "/api/v1/ops/buses/{bus_id}",
    responses((status = 200, body = BusDto))
)]
async fn handle_get_bus(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(bus_id): Path<Uuid>,
) -> AppResult<Json<BusDto>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(get_bus(&state.db, ctx.tenant_id, bus_id).await?))
}

#[utoipa::path(
    put,
    path = "/api/v1/ops/buses/{bus_id}",
    request_body = UpdateBusRequest,
    responses((status = 200, body = BusDto))
)]
async fn handle_update_bus(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(bus_id): Path<Uuid>,
    Json(req): Json<UpdateBusRequest>,
) -> AppResult<Json<BusDto>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(update_bus(&state.db, ctx.tenant_id, bus_id, req).await?))
}

#[utoipa::path(
    delete,
    path = "/api/v1/ops/buses/{bus_id}",
    responses((status = 204, description = "Bus deleted"))
)]
async fn handle_delete_bus(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(bus_id): Path<Uuid>,
) -> AppResult<StatusCode> {
    require_ops_staff(ctx.role)?;
    delete_bus(&state.db, ctx.tenant_id, bus_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/api/v1/ops/stops",
    request_body = CreateStopRequest,
    responses((status = 201, body = StopDto))
)]
async fn handle_create_stop(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Json(req): Json<CreateStopRequest>,
) -> AppResult<(StatusCode, Json<StopDto>)> {
    require_ops_staff(ctx.role)?;
    let res = create_stop(&state.db, ctx.tenant_id, req).await?;
    Ok((StatusCode::CREATED, Json(res)))
}

#[utoipa::path(
    get,
    path = "/api/v1/ops/stops",
    responses((status = 200, body = [StopDto]))
)]
async fn handle_list_stops(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Query(query): Query<StopListQuery>,
) -> AppResult<Json<Vec<StopDto>>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(list_stops(&state.db, ctx.tenant_id, query.city).await?))
}

#[utoipa::path(
    get,
    path = "/api/v1/ops/stops/{stop_id}",
    responses((status = 200, body = StopDto))
)]
async fn handle_get_stop(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(stop_id): Path<Uuid>,
) -> AppResult<Json<StopDto>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(get_stop(&state.db, ctx.tenant_id, stop_id).await?))
}

#[utoipa::path(
    put,
    path = "/api/v1/ops/stops/{stop_id}",
    request_body = UpdateStopRequest,
    responses((status = 200, body = StopDto))
)]
async fn handle_update_stop(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(stop_id): Path<Uuid>,
    Json(req): Json<UpdateStopRequest>,
) -> AppResult<Json<StopDto>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(update_stop(&state.db, ctx.tenant_id, stop_id, req).await?))
}

#[utoipa::path(
    delete,
    path = "/api/v1/ops/stops/{stop_id}",
    responses((status = 204, description = "Stop deleted"))
)]
async fn handle_delete_stop(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(stop_id): Path<Uuid>,
) -> AppResult<StatusCode> {
    require_ops_staff(ctx.role)?;
    delete_stop(&state.db, ctx.tenant_id, stop_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/api/v1/ops/routes",
    request_body = CreateRouteRequest,
    responses((status = 201, body = RouteCreated))
)]
async fn handle_create_route(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Json(req): Json<CreateRouteRequest>,
) -> AppResult<(StatusCode, Json<RouteCreated>)> {
    require_ops_staff(ctx.role)?;
    let res = create_route(&state.db, ctx.tenant_id, req).await?;
    Ok((StatusCode::CREATED, Json(res)))
}

#[utoipa::path(
    get,
    path = "/api/v1/ops/routes",
    responses((status = 200, body = [RouteDto]))
)]
async fn handle_list_routes(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
) -> AppResult<Json<Vec<RouteDto>>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(list_routes(&state.db, ctx.tenant_id).await?))
}

#[utoipa::path(
    get,
    path = "/api/v1/ops/routes/{route_id}",
    responses((status = 200, body = RouteDto))
)]
async fn handle_get_route(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(route_id): Path<Uuid>,
) -> AppResult<Json<RouteDto>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(get_route(&state.db, ctx.tenant_id, route_id).await?))
}

#[utoipa::path(
    put,
    path = "/api/v1/ops/routes/{route_id}",
    request_body = UpdateRouteRequest,
    responses((status = 200, body = RouteDto))
)]
async fn handle_update_route(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(route_id): Path<Uuid>,
    Json(req): Json<UpdateRouteRequest>,
) -> AppResult<Json<RouteDto>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(update_route(&state.db, ctx.tenant_id, route_id, req).await?))
}

#[utoipa::path(
    delete,
    path = "/api/v1/ops/routes/{route_id}",
    responses((status = 204, description = "Route deleted"))
)]
async fn handle_delete_route(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(route_id): Path<Uuid>,
) -> AppResult<StatusCode> {
    require_ops_staff(ctx.role)?;
    delete_route(&state.db, ctx.tenant_id, route_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/api/v1/ops/trips",
    request_body = CreateTripRequest,
    responses((status = 201, body = TripCreated))
)]
async fn handle_create_trip(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Json(req): Json<CreateTripRequest>,
) -> AppResult<(StatusCode, Json<TripCreated>)> {
    require_ops_staff(ctx.role)?;
    let res = create_trip(&state.db, ctx.tenant_id, req).await?;
    Ok((StatusCode::CREATED, Json(res)))
}

#[utoipa::path(
    get,
    path = "/api/v1/ops/trips",
    responses((status = 200, body = [TripDto]))
)]
async fn handle_list_trips(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Query(query): Query<TripListQuery>,
) -> AppResult<Json<Vec<TripDto>>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(list_trips(&state.db, ctx.tenant_id, query.status).await?))
}

#[utoipa::path(
    put,
    path = "/api/v1/ops/trips/{trip_id}/status",
    request_body = UpdateTripStatusRequest,
    responses((status = 200, body = TripDto))
)]
async fn handle_update_trip_status(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(trip_id): Path<Uuid>,
    Json(req): Json<UpdateTripStatusRequest>,
) -> AppResult<Json<TripDto>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(
        update_trip_status(&state.db, ctx.tenant_id, trip_id, req).await?,
    ))
}

#[utoipa::path(
    put,
    path = "/api/v1/ops/trips/{trip_id}/crew",
    request_body = AssignTripCrewRequest,
    responses((status = 200, body = TripDto))
)]
async fn handle_assign_trip_crew(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(trip_id): Path<Uuid>,
    Json(req): Json<AssignTripCrewRequest>,
) -> AppResult<Json<TripDto>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(
        assign_trip_crew(&state.db, ctx.tenant_id, trip_id, req).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/v1/ops/trips/{trip_id}/seats/block",
    request_body = SeatBlockRequest,
    responses((status = 200, body = SeatBlockResponse))
)]
async fn handle_block_trip_seats(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(trip_id): Path<Uuid>,
    Json(req): Json<SeatBlockRequest>,
) -> AppResult<Json<SeatBlockResponse>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(
        block_trip_seats(&state.db, ctx.tenant_id, trip_id, req).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/v1/ops/trips/{trip_id}/seats/unblock",
    request_body = SeatBlockRequest,
    responses((status = 200, body = SeatBlockResponse))
)]
async fn handle_unblock_trip_seats(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(trip_id): Path<Uuid>,
    Json(req): Json<SeatBlockRequest>,
) -> AppResult<Json<SeatBlockResponse>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(
        unblock_trip_seats(&state.db, ctx.tenant_id, trip_id, req).await?,
    ))
}

#[utoipa::path(
    get,
    path = "/api/v1/ops/trips/{trip_id}/manifest",
    responses((status = 200, body = OfflineManifestResponse))
)]
async fn handle_ops_trip_manifest(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(trip_id): Path<Uuid>,
) -> AppResult<Json<OfflineManifestResponse>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(
        get_offline_manifest(&state.db, ctx.tenant_id, trip_id).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/v1/ops/staff",
    request_body = CreateStaffRequest,
    responses((status = 201, body = StaffMemberDto))
)]
async fn handle_create_staff(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Json(req): Json<CreateStaffRequest>,
) -> AppResult<(StatusCode, Json<StaffMemberDto>)> {
    require_ops_staff(ctx.role)?;
    let res = create_staff_member(&state.db, ctx.tenant_id, req).await?;
    Ok((StatusCode::CREATED, Json(res)))
}

#[utoipa::path(
    get,
    path = "/api/v1/ops/staff",
    responses((status = 200, body = [StaffMemberDto]))
)]
async fn handle_list_staff(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Query(query): Query<StaffListQuery>,
) -> AppResult<Json<Vec<StaffMemberDto>>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(
        list_staff_members(&state.db, ctx.tenant_id, query.role).await?,
    ))
}

#[utoipa::path(
    put,
    path = "/api/v1/ops/staff/{user_id}",
    request_body = UpdateStaffRequest,
    responses((status = 200, body = StaffMemberDto))
)]
async fn handle_update_staff(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(user_id): Path<Uuid>,
    Json(req): Json<UpdateStaffRequest>,
) -> AppResult<Json<StaffMemberDto>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(
        update_staff_member(&state.db, ctx.tenant_id, user_id, req).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/v1/ops/schedules",
    request_body = CreateScheduleRequest,
    responses((status = 201, body = ScheduleDto))
)]
async fn handle_create_schedule(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Json(req): Json<CreateScheduleRequest>,
) -> AppResult<(StatusCode, Json<ScheduleDto>)> {
    require_ops_staff(ctx.role)?;
    let res = create_schedule(&state.db, ctx.tenant_id, req).await?;
    Ok((StatusCode::CREATED, Json(res)))
}

#[utoipa::path(
    get,
    path = "/api/v1/ops/schedules",
    responses((status = 200, body = [ScheduleDto]))
)]
async fn handle_list_schedules(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
) -> AppResult<Json<Vec<ScheduleDto>>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(list_schedules(&state.db, ctx.tenant_id).await?))
}

#[utoipa::path(
    delete,
    path = "/api/v1/ops/schedules/{schedule_id}",
    responses((status = 204, description = "Schedule deleted"))
)]
async fn handle_delete_schedule(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(schedule_id): Path<Uuid>,
) -> AppResult<StatusCode> {
    require_ops_staff(ctx.role)?;
    delete_schedule(&state.db, ctx.tenant_id, schedule_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/api/v1/ops/schedules/{schedule_id}/generate-trips",
    request_body = GenerateTripsRequest,
    responses((status = 200, body = GenerateTripsResponse))
)]
async fn handle_generate_trips(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(schedule_id): Path<Uuid>,
    Json(req): Json<GenerateTripsRequest>,
) -> AppResult<Json<GenerateTripsResponse>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(
        generate_trips_from_schedule(&state.db, ctx.tenant_id, schedule_id, req).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/v1/ops/pos/bookings",
    request_body = PosBookingRequest,
    responses((status = 201, body = PosBookingResponse))
)]
async fn handle_create_pos_booking(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Json(req): Json<PosBookingRequest>,
) -> AppResult<(StatusCode, Json<PosBookingResponse>)> {
    require_ops_staff(ctx.role)?;
    let res = create_pos_booking(&state.db, ctx.tenant_id, req).await?;
    Ok((StatusCode::CREATED, Json(res)))
}

#[utoipa::path(
    get,
    path = "/api/v1/ops/dispatch/fleet/live",
    responses((status = 200, body = [FleetBusLiveItem]))
)]
async fn handle_ops_fleet_live(
    State(mut state): State<AppState>,
    AuthUser(ctx): AuthUser,
) -> AppResult<Json<Vec<FleetBusLiveItem>>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(
        get_fleet_live_snapshot(&state.db, &mut state.redis, ctx.tenant_id).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/v1/crew/tickets/validate",
    request_body = ValidateTicketRequest,
    responses((status = 200, body = ValidateTicketResponse))
)]
async fn handle_validate_ticket(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Json(req): Json<ValidateTicketRequest>,
) -> AppResult<Json<ValidateTicketResponse>> {
    require_crew(ctx.role)?;
    Ok(Json(
        validate_ticket(&state.db, ctx.tenant_id, ctx.user_id, req).await?,
    ))
}

#[utoipa::path(
    get,
    path = "/api/v1/crew/trips/{trip_id}/offline-manifest",
    responses((status = 200, body = OfflineManifestResponse))
)]
async fn handle_offline_manifest(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(trip_id): Path<Uuid>,
) -> AppResult<Json<OfflineManifestResponse>> {
    require_crew(ctx.role)?;
    Ok(Json(
        get_offline_manifest(&state.db, ctx.tenant_id, trip_id).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/v1/crew/tickets/sync-offline",
    request_body = Vec<ValidateTicketRequest>,
    responses((status = 200, body = [OfflineSyncResultItem]))
)]
async fn handle_sync_offline_scans(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Json(scans): Json<Vec<ValidateTicketRequest>>,
) -> AppResult<Json<Vec<OfflineSyncResultItem>>> {
    require_crew(ctx.role)?;
    Ok(Json(
        sync_offline_scans(&state.db, ctx.tenant_id, ctx.user_id, scans).await,
    ))
}

#[utoipa::path(
    get,
    path = "/api/v1/public/trips/{trip_id}/live",
    responses((status = 200, body = Option<LiveTripSnapshot>))
)]
async fn handle_live_trip_snapshot(
    State(mut state): State<AppState>,
    Path(trip_id): Path<Uuid>,
) -> AppResult<Json<Option<LiveTripSnapshot>>> {
    Ok(Json(get_live_trip_snapshot(&mut state.redis, trip_id).await?))
}

#[utoipa::path(
    post,
    path = "/api/v1/crew/trips/{trip_id}/telemetry",
    request_body = TelemetryPingRequest,
    responses((status = 200, body = LiveTripSnapshot))
)]
async fn handle_telemetry_ping(
    State(mut state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(trip_id): Path<Uuid>,
    Json(req): Json<TelemetryPingRequest>,
) -> AppResult<Json<LiveTripSnapshot>> {
    require_crew(ctx.role)?;
    let snap = ingest_telemetry_ping(
        TelemetryDeps {
            pool: &state.db,
            redis: &mut state.redis,
            http: &state.http,
            google_routes_api_key: &state.google_routes_api_key,
            live_tx: &state.live_tx,
        },
        ctx.tenant_id,
        trip_id,
        req,
    )
    .await?;
    Ok(Json(snap))
}

#[utoipa::path(
    get,
    path = "/api/v1/public/stops",
    responses((status = 200, body = [StopDto]))
)]
async fn handle_public_stops(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<PublicStopsQuery>,
) -> AppResult<Json<Vec<StopDto>>> {
    let tenant_id = resolve_public_tenant_id(&headers, query.tenant_id)?;
    Ok(Json(list_stops(&state.db, tenant_id, query.city).await?))
}

#[utoipa::path(
    get,
    path = "/api/v1/public/routes",
    responses((status = 200, body = [RouteDto]))
)]
async fn handle_public_routes(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<PublicRoutesQuery>,
) -> AppResult<Json<Vec<RouteDto>>> {
    let tenant_id = resolve_public_tenant_id(&headers, query.tenant_id)?;
    Ok(Json(list_routes(&state.db, tenant_id).await?))
}

#[utoipa::path(
    get,
    path = "/api/v1/public/search",
    responses((status = 200, body = [TripSearchItem]))
)]
async fn handle_public_search(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<PublicSearchQuery>,
) -> AppResult<Json<Vec<TripSearchItem>>> {
    let tenant_id = resolve_public_tenant_id(&headers, query.tenant_id)?;
    let results = search_trips(
        &state.db,
        tenant_id,
        SearchTripsParams {
            from_city: query.from_city,
            to_city: query.to_city,
            date: query.date,
        },
    )
    .await?;
    Ok(Json(results))
}

#[utoipa::path(
    get,
    path = "/api/v1/public/trips/{trip_id}/seats",
    responses((status = 200, body = [SeatMapItem]))
)]
async fn handle_trip_seats(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(trip_id): Path<Uuid>,
    Query(query): Query<SeatMapQuery>,
) -> AppResult<Json<Vec<SeatMapItem>>> {
    let tenant_id = resolve_public_tenant_id(&headers, query.tenant_id)?;
    let seats = get_trip_seat_map(
        &state.db,
        tenant_id,
        trip_id,
        query.from_stop_seq,
        query.to_stop_seq,
    )
    .await?;
    Ok(Json(seats))
}

#[utoipa::path(
    post,
    path = "/api/v1/passenger/bookings/lock",
    request_body = LockSeatsRequest,
    responses((status = 201, body = LockSeatsResponse))
)]
async fn handle_lock_seats(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Json(req): Json<LockSeatsRequest>,
) -> AppResult<(StatusCode, Json<LockSeatsResponse>)> {
    let res = lock_seats(&state.db, ctx.tenant_id, Some(ctx.user_id), req).await?;
    Ok((StatusCode::CREATED, Json(res)))
}

#[utoipa::path(
    post,
    path = "/api/v1/passenger/bookings/{booking_id}/confirm",
    responses((status = 200, body = ConfirmBookingResponse))
)]
async fn handle_confirm_booking(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(booking_id): Path<Uuid>,
) -> AppResult<Json<ConfirmBookingResponse>> {
    Ok(Json(
        confirm_booking(&state.db, ctx.tenant_id, booking_id).await?,
    ))
}

async fn handle_ws_trip_track(
    State(state): State<AppState>,
    Path(trip_id): Path<Uuid>,
    ws: WebSocketUpgrade,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| {
        stream_filtered_updates(socket, state, move |snap| snap.trip_id == trip_id)
    })
}

async fn handle_ws_ops_fleet(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    ws: WebSocketUpgrade,
) -> AppResult<impl IntoResponse> {
    require_ops_staff(ctx.role)?;
    let tenant_id = ctx.tenant_id;
    Ok(ws.on_upgrade(move |socket| {
        stream_filtered_updates(socket, state, move |snap| snap.tenant_id == tenant_id)
    }))
}

async fn stream_filtered_updates(
    mut socket: WebSocket,
    state: AppState,
    predicate: impl Fn(&LiveTripSnapshot) -> bool,
) {
    let mut rx = state.live_tx.subscribe();
    loop {
        tokio::select! {
            recv = rx.recv() => {
                match recv {
                    Ok(snapshot) => {
                        if predicate(&snapshot) {
                            if let Ok(payload) = serde_json::to_string(&snapshot) {
                                if socket.send(Message::Text(payload.into())).await.is_err() {
                                    break;
                                }
                            }
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Close(_))) => continue,
                    None | Some(Err(_)) => break,
                    Some(Ok(_)) => {}
                }
            }
        }
    }
}

#[derive(OpenApi)]
#[openapi(
    paths(
        health_check,
        handle_onboard_tenant,
        handle_login,
        handle_get_config,
        handle_update_config,
        handle_create_seat_layout,
        handle_list_seat_layouts,
        handle_get_seat_layout,
        handle_delete_seat_layout,
        handle_create_bus,
        handle_list_buses,
        handle_get_bus,
        handle_update_bus,
        handle_delete_bus,
        handle_create_stop,
        handle_list_stops,
        handle_get_stop,
        handle_update_stop,
        handle_delete_stop,
        handle_create_route,
        handle_list_routes,
        handle_get_route,
        handle_update_route,
        handle_delete_route,
        handle_create_trip,
        handle_list_trips,
        handle_update_trip_status,
        handle_assign_trip_crew,
        handle_block_trip_seats,
        handle_unblock_trip_seats,
        handle_ops_trip_manifest,
        handle_create_staff,
        handle_list_staff,
        handle_update_staff,
        handle_create_schedule,
        handle_list_schedules,
        handle_delete_schedule,
        handle_generate_trips,
        handle_create_pos_booking,
        handle_ops_fleet_live,
        handle_validate_ticket,
        handle_offline_manifest,
        handle_sync_offline_scans,
        handle_live_trip_snapshot,
        handle_telemetry_ping,
        handle_public_stops,
        handle_public_routes,
        handle_public_search,
        handle_trip_seats,
        handle_lock_seats,
        handle_confirm_booking
    ),
    components(schemas(
        LoginRequest,
        LoginResponse,
        OnboardTenantRequest,
        OnboardTenantResponse,
        UpdateTenantConfigRequest,
        TenantConfigDto,
        CreateSeatLayoutRequest,
        SeatLayoutCreated,
        SeatLayoutSummaryDto,
        SeatDto,
        SeatLayoutDetailDto,
        CreateBusRequest,
        UpdateBusRequest,
        BusDto,
        CreateStopRequest,
        UpdateStopRequest,
        StopDto,
        CreateRouteRequest,
        UpdateRouteRequest,
        RouteCreated,
        RouteStopDto,
        RouteDto,
        CreateTripRequest,
        UpdateTripStatusRequest,
        AssignTripCrewRequest,
        TripCreated,
        TripDto,
        SeatBlockRequest,
        SeatBlockResponse,
        CreateStaffRequest,
        UpdateStaffRequest,
        StaffMemberDto,
        CreateScheduleRequest,
        ScheduleDto,
        GenerateTripsRequest,
        GenerateTripsResponse,
        PosBookingRequest,
        PosBookingResponse,
        FleetBusLiveItem,
        ValidateTicketRequest,
        ValidateTicketResponse,
        OfflineManifestResponse,
        OfflineSyncResultItem,
        TelemetryPingRequest,
        LiveTripSnapshot,
        TripSearchItem,
        SeatMapItem,
        LockSeatsRequest,
        LockSeatsResponse,
        ConfirmBookingResponse,
        Role
    ))
)]
struct ApiDoc;

pub fn build_router(state: AppState) -> Router {
    let ops_routes = Router::new()
        .route("/config", get(handle_get_config).put(handle_update_config))
        .route(
            "/seat-layouts",
            post(handle_create_seat_layout).get(handle_list_seat_layouts),
        )
        .route(
            "/seat-layouts/{layout_id}",
            get(handle_get_seat_layout).delete(handle_delete_seat_layout),
        )
        .route("/buses", post(handle_create_bus).get(handle_list_buses))
        .route(
            "/buses/{bus_id}",
            get(handle_get_bus)
                .put(handle_update_bus)
                .delete(handle_delete_bus),
        )
        .route("/stops", post(handle_create_stop).get(handle_list_stops))
        .route(
            "/stops/{stop_id}",
            get(handle_get_stop)
                .put(handle_update_stop)
                .delete(handle_delete_stop),
        )
        .route("/routes", post(handle_create_route).get(handle_list_routes))
        .route(
            "/routes/{route_id}",
            get(handle_get_route)
                .put(handle_update_route)
                .delete(handle_delete_route),
        )
        .route("/trips", post(handle_create_trip).get(handle_list_trips))
        .route("/trips/{trip_id}/status", put(handle_update_trip_status))
        .route("/trips/{trip_id}/crew", put(handle_assign_trip_crew))
        .route("/trips/{trip_id}/seats/block", post(handle_block_trip_seats))
        .route(
            "/trips/{trip_id}/seats/unblock",
            post(handle_unblock_trip_seats),
        )
        .route("/trips/{trip_id}/manifest", get(handle_ops_trip_manifest))
        .route("/staff", post(handle_create_staff).get(handle_list_staff))
        .route("/staff/{user_id}", put(handle_update_staff))
        .route(
            "/schedules",
            post(handle_create_schedule).get(handle_list_schedules),
        )
        .route("/schedules/{schedule_id}", delete(handle_delete_schedule))
        .route(
            "/schedules/{schedule_id}/generate-trips",
            post(handle_generate_trips),
        )
        .route("/pos/bookings", post(handle_create_pos_booking))
        .route("/dispatch/fleet/live", get(handle_ops_fleet_live));

    let crew_routes = Router::new()
        .route("/tickets/validate", post(handle_validate_ticket))
        .route("/tickets/sync-offline", post(handle_sync_offline_scans))
        .route("/trips/{trip_id}/offline-manifest", get(handle_offline_manifest))
        .route("/trips/{trip_id}/telemetry", post(handle_telemetry_ping));

    let public_routes = Router::new()
        .route("/tenants/onboard", post(handle_onboard_tenant))
        .route("/stops", get(handle_public_stops))
        .route("/routes", get(handle_public_routes))
        .route("/search", get(handle_public_search))
        .route("/trips/{trip_id}/seats", get(handle_trip_seats))
        .route("/trips/{trip_id}/live", get(handle_live_trip_snapshot));

    let passenger_routes = Router::new()
        .route("/bookings/lock", post(handle_lock_seats))
        .route("/bookings/{booking_id}/confirm", post(handle_confirm_booking));

    Router::new()
        .route("/health", get(health_check))
        .route("/api/v1/auth/login", post(handle_login))
        .nest("/api/v1/ops", ops_routes)
        .nest("/api/v1/crew", crew_routes)
        .nest("/api/v1/public", public_routes)
        .nest("/api/v1/passenger", passenger_routes)
        .route("/ws/trips/{trip_id}/track", get(handle_ws_trip_track))
        .route("/ws/ops/fleet", get(handle_ws_ops_fleet))
        .merge(Scalar::with_url("/docs", ApiDoc::openapi()))
        .with_state(state)
}
