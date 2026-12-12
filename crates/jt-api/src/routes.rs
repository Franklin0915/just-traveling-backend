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
use chrono::{DateTime, NaiveDate, Utc};
use jt_booking::{
    cancel_passenger_booking, checkout_booking, create_or_get_share_link,
    create_pos_booking, get_offline_manifest, get_passenger_booking_detail,
    get_public_trip_detail, get_public_trip_reviews, get_shared_trip_view,
    get_trip_seat_layout_grid, get_trip_seat_map, list_active_tenant_ids,
    list_passenger_bookings, list_passenger_reviews, list_public_destinations, lock_seats,
    quote_booking, reschedule_passenger_booking,
    resolve_passenger_ticket_tenant, resolve_public_trip_tenant, revoke_share_link,
    search_trips_across_operators, submit_trip_review, sync_offline_scans, validate_ticket,
    AppliedPromoDto, CheckoutBookingRequest, CheckoutBookingResponse,
    DestinationCityDto, IssuedTicketDto, LockSeatsRequest, LockSeatsResponse,
    OfflineManifestResponse, OfflineSyncResultItem, PassengerBookingDetailDto,
    PassengerBookingSummaryDto, PassengerCancelRequest, PassengerCancelResponse,
    PassengerTicketDetailDto, PosBookingRequest, PosBookingResponse, PublicReviewItemDto,
    PublicTripDetailDto, PublicTripStopDto, PublicTripTicketTypeDto, QuoteBookingRequest,
    QuoteBookingResponse, QuoteSeatBreakdown, QuoteSeatInput, RescheduleBookingRequest,
    RescheduleBookingResponse, SearchTripsParams, SeatMapItem, SeatPassengerInput,
    ShareTripResponse, SharedTripStopDto, SharedTripViewDto, SubmitTripReviewRequest,
    TripAddonPricingDto, TripReviewDto, TripReviewsSummaryDto, TripSearchItem,
    TripSeatGridResponse, ValidateTicketRequest, ValidateTicketResponse,
};
use jt_core::{AppError, AppResult, Role};
use jt_crew::{
    get_crew_trip_detail, get_trip_headcounts, list_assigned_trips, list_shift_logs,
    list_tenant_incidents, list_trip_incidents, list_trip_inspections, record_shift_event,
    report_trip_incident, search_trip_passengers, submit_inspection, update_incident_status,
    update_passenger_boarding, update_trip_stop_status, verify_crew_trip_access,
    AssignedCrewTripDto, CrewInspectionDto, CrewPassengerItemDto, CrewShiftLogDto,
    CrewStopStatusResponse, CrewTripDetailDto, CrewTripStopDto, RecordShiftRequest,
    ReportIncidentRequest, StopHeadcountDto, SubmitInspectionRequest, TripIncidentDto,
    UpdateCrewStopStatusRequest, UpdateIncidentStatusRequest, UpdatePassengerBoardingRequest,
    UpdatePassengerBoardingResponse,
};
use jt_ops::{
    admin_delete_tenant, admin_delete_user, admin_get_tenant_detail, admin_list_tenants,
    admin_list_users, admin_update_tenant_status, admin_update_tenant_verification,
    admin_update_user, assign_trip_bus, assign_trip_crew, block_trip_seats, cancel_ops_booking,
    change_password, confirm_email_verification, confirm_phone_verification, create_bus,
    create_promo_code, create_route, create_schedule, create_seat_layout, create_staff_member,
    create_stop, create_ticket_template, create_ticket_type, create_trip, delete_bus,
    delete_my_account, delete_promo_code, delete_route, delete_schedule, delete_seat_layout,
    delete_stop, delete_ticket_template, delete_ticket_type, forgot_password,
    generate_seat_layout_preset, generate_trips_from_schedule, get_bus, get_my_profile,
    get_ops_booking_detail, get_platform_overview, get_route, get_seat_layout, get_stop,
    get_tenant_config, get_tenant_payment_account, get_ticket_template, list_buses,
    list_eligible_buses_for_route,
    list_ops_bookings, list_ops_tickets, list_promo_codes, list_route_buses, list_routes,
    list_schedules, list_seat_layouts, list_staff_members, list_stops, list_ticket_templates,
    list_ticket_types, list_trips, login_account, logout_session, onboard_tenant,
    preview_ticket_template, refresh_session, register_account, remove_route_bus,
    render_ops_ticket, request_email_verification, request_phone_verification, reset_password,
    set_route_buses, unblock_trip_seats, update_bus, update_my_profile, update_ops_ticket,
    update_promo_code, update_route, update_schedule, update_seat_layout, update_staff_member,
    update_stop, update_tenant_config, update_tenant_payment_account, update_ticket_template,
    update_ticket_type,
    update_trip_status, AdminTenantDetailDto, AdminTenantDto, AdminTenantListQuery,
    AdminTenantMemberDto, AdminUpdateUserRequest, AdminUserDto, AdminUserListQuery,
    AssignTripBusRequest, AssignTripBusResponse, AssignTripCrewRequest, BusDto,
    ChangePasswordRequest, ConfirmOtpRequest, CreateBusRequest, CreateRouteRequest,
    CreateScheduleRequest, CreateSeatLayoutRequest, CreateStaffRequest, CreateStopRequest,
    CreateTripRequest, CustomTicketField, DeleteAccountRequest, DeleteAccountResponse,
    DeleteTenantRequest, DeleteTenantResponse, EligibleBusDto, ForgotPasswordRequest,
    GenerateSeatLayoutPresetRequest, GenerateTripsRequest, GenerateTripsResponse, GridCellDto,
    LoginRequest, LoginResponse, LogoutRequest, LogoutResponse, MembershipSummaryDto,
    OnboardTenantRequest, OnboardTenantResponse, OpsBookingDetailDto, OpsBookingSummaryDto,
    OpsTicketSummaryDto, PlatformOverviewDto, PreviewTicketTemplateRequest, PromoCodeDto,
    RefreshTokenRequest, RegisterRequest, RegisterResponse, RenderedTicketDto,
    RequestPhoneVerifyRequest, ResetPasswordRequest, RouteBusAssignmentDto,
    RouteBusAssignmentInput, RouteCreated, RouteDto, RouteStopDto, ScheduleDto, SeatBlockRequest,
    SeatBlockResponse, SeatDefinitionInput, SeatDto, SeatLayoutCreated, SeatLayoutDetailDto,
    SeatLayoutSummaryDto, SetRouteBusesRequest, StaffMemberDto, StatusFlagResponse, StopDto,
    TenantConfigDto, TenantPaymentAccountDto, TicketDisplayOptions, TicketTemplateDto,
    TicketTypeDto, TripCreated, TripDto,
    UpdateBusRequest, UpdateOpsTicketRequest, UpdateProfileRequest, UpdateRouteRequest,
    UpdateScheduleRequest, UpdateSeatLayoutRequest, UpdateStaffRequest, UpdateStopRequest,
    UpdateTenantConfigRequest, UpdateTenantPaymentAccountRequest, UpdateTenantStatusRequest,
    UpdateTenantVerificationRequest,
    UpdateTripStatusRequest, UpsertPromoCodeRequest, UpsertTicketTemplateRequest,
    UpsertTicketTypeRequest, UserProfileResponse, VerificationDispatchResponse,
};
use jt_telemetry::{
    get_fleet_live_snapshot, get_live_trip_snapshot, ingest_telemetry_batch, ingest_telemetry_ping,
    FleetBusLiveItem, LiveTripSnapshot, TelemetryBatchResponse, TelemetryDeps, TelemetryPingRequest,
};
use serde::{Deserialize, Serialize};
use utoipa::{OpenApi, ToSchema};
use utoipa_scalar::{Scalar, Servable};
use uuid::Uuid;

use crate::{
    auth_extractor::{require_crew, require_ops_staff, AccountUser, AuthUser, PlatformAdminUser},
    state::AppState,
};

#[derive(Debug, Deserialize)]
pub struct PublicSearchQuery {
    pub tenant_id: Option<Uuid>,
    pub from_city: String,
    pub to_city: String,
    pub date: NaiveDate,
    pub bus_class: Option<String>,
    pub amenities: Option<String>,
    pub min_seats: Option<i64>,
    pub max_fare_minor: Option<i64>,
    pub sort_by: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PublicDestinationsQuery {
    pub tenant_id: Option<Uuid>,
    pub from_city: Option<String>,
    pub q: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PassengerBookingsQuery {
    pub status: Option<String>,
    pub upcoming_only: Option<bool>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PublicSharedTripResponse {
    pub trip: SharedTripViewDto,
    pub live_snapshot: Option<LiveTripSnapshot>,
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
pub struct BusListQuery {
    pub status: Option<String>,
    pub bus_class: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct EligibleBusesQuery {
    pub bus_class: Option<String>,
    pub departure_at: Option<DateTime<Utc>>,
    pub assigned_only: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct OpsBookingsQuery {
    pub trip_id: Option<Uuid>,
    pub pnr: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct OpsTicketsQuery {
    pub trip_id: Option<Uuid>,
    pub pnr: Option<String>,
    pub boarding_status: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RenderTicketQuery {
    pub template_id: Option<Uuid>,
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

#[derive(Debug, Deserialize)]
pub struct CrewAssignedTripsQuery {
    pub status: Option<String>,
    pub include_all: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct CrewPassengersQuery {
    pub q: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct IncidentsQuery {
    pub status: Option<String>,
}

fn optional_public_tenant_id(headers: &HeaderMap, query_tenant: Option<Uuid>) -> Option<Uuid> {
    query_tenant.or_else(|| {
        headers
            .get("X-Tenant-Id")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| Uuid::parse_str(s).ok())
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
    path = "/api/v1/auth/register",
    request_body = RegisterRequest,
    responses((status = 201, body = RegisterResponse))
)]
async fn handle_register(
    State(state): State<AppState>,
    Json(req): Json<RegisterRequest>,
) -> AppResult<(StatusCode, Json<RegisterResponse>)> {
    let res = register_account(&state.db, &state.auth_config(), req).await?;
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
    Ok(Json(
        login_account(&state.db, &state.auth_config(), req).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/v1/auth/refresh",
    request_body = RefreshTokenRequest,
    responses((status = 200, body = LoginResponse))
)]
async fn handle_refresh_token(
    State(state): State<AppState>,
    Json(req): Json<RefreshTokenRequest>,
) -> AppResult<Json<LoginResponse>> {
    Ok(Json(
        refresh_session(&state.db, &state.auth_config(), req).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/v1/auth/logout",
    request_body = LogoutRequest,
    responses((status = 200, body = LogoutResponse))
)]
async fn handle_logout(
    State(state): State<AppState>,
    AccountUser(ctx): AccountUser,
    Json(req): Json<LogoutRequest>,
) -> AppResult<Json<LogoutResponse>> {
    Ok(Json(logout_session(&state.db, ctx.user_id, req).await?))
}

#[utoipa::path(
    get,
    path = "/api/v1/auth/me",
    responses((status = 200, body = UserProfileResponse))
)]
async fn handle_get_me(
    State(state): State<AppState>,
    AccountUser(ctx): AccountUser,
) -> AppResult<Json<UserProfileResponse>> {
    Ok(Json(get_my_profile(&state.db, ctx.user_id).await?))
}

#[utoipa::path(
    put,
    path = "/api/v1/auth/me",
    request_body = UpdateProfileRequest,
    responses((status = 200, body = UserProfileResponse))
)]
async fn handle_update_me(
    State(state): State<AppState>,
    AccountUser(ctx): AccountUser,
    Json(req): Json<UpdateProfileRequest>,
) -> AppResult<Json<UserProfileResponse>> {
    Ok(Json(update_my_profile(&state.db, ctx.user_id, req).await?))
}

#[utoipa::path(
    delete,
    path = "/api/v1/auth/me",
    request_body = DeleteAccountRequest,
    responses((status = 200, body = DeleteAccountResponse))
)]
async fn handle_delete_me(
    State(state): State<AppState>,
    AccountUser(ctx): AccountUser,
    Json(req): Json<DeleteAccountRequest>,
) -> AppResult<Json<DeleteAccountResponse>> {
    Ok(Json(delete_my_account(&state.db, ctx.user_id, req).await?))
}

#[utoipa::path(
    post,
    path = "/api/v1/auth/verify/email/request",
    responses((status = 200, body = VerificationDispatchResponse))
)]
async fn handle_request_email_verify(
    State(state): State<AppState>,
    AccountUser(ctx): AccountUser,
) -> AppResult<Json<VerificationDispatchResponse>> {
    Ok(Json(
        request_email_verification(&state.db, &state.auth_config(), ctx.user_id).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/v1/auth/verify/email/confirm",
    request_body = ConfirmOtpRequest,
    responses((status = 200, body = UserProfileResponse))
)]
async fn handle_confirm_email_verify(
    State(state): State<AppState>,
    AccountUser(ctx): AccountUser,
    Json(req): Json<ConfirmOtpRequest>,
) -> AppResult<Json<UserProfileResponse>> {
    Ok(Json(
        confirm_email_verification(&state.db, ctx.user_id, req).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/v1/auth/verify/phone/request",
    request_body = RequestPhoneVerifyRequest,
    responses((status = 200, body = VerificationDispatchResponse))
)]
async fn handle_request_phone_verify(
    State(state): State<AppState>,
    AccountUser(ctx): AccountUser,
    Json(req): Json<RequestPhoneVerifyRequest>,
) -> AppResult<Json<VerificationDispatchResponse>> {
    Ok(Json(
        request_phone_verification(&state.db, &state.auth_config(), ctx.user_id, req).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/v1/auth/verify/phone/confirm",
    request_body = ConfirmOtpRequest,
    responses((status = 200, body = UserProfileResponse))
)]
async fn handle_confirm_phone_verify(
    State(state): State<AppState>,
    AccountUser(ctx): AccountUser,
    Json(req): Json<ConfirmOtpRequest>,
) -> AppResult<Json<UserProfileResponse>> {
    Ok(Json(
        confirm_phone_verification(&state.db, ctx.user_id, req).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/v1/auth/password/forgot",
    request_body = ForgotPasswordRequest,
    responses((status = 200, body = VerificationDispatchResponse))
)]
async fn handle_forgot_password(
    State(state): State<AppState>,
    Json(req): Json<ForgotPasswordRequest>,
) -> AppResult<Json<VerificationDispatchResponse>> {
    Ok(Json(
        forgot_password(&state.db, &state.auth_config(), req).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/v1/auth/password/reset",
    request_body = ResetPasswordRequest,
    responses((status = 200, body = StatusFlagResponse))
)]
async fn handle_reset_password(
    State(state): State<AppState>,
    Json(req): Json<ResetPasswordRequest>,
) -> AppResult<Json<StatusFlagResponse>> {
    Ok(Json(reset_password(&state.db, req).await?))
}

#[utoipa::path(
    post,
    path = "/api/v1/auth/password/change",
    request_body = ChangePasswordRequest,
    responses((status = 200, body = StatusFlagResponse))
)]
async fn handle_change_password(
    State(state): State<AppState>,
    AccountUser(ctx): AccountUser,
    Json(req): Json<ChangePasswordRequest>,
) -> AppResult<Json<StatusFlagResponse>> {
    Ok(Json(change_password(&state.db, ctx.user_id, req).await?))
}

#[utoipa::path(
    get,
    path = "/api/v1/admin/overview",
    responses((status = 200, body = PlatformOverviewDto))
)]
async fn handle_admin_overview(
    State(state): State<AppState>,
    PlatformAdminUser(_ctx): PlatformAdminUser,
) -> AppResult<Json<PlatformOverviewDto>> {
    Ok(Json(get_platform_overview(&state.db).await?))
}

#[utoipa::path(
    get,
    path = "/api/v1/admin/tenants",
    responses((status = 200, body = [AdminTenantDto]))
)]
async fn handle_admin_list_tenants(
    State(state): State<AppState>,
    PlatformAdminUser(_ctx): PlatformAdminUser,
    Query(query): Query<AdminTenantListQuery>,
) -> AppResult<Json<Vec<AdminTenantDto>>> {
    Ok(Json(admin_list_tenants(&state.db, query).await?))
}

#[utoipa::path(
    get,
    path = "/api/v1/admin/tenants/{tenant_id}",
    responses((status = 200, body = AdminTenantDetailDto))
)]
async fn handle_admin_get_tenant(
    State(state): State<AppState>,
    PlatformAdminUser(_ctx): PlatformAdminUser,
    Path(tenant_id): Path<Uuid>,
) -> AppResult<Json<AdminTenantDetailDto>> {
    Ok(Json(admin_get_tenant_detail(&state.db, tenant_id).await?))
}

#[utoipa::path(
    put,
    path = "/api/v1/admin/tenants/{tenant_id}/verification",
    request_body = UpdateTenantVerificationRequest,
    responses((status = 200, body = AdminTenantDto))
)]
async fn handle_admin_verify_tenant(
    State(state): State<AppState>,
    PlatformAdminUser(ctx): PlatformAdminUser,
    Path(tenant_id): Path<Uuid>,
    Json(req): Json<UpdateTenantVerificationRequest>,
) -> AppResult<Json<AdminTenantDto>> {
    Ok(Json(
        admin_update_tenant_verification(&state.db, ctx.user_id, tenant_id, req).await?,
    ))
}

#[utoipa::path(
    put,
    path = "/api/v1/admin/tenants/{tenant_id}/status",
    request_body = UpdateTenantStatusRequest,
    responses((status = 200, body = AdminTenantDto))
)]
async fn handle_admin_tenant_status(
    State(state): State<AppState>,
    PlatformAdminUser(_ctx): PlatformAdminUser,
    Path(tenant_id): Path<Uuid>,
    Json(req): Json<UpdateTenantStatusRequest>,
) -> AppResult<Json<AdminTenantDto>> {
    Ok(Json(
        admin_update_tenant_status(&state.db, tenant_id, req).await?,
    ))
}

#[utoipa::path(
    delete,
    path = "/api/v1/admin/tenants/{tenant_id}",
    request_body = DeleteTenantRequest,
    responses((status = 200, body = DeleteTenantResponse))
)]
async fn handle_admin_delete_tenant(
    State(state): State<AppState>,
    PlatformAdminUser(_ctx): PlatformAdminUser,
    Path(tenant_id): Path<Uuid>,
    Json(req): Json<DeleteTenantRequest>,
) -> AppResult<Json<DeleteTenantResponse>> {
    Ok(Json(
        admin_delete_tenant(&state.db, tenant_id, req).await?,
    ))
}

#[utoipa::path(
    get,
    path = "/api/v1/admin/users",
    responses((status = 200, body = [AdminUserDto]))
)]
async fn handle_admin_list_users(
    State(state): State<AppState>,
    PlatformAdminUser(_ctx): PlatformAdminUser,
    Query(query): Query<AdminUserListQuery>,
) -> AppResult<Json<Vec<AdminUserDto>>> {
    Ok(Json(admin_list_users(&state.db, query).await?))
}

#[utoipa::path(
    put,
    path = "/api/v1/admin/users/{user_id}",
    request_body = AdminUpdateUserRequest,
    responses((status = 200, body = AdminUserDto))
)]
async fn handle_admin_update_user(
    State(state): State<AppState>,
    PlatformAdminUser(ctx): PlatformAdminUser,
    Path(user_id): Path<Uuid>,
    Json(req): Json<AdminUpdateUserRequest>,
) -> AppResult<Json<AdminUserDto>> {
    Ok(Json(
        admin_update_user(&state.db, ctx.user_id, user_id, req).await?,
    ))
}

#[utoipa::path(
    delete,
    path = "/api/v1/admin/users/{user_id}",
    responses((status = 200, body = DeleteAccountResponse))
)]
async fn handle_admin_delete_user(
    State(state): State<AppState>,
    PlatformAdminUser(ctx): PlatformAdminUser,
    Path(user_id): Path<Uuid>,
) -> AppResult<Json<DeleteAccountResponse>> {
    Ok(Json(
        admin_delete_user(&state.db, ctx.user_id, user_id).await?,
    ))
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
    get,
    path = "/api/v1/ops/payment-account",
    responses((status = 200, body = TenantPaymentAccountDto))
)]
async fn handle_get_payment_account(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
) -> AppResult<Json<TenantPaymentAccountDto>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(get_tenant_payment_account(&state.db, ctx.tenant_id).await?))
}

#[utoipa::path(
    put,
    path = "/api/v1/ops/payment-account",
    request_body = UpdateTenantPaymentAccountRequest,
    responses((status = 200, body = TenantPaymentAccountDto))
)]
async fn handle_update_payment_account(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Json(req): Json<UpdateTenantPaymentAccountRequest>,
) -> AppResult<Json<TenantPaymentAccountDto>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(
        update_tenant_payment_account(&state.db, ctx.tenant_id, req).await?,
    ))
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
    post,
    path = "/api/v1/ops/seat-layouts/preset",
    request_body = GenerateSeatLayoutPresetRequest,
    responses((status = 201, body = SeatLayoutDetailDto))
)]
async fn handle_generate_seat_layout_preset(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Json(req): Json<GenerateSeatLayoutPresetRequest>,
) -> AppResult<(StatusCode, Json<SeatLayoutDetailDto>)> {
    require_ops_staff(ctx.role)?;
    let res = generate_seat_layout_preset(&state.db, ctx.tenant_id, req).await?;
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
    put,
    path = "/api/v1/ops/seat-layouts/{layout_id}",
    request_body = UpdateSeatLayoutRequest,
    responses((status = 200, body = SeatLayoutDetailDto))
)]
async fn handle_update_seat_layout(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(layout_id): Path<Uuid>,
    Json(req): Json<UpdateSeatLayoutRequest>,
) -> AppResult<Json<SeatLayoutDetailDto>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(
        update_seat_layout(&state.db, ctx.tenant_id, layout_id, req).await?,
    ))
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
    Query(query): Query<BusListQuery>,
) -> AppResult<Json<Vec<BusDto>>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(
        list_buses(&state.db, ctx.tenant_id, query.status, query.bus_class).await?,
    ))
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
    put,
    path = "/api/v1/ops/routes/{route_id}/buses",
    request_body = SetRouteBusesRequest,
    responses((status = 200, body = [RouteBusAssignmentDto]))
)]
async fn handle_set_route_buses(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(route_id): Path<Uuid>,
    Json(req): Json<SetRouteBusesRequest>,
) -> AppResult<Json<Vec<RouteBusAssignmentDto>>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(
        set_route_buses(&state.db, ctx.tenant_id, route_id, req).await?,
    ))
}

#[utoipa::path(
    get,
    path = "/api/v1/ops/routes/{route_id}/buses",
    responses((status = 200, body = [RouteBusAssignmentDto]))
)]
async fn handle_list_route_buses(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(route_id): Path<Uuid>,
) -> AppResult<Json<Vec<RouteBusAssignmentDto>>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(
        list_route_buses(&state.db, ctx.tenant_id, route_id).await?,
    ))
}

#[utoipa::path(
    delete,
    path = "/api/v1/ops/routes/{route_id}/buses/{bus_id}",
    responses((status = 204, description = "Route bus assignment removed"))
)]
async fn handle_remove_route_bus(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path((route_id, bus_id)): Path<(Uuid, Uuid)>,
) -> AppResult<StatusCode> {
    require_ops_staff(ctx.role)?;
    remove_route_bus(&state.db, ctx.tenant_id, route_id, bus_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get,
    path = "/api/v1/ops/routes/{route_id}/eligible-buses",
    responses((status = 200, body = [EligibleBusDto]))
)]
async fn handle_eligible_route_buses(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(route_id): Path<Uuid>,
    Query(query): Query<EligibleBusesQuery>,
) -> AppResult<Json<Vec<EligibleBusDto>>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(
        list_eligible_buses_for_route(
            &state.db,
            ctx.tenant_id,
            route_id,
            query.bus_class,
            query.departure_at,
            query.assigned_only.unwrap_or(false),
        )
        .await?,
    ))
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
    put,
    path = "/api/v1/ops/trips/{trip_id}/bus",
    request_body = AssignTripBusRequest,
    responses((status = 200, body = AssignTripBusResponse))
)]
async fn handle_assign_trip_bus(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(trip_id): Path<Uuid>,
    Json(req): Json<AssignTripBusRequest>,
) -> AppResult<Json<AssignTripBusResponse>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(
        assign_trip_bus(&state.db, ctx.tenant_id, trip_id, req).await?,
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
    put,
    path = "/api/v1/ops/schedules/{schedule_id}",
    request_body = UpdateScheduleRequest,
    responses((status = 200, body = ScheduleDto))
)]
async fn handle_update_schedule(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(schedule_id): Path<Uuid>,
    Json(req): Json<UpdateScheduleRequest>,
) -> AppResult<Json<ScheduleDto>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(
        update_schedule(&state.db, ctx.tenant_id, schedule_id, req).await?,
    ))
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
    path = "/api/v1/ops/ticket-templates",
    request_body = UpsertTicketTemplateRequest,
    responses((status = 201, body = TicketTemplateDto))
)]
async fn handle_create_ticket_template(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Json(req): Json<UpsertTicketTemplateRequest>,
) -> AppResult<(StatusCode, Json<TicketTemplateDto>)> {
    require_ops_staff(ctx.role)?;
    let res = create_ticket_template(&state.db, ctx.tenant_id, req).await?;
    Ok((StatusCode::CREATED, Json(res)))
}

#[utoipa::path(
    get,
    path = "/api/v1/ops/ticket-templates",
    responses((status = 200, body = [TicketTemplateDto]))
)]
async fn handle_list_ticket_templates(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
) -> AppResult<Json<Vec<TicketTemplateDto>>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(
        list_ticket_templates(&state.db, ctx.tenant_id).await?,
    ))
}

#[utoipa::path(
    get,
    path = "/api/v1/ops/ticket-templates/{template_id}",
    responses((status = 200, body = TicketTemplateDto))
)]
async fn handle_get_ticket_template(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(template_id): Path<Uuid>,
) -> AppResult<Json<TicketTemplateDto>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(
        get_ticket_template(&state.db, ctx.tenant_id, template_id).await?,
    ))
}

#[utoipa::path(
    put,
    path = "/api/v1/ops/ticket-templates/{template_id}",
    request_body = UpsertTicketTemplateRequest,
    responses((status = 200, body = TicketTemplateDto))
)]
async fn handle_update_ticket_template(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(template_id): Path<Uuid>,
    Json(req): Json<UpsertTicketTemplateRequest>,
) -> AppResult<Json<TicketTemplateDto>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(
        update_ticket_template(&state.db, ctx.tenant_id, template_id, req).await?,
    ))
}

#[utoipa::path(
    delete,
    path = "/api/v1/ops/ticket-templates/{template_id}",
    responses((status = 204, description = "Ticket template deleted"))
)]
async fn handle_delete_ticket_template(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(template_id): Path<Uuid>,
) -> AppResult<StatusCode> {
    require_ops_staff(ctx.role)?;
    delete_ticket_template(&state.db, ctx.tenant_id, template_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/api/v1/ops/ticket-templates/{template_id}/preview",
    request_body = PreviewTicketTemplateRequest,
    responses((status = 200, body = RenderedTicketDto))
)]
async fn handle_preview_ticket_template(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(template_id): Path<Uuid>,
    Json(req): Json<PreviewTicketTemplateRequest>,
) -> AppResult<Json<RenderedTicketDto>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(
        preview_ticket_template(&state.db, ctx.tenant_id, template_id, req).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/v1/ops/ticket-types",
    request_body = UpsertTicketTypeRequest,
    responses((status = 201, body = TicketTypeDto))
)]
async fn handle_create_ticket_type(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Json(req): Json<UpsertTicketTypeRequest>,
) -> AppResult<(StatusCode, Json<TicketTypeDto>)> {
    require_ops_staff(ctx.role)?;
    let res = create_ticket_type(&state.db, ctx.tenant_id, req).await?;
    Ok((StatusCode::CREATED, Json(res)))
}

#[utoipa::path(
    get,
    path = "/api/v1/ops/ticket-types",
    responses((status = 200, body = [TicketTypeDto]))
)]
async fn handle_list_ticket_types(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
) -> AppResult<Json<Vec<TicketTypeDto>>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(list_ticket_types(&state.db, ctx.tenant_id).await?))
}

#[utoipa::path(
    put,
    path = "/api/v1/ops/ticket-types/{type_id}",
    request_body = UpsertTicketTypeRequest,
    responses((status = 200, body = TicketTypeDto))
)]
async fn handle_update_ticket_type(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(type_id): Path<Uuid>,
    Json(req): Json<UpsertTicketTypeRequest>,
) -> AppResult<Json<TicketTypeDto>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(
        update_ticket_type(&state.db, ctx.tenant_id, type_id, req).await?,
    ))
}

#[utoipa::path(
    delete,
    path = "/api/v1/ops/ticket-types/{type_id}",
    responses((status = 204, description = "Ticket type deleted"))
)]
async fn handle_delete_ticket_type(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(type_id): Path<Uuid>,
) -> AppResult<StatusCode> {
    require_ops_staff(ctx.role)?;
    delete_ticket_type(&state.db, ctx.tenant_id, type_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get,
    path = "/api/v1/ops/bookings",
    responses((status = 200, body = [OpsBookingSummaryDto]))
)]
async fn handle_list_ops_bookings(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Query(query): Query<OpsBookingsQuery>,
) -> AppResult<Json<Vec<OpsBookingSummaryDto>>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(
        list_ops_bookings(&state.db, ctx.tenant_id, query.trip_id, query.pnr, query.status)
            .await?,
    ))
}

#[utoipa::path(
    get,
    path = "/api/v1/ops/bookings/{booking_id}",
    responses((status = 200, body = OpsBookingDetailDto))
)]
async fn handle_get_ops_booking(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(booking_id): Path<Uuid>,
) -> AppResult<Json<OpsBookingDetailDto>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(
        get_ops_booking_detail(&state.db, ctx.tenant_id, booking_id).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/v1/ops/bookings/{booking_id}/cancel",
    responses((status = 200, body = OpsBookingDetailDto))
)]
async fn handle_cancel_ops_booking(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(booking_id): Path<Uuid>,
) -> AppResult<Json<OpsBookingDetailDto>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(
        cancel_ops_booking(&state.db, ctx.tenant_id, booking_id).await?,
    ))
}

#[utoipa::path(
    get,
    path = "/api/v1/ops/tickets",
    responses((status = 200, body = [OpsTicketSummaryDto]))
)]
async fn handle_list_ops_tickets(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Query(query): Query<OpsTicketsQuery>,
) -> AppResult<Json<Vec<OpsTicketSummaryDto>>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(
        list_ops_tickets(
            &state.db,
            ctx.tenant_id,
            query.trip_id,
            query.pnr,
            query.boarding_status,
        )
        .await?,
    ))
}

#[utoipa::path(
    put,
    path = "/api/v1/ops/tickets/{ticket_id}",
    request_body = UpdateOpsTicketRequest,
    responses((status = 200, body = OpsTicketSummaryDto))
)]
async fn handle_update_ops_ticket(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(ticket_id): Path<Uuid>,
    Json(req): Json<UpdateOpsTicketRequest>,
) -> AppResult<Json<OpsTicketSummaryDto>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(
        update_ops_ticket(&state.db, ctx.tenant_id, ticket_id, req).await?,
    ))
}

#[utoipa::path(
    get,
    path = "/api/v1/ops/tickets/{ticket_id}/render",
    responses((status = 200, body = RenderedTicketDto))
)]
async fn handle_render_ops_ticket(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(ticket_id): Path<Uuid>,
    Query(query): Query<RenderTicketQuery>,
) -> AppResult<Json<RenderedTicketDto>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(
        render_ops_ticket(&state.db, ctx.tenant_id, ticket_id, query.template_id).await?,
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
    path = "/api/v1/ops/promo-codes",
    request_body = UpsertPromoCodeRequest,
    responses((status = 201, body = PromoCodeDto))
)]
async fn handle_create_promo_code(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Json(req): Json<UpsertPromoCodeRequest>,
) -> AppResult<(StatusCode, Json<PromoCodeDto>)> {
    require_ops_staff(ctx.role)?;
    let res = create_promo_code(&state.db, ctx.tenant_id, req).await?;
    Ok((StatusCode::CREATED, Json(res)))
}

#[utoipa::path(
    get,
    path = "/api/v1/ops/promo-codes",
    responses((status = 200, body = [PromoCodeDto]))
)]
async fn handle_list_promo_codes(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
) -> AppResult<Json<Vec<PromoCodeDto>>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(list_promo_codes(&state.db, ctx.tenant_id).await?))
}

#[utoipa::path(
    put,
    path = "/api/v1/ops/promo-codes/{promo_id}",
    request_body = UpsertPromoCodeRequest,
    responses((status = 200, body = PromoCodeDto))
)]
async fn handle_update_promo_code(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(promo_id): Path<Uuid>,
    Json(req): Json<UpsertPromoCodeRequest>,
) -> AppResult<Json<PromoCodeDto>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(
        update_promo_code(&state.db, ctx.tenant_id, promo_id, req).await?,
    ))
}

#[utoipa::path(
    delete,
    path = "/api/v1/ops/promo-codes/{promo_id}",
    responses((status = 204))
)]
async fn handle_delete_promo_code(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(promo_id): Path<Uuid>,
) -> AppResult<StatusCode> {
    require_ops_staff(ctx.role)?;
    delete_promo_code(&state.db, ctx.tenant_id, promo_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get,
    path = "/api/v1/crew/trips/assigned",
    responses((status = 200, body = [AssignedCrewTripDto]))
)]
async fn handle_crew_assigned_trips(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Query(query): Query<CrewAssignedTripsQuery>,
) -> AppResult<Json<Vec<AssignedCrewTripDto>>> {
    require_crew(ctx.role)?;
    Ok(Json(
        list_assigned_trips(
            &state.db,
            ctx.tenant_id,
            ctx.user_id,
            ctx.role,
            query.status,
            query.include_all.unwrap_or(false),
        )
        .await?,
    ))
}

#[utoipa::path(
    get,
    path = "/api/v1/crew/trips/{trip_id}",
    responses((status = 200, body = CrewTripDetailDto))
)]
async fn handle_crew_trip_detail(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(trip_id): Path<Uuid>,
) -> AppResult<Json<CrewTripDetailDto>> {
    require_crew(ctx.role)?;
    Ok(Json(
        get_crew_trip_detail(&state.db, ctx.tenant_id, ctx.user_id, ctx.role, trip_id).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/v1/crew/trips/{trip_id}/inspection",
    request_body = SubmitInspectionRequest,
    responses((status = 201, body = CrewInspectionDto))
)]
async fn handle_crew_submit_inspection(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(trip_id): Path<Uuid>,
    Json(req): Json<SubmitInspectionRequest>,
) -> AppResult<(StatusCode, Json<CrewInspectionDto>)> {
    require_crew(ctx.role)?;
    let res = submit_inspection(
        &state.db,
        ctx.tenant_id,
        ctx.user_id,
        ctx.role,
        trip_id,
        req,
    )
    .await?;
    Ok((StatusCode::CREATED, Json(res)))
}

#[utoipa::path(
    get,
    path = "/api/v1/crew/trips/{trip_id}/inspections",
    responses((status = 200, body = [CrewInspectionDto]))
)]
async fn handle_crew_list_inspections(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(trip_id): Path<Uuid>,
) -> AppResult<Json<Vec<CrewInspectionDto>>> {
    require_crew(ctx.role)?;
    Ok(Json(
        list_trip_inspections(&state.db, ctx.tenant_id, ctx.user_id, ctx.role, trip_id).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/v1/crew/trips/{trip_id}/shift",
    request_body = RecordShiftRequest,
    responses((status = 201, body = CrewShiftLogDto))
)]
async fn handle_crew_record_shift(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(trip_id): Path<Uuid>,
    Json(req): Json<RecordShiftRequest>,
) -> AppResult<(StatusCode, Json<CrewShiftLogDto>)> {
    require_crew(ctx.role)?;
    let res = record_shift_event(
        &state.db,
        ctx.tenant_id,
        ctx.user_id,
        ctx.role,
        trip_id,
        req,
    )
    .await?;
    Ok((StatusCode::CREATED, Json(res)))
}

#[utoipa::path(
    get,
    path = "/api/v1/crew/trips/{trip_id}/shifts",
    responses((status = 200, body = [CrewShiftLogDto]))
)]
async fn handle_crew_list_shifts(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(trip_id): Path<Uuid>,
) -> AppResult<Json<Vec<CrewShiftLogDto>>> {
    require_crew(ctx.role)?;
    Ok(Json(
        list_shift_logs(&state.db, ctx.tenant_id, ctx.user_id, ctx.role, trip_id).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/v1/crew/trips/{trip_id}/stops/{stop_sequence}/status",
    request_body = UpdateCrewStopStatusRequest,
    responses((status = 200, body = CrewStopStatusResponse))
)]
async fn handle_crew_update_stop_status(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path((trip_id, stop_sequence)): Path<(Uuid, i32)>,
    Json(req): Json<UpdateCrewStopStatusRequest>,
) -> AppResult<Json<CrewStopStatusResponse>> {
    require_crew(ctx.role)?;
    Ok(Json(
        update_trip_stop_status(
            &state.db,
            ctx.tenant_id,
            ctx.user_id,
            ctx.role,
            trip_id,
            stop_sequence,
            req,
        )
        .await?,
    ))
}

#[utoipa::path(
    get,
    path = "/api/v1/crew/trips/{trip_id}/headcount",
    responses((status = 200, body = [StopHeadcountDto]))
)]
async fn handle_crew_trip_headcounts(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(trip_id): Path<Uuid>,
) -> AppResult<Json<Vec<StopHeadcountDto>>> {
    require_crew(ctx.role)?;
    Ok(Json(
        get_trip_headcounts(&state.db, ctx.tenant_id, ctx.user_id, ctx.role, trip_id).await?,
    ))
}

#[utoipa::path(
    get,
    path = "/api/v1/crew/trips/{trip_id}/passengers",
    responses((status = 200, body = [CrewPassengerItemDto]))
)]
async fn handle_crew_search_passengers(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(trip_id): Path<Uuid>,
    Query(query): Query<CrewPassengersQuery>,
) -> AppResult<Json<Vec<CrewPassengerItemDto>>> {
    require_crew(ctx.role)?;
    Ok(Json(
        search_trip_passengers(
            &state.db,
            ctx.tenant_id,
            ctx.user_id,
            ctx.role,
            trip_id,
            query.q,
        )
        .await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/v1/crew/tickets/{ticket_id}/boarding",
    request_body = UpdatePassengerBoardingRequest,
    responses((status = 200, body = UpdatePassengerBoardingResponse))
)]
async fn handle_crew_update_passenger_boarding(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(ticket_id): Path<Uuid>,
    Json(req): Json<UpdatePassengerBoardingRequest>,
) -> AppResult<Json<UpdatePassengerBoardingResponse>> {
    require_crew(ctx.role)?;
    Ok(Json(
        update_passenger_boarding(
            &state.db,
            ctx.tenant_id,
            ctx.user_id,
            ctx.role,
            ticket_id,
            req,
        )
        .await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/v1/crew/trips/{trip_id}/incidents",
    request_body = ReportIncidentRequest,
    responses((status = 201, body = TripIncidentDto))
)]
async fn handle_crew_report_incident(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(trip_id): Path<Uuid>,
    Json(req): Json<ReportIncidentRequest>,
) -> AppResult<(StatusCode, Json<TripIncidentDto>)> {
    require_crew(ctx.role)?;
    let res = report_trip_incident(
        &state.db,
        &state.incident_tx,
        ctx.tenant_id,
        ctx.user_id,
        ctx.role,
        trip_id,
        req,
    )
    .await?;
    Ok((StatusCode::CREATED, Json(res)))
}

#[utoipa::path(
    get,
    path = "/api/v1/crew/trips/{trip_id}/incidents",
    responses((status = 200, body = [TripIncidentDto]))
)]
async fn handle_crew_list_trip_incidents(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(trip_id): Path<Uuid>,
) -> AppResult<Json<Vec<TripIncidentDto>>> {
    require_crew(ctx.role)?;
    Ok(Json(
        list_trip_incidents(&state.db, ctx.tenant_id, ctx.user_id, ctx.role, trip_id).await?,
    ))
}

#[utoipa::path(
    get,
    path = "/api/v1/ops/incidents",
    responses((status = 200, body = [TripIncidentDto]))
)]
async fn handle_ops_list_incidents(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Query(query): Query<IncidentsQuery>,
) -> AppResult<Json<Vec<TripIncidentDto>>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(
        list_tenant_incidents(&state.db, ctx.tenant_id, query.status).await?,
    ))
}

#[utoipa::path(
    put,
    path = "/api/v1/ops/incidents/{incident_id}/status",
    request_body = UpdateIncidentStatusRequest,
    responses((status = 200, body = TripIncidentDto))
)]
async fn handle_ops_update_incident_status(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(incident_id): Path<Uuid>,
    Json(req): Json<UpdateIncidentStatusRequest>,
) -> AppResult<Json<TripIncidentDto>> {
    require_ops_staff(ctx.role)?;
    Ok(Json(
        update_incident_status(
            &state.db,
            &state.incident_tx,
            ctx.tenant_id,
            ctx.user_id,
            incident_id,
            req,
        )
        .await?,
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
    verify_crew_trip_access(&state.db, ctx.tenant_id, req.trip_id, ctx.user_id, ctx.role).await?;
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
    verify_crew_trip_access(&state.db, ctx.tenant_id, trip_id, ctx.user_id, ctx.role).await?;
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
    let mut checked_trips = std::collections::HashSet::new();
    for scan in &scans {
        if checked_trips.insert(scan.trip_id) {
            verify_crew_trip_access(
                &state.db,
                ctx.tenant_id,
                scan.trip_id,
                ctx.user_id,
                ctx.role,
            )
            .await?;
        }
    }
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
    verify_crew_trip_access(&state.db, ctx.tenant_id, trip_id, ctx.user_id, ctx.role).await?;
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
    post,
    path = "/api/v1/crew/trips/{trip_id}/telemetry/batch",
    request_body = Vec<TelemetryPingRequest>,
    responses((status = 200, body = TelemetryBatchResponse))
)]
async fn handle_telemetry_batch(
    State(mut state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(trip_id): Path<Uuid>,
    Json(pings): Json<Vec<TelemetryPingRequest>>,
) -> AppResult<Json<TelemetryBatchResponse>> {
    require_crew(ctx.role)?;
    verify_crew_trip_access(&state.db, ctx.tenant_id, trip_id, ctx.user_id, ctx.role).await?;
    let res = ingest_telemetry_batch(
        TelemetryDeps {
            pool: &state.db,
            redis: &mut state.redis,
            http: &state.http,
            google_routes_api_key: &state.google_routes_api_key,
            live_tx: &state.live_tx,
        },
        ctx.tenant_id,
        trip_id,
        pings,
    )
    .await?;
    Ok(Json(res))
}

#[utoipa::path(
    get,
    path = "/api/v1/public/destinations",
    responses((status = 200, body = [DestinationCityDto]))
)]
async fn handle_public_destinations(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<PublicDestinationsQuery>,
) -> AppResult<Json<Vec<DestinationCityDto>>> {
    let tenant_id = optional_public_tenant_id(&headers, query.tenant_id);
    Ok(Json(
        list_public_destinations(&state.db, tenant_id, query.from_city, query.q).await?,
    ))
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
    if let Some(tenant_id) = optional_public_tenant_id(&headers, query.tenant_id) {
        return Ok(Json(list_stops(&state.db, tenant_id, query.city).await?));
    }
    let tenant_ids = list_active_tenant_ids(&state.db).await?;
    let mut all = Vec::new();
    for tid in tenant_ids {
        let mut items = list_stops(&state.db, tid, query.city.clone()).await?;
        all.append(&mut items);
    }
    Ok(Json(all))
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
    if let Some(tenant_id) = optional_public_tenant_id(&headers, query.tenant_id) {
        return Ok(Json(list_routes(&state.db, tenant_id).await?));
    }
    let tenant_ids = list_active_tenant_ids(&state.db).await?;
    let mut all = Vec::new();
    for tid in tenant_ids {
        let mut items = list_routes(&state.db, tid).await?;
        all.append(&mut items);
    }
    Ok(Json(all))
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
    let tenant_id = optional_public_tenant_id(&headers, query.tenant_id);
    let amenities = query.amenities.map(|raw| {
        raw.split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    });
    let results = search_trips_across_operators(
        &state.db,
        tenant_id,
        SearchTripsParams {
            from_city: query.from_city,
            to_city: query.to_city,
            date: query.date,
            bus_class: query.bus_class,
            amenities,
            min_seats: query.min_seats,
            max_fare_minor: query.max_fare_minor,
            sort_by: query.sort_by,
        },
    )
    .await?;
    Ok(Json(results))
}

#[utoipa::path(
    get,
    path = "/api/v1/public/trips/{trip_id}",
    responses((status = 200, body = PublicTripDetailDto))
)]
async fn handle_public_trip_detail(
    State(state): State<AppState>,
    Path(trip_id): Path<Uuid>,
) -> AppResult<Json<PublicTripDetailDto>> {
    Ok(Json(get_public_trip_detail(&state.db, trip_id).await?))
}

#[utoipa::path(
    get,
    path = "/api/v1/public/trips/{trip_id}/reviews",
    responses((status = 200, body = TripReviewsSummaryDto))
)]
async fn handle_public_trip_reviews(
    State(state): State<AppState>,
    Path(trip_id): Path<Uuid>,
) -> AppResult<Json<TripReviewsSummaryDto>> {
    Ok(Json(get_public_trip_reviews(&state.db, trip_id).await?))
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
    let tenant_id = match optional_public_tenant_id(&headers, query.tenant_id) {
        Some(id) => id,
        None => resolve_public_trip_tenant(&state.db, trip_id).await?,
    };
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
    get,
    path = "/api/v1/public/trips/{trip_id}/seat-layout",
    responses((status = 200, body = TripSeatGridResponse))
)]
async fn handle_trip_seat_layout_grid(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(trip_id): Path<Uuid>,
    Query(query): Query<SeatMapQuery>,
) -> AppResult<Json<TripSeatGridResponse>> {
    let tenant_id = match optional_public_tenant_id(&headers, query.tenant_id) {
        Some(id) => id,
        None => resolve_public_trip_tenant(&state.db, trip_id).await?,
    };
    let grid = get_trip_seat_layout_grid(
        &state.db,
        tenant_id,
        trip_id,
        query.from_stop_seq,
        query.to_stop_seq,
    )
    .await?;
    Ok(Json(grid))
}

#[utoipa::path(
    post,
    path = "/api/v1/public/bookings/quote",
    request_body = QuoteBookingRequest,
    responses((status = 200, body = QuoteBookingResponse))
)]
async fn handle_public_quote_booking(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<QuoteBookingRequest>,
) -> AppResult<Json<QuoteBookingResponse>> {
    let tenant_id = optional_public_tenant_id(&headers, None);
    Ok(Json(quote_booking(&state.db, tenant_id, req).await?))
}

#[utoipa::path(
    get,
    path = "/api/v1/public/share/{share_token}",
    responses((status = 200, body = PublicSharedTripResponse))
)]
async fn handle_public_share_trip(
    State(mut state): State<AppState>,
    Path(share_token): Path<String>,
) -> AppResult<Json<PublicSharedTripResponse>> {
    let trip = get_shared_trip_view(&state.db, &share_token).await?;
    let live_snapshot = get_live_trip_snapshot(&mut state.redis, trip.trip_id).await?;
    Ok(Json(PublicSharedTripResponse {
        trip,
        live_snapshot,
    }))
}

#[utoipa::path(
    post,
    path = "/api/v1/passenger/bookings/lock",
    request_body = LockSeatsRequest,
    responses((status = 201, body = LockSeatsResponse))
)]
async fn handle_lock_seats(
    State(state): State<AppState>,
    headers: HeaderMap,
    AccountUser(ctx): AccountUser,
    Json(req): Json<LockSeatsRequest>,
) -> AppResult<(StatusCode, Json<LockSeatsResponse>)> {
    let resolved_trip_tenant = resolve_public_trip_tenant(&state.db, req.trip_id).await?;
    if let Some(explicit) = optional_public_tenant_id(&headers, ctx.tenant_id) {
        if explicit != resolved_trip_tenant {
            return Err(AppError::Forbidden(
                "Trip does not belong to the specified operator".to_string(),
            ));
        }
    }
    let res = lock_seats(&state.db, resolved_trip_tenant, Some(ctx.user_id), req).await?;
    Ok((StatusCode::CREATED, Json(res)))
}

#[utoipa::path(
    post,
    path = "/api/v1/passenger/bookings/{booking_id}/checkout",
    request_body = CheckoutBookingRequest,
    responses((status = 200, body = CheckoutBookingResponse))
)]
async fn handle_checkout_booking(
    State(state): State<AppState>,
    AccountUser(ctx): AccountUser,
    Path(booking_id): Path<Uuid>,
    Json(req): Json<CheckoutBookingRequest>,
) -> AppResult<Json<CheckoutBookingResponse>> {
    Ok(Json(
        checkout_booking(&state.db, ctx.user_id, booking_id, req).await?,
    ))
}

#[utoipa::path(
    get,
    path = "/api/v1/passenger/bookings",
    responses((status = 200, body = [PassengerBookingSummaryDto]))
)]
async fn handle_list_passenger_bookings(
    State(state): State<AppState>,
    AccountUser(ctx): AccountUser,
    Query(query): Query<PassengerBookingsQuery>,
) -> AppResult<Json<Vec<PassengerBookingSummaryDto>>> {
    Ok(Json(
        list_passenger_bookings(&state.db, ctx.user_id, query.status, query.upcoming_only).await?,
    ))
}

#[utoipa::path(
    get,
    path = "/api/v1/passenger/bookings/{booking_id}",
    responses((status = 200, body = PassengerBookingDetailDto))
)]
async fn handle_get_passenger_booking(
    State(state): State<AppState>,
    AccountUser(ctx): AccountUser,
    Path(booking_id): Path<Uuid>,
) -> AppResult<Json<PassengerBookingDetailDto>> {
    Ok(Json(
        get_passenger_booking_detail(&state.db, ctx.user_id, booking_id).await?,
    ))
}

#[utoipa::path(
    get,
    path = "/api/v1/passenger/tickets/{ticket_id}/render",
    responses((status = 200, body = RenderedTicketDto))
)]
async fn handle_render_passenger_ticket(
    State(state): State<AppState>,
    AccountUser(ctx): AccountUser,
    Path(ticket_id): Path<Uuid>,
    Query(query): Query<RenderTicketQuery>,
) -> AppResult<Json<RenderedTicketDto>> {
    let (tenant_id, _booking_id) =
        resolve_passenger_ticket_tenant(&state.db, ticket_id, ctx.user_id).await?;
    Ok(Json(
        render_ops_ticket(&state.db, tenant_id, ticket_id, query.template_id).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/v1/passenger/bookings/{booking_id}/share",
    responses((status = 200, body = ShareTripResponse))
)]
async fn handle_create_share_link(
    State(state): State<AppState>,
    AccountUser(ctx): AccountUser,
    Path(booking_id): Path<Uuid>,
) -> AppResult<Json<ShareTripResponse>> {
    Ok(Json(
        create_or_get_share_link(&state.db, ctx.user_id, booking_id).await?,
    ))
}

#[utoipa::path(
    delete,
    path = "/api/v1/passenger/bookings/{booking_id}/share",
    responses((status = 200, body = ShareTripResponse))
)]
async fn handle_revoke_share_link(
    State(state): State<AppState>,
    AccountUser(ctx): AccountUser,
    Path(booking_id): Path<Uuid>,
) -> AppResult<Json<ShareTripResponse>> {
    Ok(Json(
        revoke_share_link(&state.db, ctx.user_id, booking_id).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/v1/passenger/bookings/{booking_id}/cancel",
    request_body = PassengerCancelRequest,
    responses((status = 200, body = PassengerCancelResponse))
)]
async fn handle_cancel_passenger_booking(
    State(state): State<AppState>,
    AccountUser(ctx): AccountUser,
    Path(booking_id): Path<Uuid>,
    Json(req): Json<PassengerCancelRequest>,
) -> AppResult<Json<PassengerCancelResponse>> {
    Ok(Json(
        cancel_passenger_booking(&state.db, ctx.user_id, booking_id, req).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/v1/passenger/bookings/{booking_id}/reschedule",
    request_body = RescheduleBookingRequest,
    responses((status = 200, body = RescheduleBookingResponse))
)]
async fn handle_reschedule_passenger_booking(
    State(state): State<AppState>,
    AccountUser(ctx): AccountUser,
    Path(booking_id): Path<Uuid>,
    Json(req): Json<RescheduleBookingRequest>,
) -> AppResult<Json<RescheduleBookingResponse>> {
    Ok(Json(
        reschedule_passenger_booking(&state.db, ctx.user_id, booking_id, req).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/v1/passenger/bookings/{booking_id}/review",
    request_body = SubmitTripReviewRequest,
    responses((status = 201, body = TripReviewDto))
)]
async fn handle_submit_trip_review(
    State(state): State<AppState>,
    AccountUser(ctx): AccountUser,
    Path(booking_id): Path<Uuid>,
    Json(req): Json<SubmitTripReviewRequest>,
) -> AppResult<(StatusCode, Json<TripReviewDto>)> {
    let res = submit_trip_review(&state.db, ctx.user_id, booking_id, req).await?;
    Ok((StatusCode::CREATED, Json(res)))
}

#[utoipa::path(
    get,
    path = "/api/v1/passenger/reviews",
    responses((status = 200, body = [TripReviewDto]))
)]
async fn handle_list_passenger_reviews(
    State(state): State<AppState>,
    AccountUser(ctx): AccountUser,
) -> AppResult<Json<Vec<TripReviewDto>>> {
    Ok(Json(list_passenger_reviews(&state.db, ctx.user_id).await?))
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

async fn handle_ws_ops_incidents(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    ws: WebSocketUpgrade,
) -> AppResult<impl IntoResponse> {
    require_ops_staff(ctx.role)?;
    let tenant_id = ctx.tenant_id;
    Ok(ws.on_upgrade(move |mut socket| async move {
        let mut rx = state.incident_tx.subscribe();
        loop {
            tokio::select! {
                recv = rx.recv() => {
                    match recv {
                        Ok(incident) => {
                            if incident.tenant_id == tenant_id {
                                if let Ok(payload) = serde_json::to_string(&incident) {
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
    }))
}

async fn handle_ws_crew_telemetry(
    State(state): State<AppState>,
    AuthUser(ctx): AuthUser,
    Path(trip_id): Path<Uuid>,
    ws: WebSocketUpgrade,
) -> AppResult<impl IntoResponse> {
    require_crew(ctx.role)?;
    verify_crew_trip_access(&state.db, ctx.tenant_id, trip_id, ctx.user_id, ctx.role).await?;
    let tenant_id = ctx.tenant_id;
    Ok(ws.on_upgrade(move |mut socket| async move {
        let mut redis = state.redis.clone();
        while let Some(msg) = socket.recv().await {
            match msg {
                Ok(Message::Text(text)) => {
                    match serde_json::from_str::<TelemetryPingRequest>(&text) {
                        Ok(ping) => {
                            let res = ingest_telemetry_ping(
                                TelemetryDeps {
                                    pool: &state.db,
                                    redis: &mut redis,
                                    http: &state.http,
                                    google_routes_api_key: &state.google_routes_api_key,
                                    live_tx: &state.live_tx,
                                },
                                tenant_id,
                                trip_id,
                                ping,
                            )
                            .await;
                            let reply = match res {
                                Ok(snap) => serde_json::to_string(&snap).unwrap_or_default(),
                                Err(err) => serde_json::json!({ "error": err.to_string() }).to_string(),
                            };
                            if socket.send(Message::Text(reply.into())).await.is_err() {
                                break;
                            }
                        }
                        Err(err) => {
                            let reply = serde_json::json!({
                                "error": format!("Invalid telemetry ping payload: {err}")
                            })
                            .to_string();
                            if socket.send(Message::Text(reply.into())).await.is_err() {
                                break;
                            }
                        }
                    }
                }
                Ok(Message::Close(_)) | Err(_) => break,
                Ok(_) => {}
            }
        }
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
        handle_register,
        handle_login,
        handle_refresh_token,
        handle_logout,
        handle_get_me,
        handle_update_me,
        handle_delete_me,
        handle_request_email_verify,
        handle_confirm_email_verify,
        handle_request_phone_verify,
        handle_confirm_phone_verify,
        handle_forgot_password,
        handle_reset_password,
        handle_change_password,
        handle_admin_overview,
        handle_admin_list_tenants,
        handle_admin_get_tenant,
        handle_admin_verify_tenant,
        handle_admin_tenant_status,
        handle_admin_delete_tenant,
        handle_admin_list_users,
        handle_admin_update_user,
        handle_admin_delete_user,
        handle_get_config,
        handle_update_config,
        handle_get_payment_account,
        handle_update_payment_account,
        handle_create_seat_layout,
        handle_generate_seat_layout_preset,
        handle_list_seat_layouts,
        handle_get_seat_layout,
        handle_update_seat_layout,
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
        handle_set_route_buses,
        handle_list_route_buses,
        handle_remove_route_bus,
        handle_eligible_route_buses,
        handle_create_trip,
        handle_list_trips,
        handle_update_trip_status,
        handle_assign_trip_crew,
        handle_assign_trip_bus,
        handle_block_trip_seats,
        handle_unblock_trip_seats,
        handle_ops_trip_manifest,
        handle_create_staff,
        handle_list_staff,
        handle_update_staff,
        handle_create_schedule,
        handle_list_schedules,
        handle_update_schedule,
        handle_delete_schedule,
        handle_generate_trips,
        handle_create_ticket_template,
        handle_list_ticket_templates,
        handle_get_ticket_template,
        handle_update_ticket_template,
        handle_delete_ticket_template,
        handle_preview_ticket_template,
        handle_create_ticket_type,
        handle_list_ticket_types,
        handle_update_ticket_type,
        handle_delete_ticket_type,
        handle_list_ops_bookings,
        handle_get_ops_booking,
        handle_cancel_ops_booking,
        handle_list_ops_tickets,
        handle_update_ops_ticket,
        handle_render_ops_ticket,
        handle_create_pos_booking,
        handle_ops_fleet_live,
        handle_create_promo_code,
        handle_list_promo_codes,
        handle_update_promo_code,
        handle_delete_promo_code,
        handle_ops_list_incidents,
        handle_ops_update_incident_status,
        handle_crew_assigned_trips,
        handle_crew_trip_detail,
        handle_crew_submit_inspection,
        handle_crew_list_inspections,
        handle_crew_record_shift,
        handle_crew_list_shifts,
        handle_crew_update_stop_status,
        handle_crew_trip_headcounts,
        handle_crew_search_passengers,
        handle_crew_update_passenger_boarding,
        handle_crew_report_incident,
        handle_crew_list_trip_incidents,
        handle_validate_ticket,
        handle_offline_manifest,
        handle_sync_offline_scans,
        handle_live_trip_snapshot,
        handle_telemetry_ping,
        handle_telemetry_batch,
        handle_public_destinations,
        handle_public_stops,
        handle_public_routes,
        handle_public_search,
        handle_public_trip_detail,
        handle_public_trip_reviews,
        handle_trip_seats,
        handle_trip_seat_layout_grid,
        handle_public_quote_booking,
        handle_public_share_trip,
        handle_lock_seats,
        handle_checkout_booking,
        handle_list_passenger_bookings,
        handle_get_passenger_booking,
        handle_render_passenger_ticket,
        handle_create_share_link,
        handle_revoke_share_link,
        handle_cancel_passenger_booking,
        handle_reschedule_passenger_booking,
        handle_submit_trip_review,
        handle_list_passenger_reviews
    ),
    components(schemas(
        RegisterRequest,
        RegisterResponse,
        LoginRequest,
        LoginResponse,
        RefreshTokenRequest,
        LogoutRequest,
        LogoutResponse,
        UserProfileResponse,
        MembershipSummaryDto,
        UpdateProfileRequest,
        DeleteAccountRequest,
        DeleteAccountResponse,
        VerificationDispatchResponse,
        ConfirmOtpRequest,
        RequestPhoneVerifyRequest,
        ForgotPasswordRequest,
        ResetPasswordRequest,
        ChangePasswordRequest,
        StatusFlagResponse,
        PlatformOverviewDto,
        AdminTenantDto,
        AdminTenantMemberDto,
        AdminTenantDetailDto,
        UpdateTenantVerificationRequest,
        UpdateTenantStatusRequest,
        DeleteTenantRequest,
        DeleteTenantResponse,
        AdminUserDto,
        AdminUpdateUserRequest,
        OnboardTenantRequest,
        OnboardTenantResponse,
        UpdateTenantConfigRequest,
        TenantConfigDto,
        GridCellDto,
        SeatDefinitionInput,
        CreateSeatLayoutRequest,
        UpdateSeatLayoutRequest,
        GenerateSeatLayoutPresetRequest,
        SeatLayoutCreated,
        SeatLayoutSummaryDto,
        SeatDto,
        SeatLayoutDetailDto,
        CreateBusRequest,
        UpdateBusRequest,
        BusDto,
        RouteBusAssignmentInput,
        SetRouteBusesRequest,
        RouteBusAssignmentDto,
        EligibleBusDto,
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
        AssignTripBusRequest,
        AssignTripBusResponse,
        TripCreated,
        TripDto,
        SeatBlockRequest,
        SeatBlockResponse,
        CreateStaffRequest,
        UpdateStaffRequest,
        StaffMemberDto,
        CreateScheduleRequest,
        UpdateScheduleRequest,
        ScheduleDto,
        GenerateTripsRequest,
        GenerateTripsResponse,
        TicketDisplayOptions,
        CustomTicketField,
        UpsertTicketTemplateRequest,
        TicketTemplateDto,
        PreviewTicketTemplateRequest,
        UpsertTicketTypeRequest,
        TicketTypeDto,
        OpsBookingSummaryDto,
        OpsTicketSummaryDto,
        OpsBookingDetailDto,
        UpdateOpsTicketRequest,
        RenderedTicketDto,
        SeatPassengerInput,
        IssuedTicketDto,
        PosBookingRequest,
        PosBookingResponse,
        FleetBusLiveItem,
        AssignedCrewTripDto,
        CrewTripStopDto,
        StopHeadcountDto,
        SubmitInspectionRequest,
        CrewInspectionDto,
        RecordShiftRequest,
        CrewShiftLogDto,
        UpdateCrewStopStatusRequest,
        CrewStopStatusResponse,
        CrewPassengerItemDto,
        UpdatePassengerBoardingRequest,
        UpdatePassengerBoardingResponse,
        ReportIncidentRequest,
        UpdateIncidentStatusRequest,
        TripIncidentDto,
        CrewTripDetailDto,
        ValidateTicketRequest,
        ValidateTicketResponse,
        OfflineManifestResponse,
        OfflineSyncResultItem,
        TelemetryPingRequest,
        TelemetryBatchResponse,
        LiveTripSnapshot,
        TripSearchItem,
        DestinationCityDto,
        PublicTripStopDto,
        PublicTripTicketTypeDto,
        TripAddonPricingDto,
        PublicReviewItemDto,
        TripReviewsSummaryDto,
        PublicTripDetailDto,
        SeatMapItem,
        TripSeatGridResponse,
        QuoteSeatInput,
        QuoteBookingRequest,
        QuoteSeatBreakdown,
        AppliedPromoDto,
        QuoteBookingResponse,
        LockSeatsRequest,
        LockSeatsResponse,
        CheckoutBookingRequest,
        CheckoutBookingResponse,
        PassengerBookingSummaryDto,
        PassengerTicketDetailDto,
        PassengerBookingDetailDto,
        ShareTripResponse,
        SharedTripStopDto,
        SharedTripViewDto,
        PublicSharedTripResponse,
        PassengerCancelRequest,
        PassengerCancelResponse,
        RescheduleBookingRequest,
        RescheduleBookingResponse,
        SubmitTripReviewRequest,
        TripReviewDto,
        UpsertPromoCodeRequest,
        TenantPaymentAccountDto,
        UpdateTenantPaymentAccountRequest,
        PromoCodeDto,
        Role
    ))
)]
struct ApiDoc;

pub fn build_router(state: AppState) -> Router {
    let auth_routes = Router::new()
        .route("/register", post(handle_register))
        .route("/login", post(handle_login))
        .route("/refresh", post(handle_refresh_token))
        .route("/logout", post(handle_logout))
        .route(
            "/me",
            get(handle_get_me)
                .put(handle_update_me)
                .delete(handle_delete_me),
        )
        .route("/verify/email/request", post(handle_request_email_verify))
        .route("/verify/email/confirm", post(handle_confirm_email_verify))
        .route("/verify/phone/request", post(handle_request_phone_verify))
        .route("/verify/phone/confirm", post(handle_confirm_phone_verify))
        .route("/password/forgot", post(handle_forgot_password))
        .route("/password/reset", post(handle_reset_password))
        .route("/password/change", post(handle_change_password));

    let admin_routes = Router::new()
        .route("/overview", get(handle_admin_overview))
        .route("/tenants", get(handle_admin_list_tenants))
        .route(
            "/tenants/{tenant_id}",
            get(handle_admin_get_tenant).delete(handle_admin_delete_tenant),
        )
        .route(
            "/tenants/{tenant_id}/verification",
            put(handle_admin_verify_tenant),
        )
        .route(
            "/tenants/{tenant_id}/status",
            put(handle_admin_tenant_status),
        )
        .route("/users", get(handle_admin_list_users))
        .route(
            "/users/{user_id}",
            put(handle_admin_update_user).delete(handle_admin_delete_user),
        );
    let ops_routes = Router::new()
        .route("/config", get(handle_get_config).put(handle_update_config))
        .route(
            "/payment-account",
            get(handle_get_payment_account).put(handle_update_payment_account),
        )
        .route(
            "/seat-layouts",
            post(handle_create_seat_layout).get(handle_list_seat_layouts),
        )
        .route(
            "/seat-layouts/preset",
            post(handle_generate_seat_layout_preset),
        )
        .route(
            "/seat-layouts/{layout_id}",
            get(handle_get_seat_layout)
                .put(handle_update_seat_layout)
                .delete(handle_delete_seat_layout),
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
        .route(
            "/routes/{route_id}/buses",
            get(handle_list_route_buses).put(handle_set_route_buses),
        )
        .route(
            "/routes/{route_id}/buses/{bus_id}",
            delete(handle_remove_route_bus),
        )
        .route(
            "/routes/{route_id}/eligible-buses",
            get(handle_eligible_route_buses),
        )
        .route("/trips", post(handle_create_trip).get(handle_list_trips))
        .route("/trips/{trip_id}/status", put(handle_update_trip_status))
        .route("/trips/{trip_id}/crew", put(handle_assign_trip_crew))
        .route("/trips/{trip_id}/bus", put(handle_assign_trip_bus))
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
        .route(
            "/schedules/{schedule_id}",
            put(handle_update_schedule).delete(handle_delete_schedule),
        )
        .route(
            "/schedules/{schedule_id}/generate-trips",
            post(handle_generate_trips),
        )
        .route(
            "/ticket-templates",
            post(handle_create_ticket_template).get(handle_list_ticket_templates),
        )
        .route(
            "/ticket-templates/{template_id}",
            get(handle_get_ticket_template)
                .put(handle_update_ticket_template)
                .delete(handle_delete_ticket_template),
        )
        .route(
            "/ticket-templates/{template_id}/preview",
            post(handle_preview_ticket_template),
        )
        .route(
            "/ticket-types",
            post(handle_create_ticket_type).get(handle_list_ticket_types),
        )
        .route(
            "/ticket-types/{type_id}",
            put(handle_update_ticket_type).delete(handle_delete_ticket_type),
        )
        .route("/bookings", get(handle_list_ops_bookings))
        .route("/bookings/{booking_id}", get(handle_get_ops_booking))
        .route(
            "/bookings/{booking_id}/cancel",
            post(handle_cancel_ops_booking),
        )
        .route("/tickets", get(handle_list_ops_tickets))
        .route("/tickets/{ticket_id}", put(handle_update_ops_ticket))
        .route("/tickets/{ticket_id}/render", get(handle_render_ops_ticket))
        .route("/pos/bookings", post(handle_create_pos_booking))
        .route("/dispatch/fleet/live", get(handle_ops_fleet_live))
        .route(
            "/promo-codes",
            post(handle_create_promo_code).get(handle_list_promo_codes),
        )
        .route(
            "/promo-codes/{promo_id}",
            put(handle_update_promo_code).delete(handle_delete_promo_code),
        )
        .route("/incidents", get(handle_ops_list_incidents))
        .route(
            "/incidents/{incident_id}/status",
            put(handle_ops_update_incident_status),
        );

    let crew_routes = Router::new()
        .route("/trips/assigned", get(handle_crew_assigned_trips))
        .route("/trips/{trip_id}", get(handle_crew_trip_detail))
        .route(
            "/trips/{trip_id}/inspection",
            post(handle_crew_submit_inspection),
        )
        .route(
            "/trips/{trip_id}/inspections",
            get(handle_crew_list_inspections),
        )
        .route("/trips/{trip_id}/shift", post(handle_crew_record_shift))
        .route("/trips/{trip_id}/shifts", get(handle_crew_list_shifts))
        .route(
            "/trips/{trip_id}/stops/{stop_sequence}/status",
            post(handle_crew_update_stop_status),
        )
        .route(
            "/trips/{trip_id}/headcount",
            get(handle_crew_trip_headcounts),
        )
        .route(
            "/trips/{trip_id}/passengers",
            get(handle_crew_search_passengers),
        )
        .route(
            "/tickets/{ticket_id}/boarding",
            post(handle_crew_update_passenger_boarding),
        )
        .route(
            "/trips/{trip_id}/incidents",
            post(handle_crew_report_incident).get(handle_crew_list_trip_incidents),
        )
        .route("/tickets/validate", post(handle_validate_ticket))
        .route("/tickets/sync-offline", post(handle_sync_offline_scans))
        .route("/trips/{trip_id}/offline-manifest", get(handle_offline_manifest))
        .route("/trips/{trip_id}/telemetry", post(handle_telemetry_ping))
        .route(
            "/trips/{trip_id}/telemetry/batch",
            post(handle_telemetry_batch),
        );

    let public_routes = Router::new()
        .route("/tenants/onboard", post(handle_onboard_tenant))
        .route("/destinations", get(handle_public_destinations))
        .route("/stops", get(handle_public_stops))
        .route("/routes", get(handle_public_routes))
        .route("/search", get(handle_public_search))
        .route("/trips/{trip_id}", get(handle_public_trip_detail))
        .route("/trips/{trip_id}/reviews", get(handle_public_trip_reviews))
        .route("/trips/{trip_id}/seats", get(handle_trip_seats))
        .route(
            "/trips/{trip_id}/seat-layout",
            get(handle_trip_seat_layout_grid),
        )
        .route("/trips/{trip_id}/live", get(handle_live_trip_snapshot))
        .route("/bookings/quote", post(handle_public_quote_booking))
        .route("/share/{share_token}", get(handle_public_share_trip));

    let passenger_routes = Router::new()
        .route("/bookings", get(handle_list_passenger_bookings))
        .route("/bookings/lock", post(handle_lock_seats))
        .route("/bookings/{booking_id}", get(handle_get_passenger_booking))
        .route(
            "/bookings/{booking_id}/checkout",
            post(handle_checkout_booking),
        )
        .route(
            "/bookings/{booking_id}/share",
            post(handle_create_share_link).delete(handle_revoke_share_link),
        )
        .route(
            "/bookings/{booking_id}/cancel",
            post(handle_cancel_passenger_booking),
        )
        .route(
            "/bookings/{booking_id}/reschedule",
            post(handle_reschedule_passenger_booking),
        )
        .route(
            "/bookings/{booking_id}/review",
            post(handle_submit_trip_review),
        )
        .route("/tickets/{ticket_id}/render", get(handle_render_passenger_ticket))
        .route("/reviews", get(handle_list_passenger_reviews));

    Router::new()
        .route("/health", get(health_check))
        .nest("/api/v1/auth", auth_routes)
        .nest("/api/v1/admin", admin_routes)
        .nest("/api/v1/ops", ops_routes)
        .nest("/api/v1/crew", crew_routes)
        .nest("/api/v1/public", public_routes)
        .nest("/api/v1/passenger", passenger_routes)
        .route("/ws/trips/{trip_id}/track", get(handle_ws_trip_track))
        .route("/ws/ops/fleet", get(handle_ws_ops_fleet))
        .route("/ws/ops/incidents", get(handle_ws_ops_incidents))
        .route(
            "/ws/crew/trips/{trip_id}/telemetry",
            get(handle_ws_crew_telemetry),
        )
        .merge(Scalar::with_url("/docs", ApiDoc::openapi()))
        .with_state(state)
}
