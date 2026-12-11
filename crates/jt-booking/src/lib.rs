use chrono::{DateTime, Duration, NaiveDate, Utc};
use jt_core::{sign_qr_payload, verify_qr_payload, AppError, AppResult, TicketQrPayload};
use jt_db::begin_tenant_tx;
use rand::Rng;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool, Postgres, Transaction};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Deserialize, ToSchema)]
pub struct SearchTripsParams {
    pub from_city: String,
    pub to_city: String,
    pub date: NaiveDate,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct TripSearchItem {
    pub trip_id: Uuid,
    pub route_name: String,
    pub bus_plate: String,
    pub amenities: Vec<String>,
    pub from_stop_seq: i32,
    pub from_stop_name: String,
    pub to_stop_seq: i32,
    pub to_stop_name: String,
    pub departure_at: DateTime<Utc>,
    pub estimated_arrival: Option<DateTime<Utc>>,
    pub base_segment_fare_minor: i64,
    pub available_seats_count: i64,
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
    pub price_multiplier: f64,
    pub is_bookable: bool,
    pub availability: String, // AVAILABLE, LOCKED, BOOKED
    pub estimated_fare_minor: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SeatPassengerInput {
    pub seat_id: Uuid,
    pub passenger_name: String,
    pub passenger_phone: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct LockSeatsRequest {
    pub trip_id: Uuid,
    pub from_stop_seq: i32,
    pub to_stop_seq: i32,
    pub seats: Vec<SeatPassengerInput>,
    pub channel: Option<String>, // APP, WEB, TERMINAL_POS
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LockSeatsResponse {
    pub booking_id: Uuid,
    pub hold_id: Uuid,
    pub pnr: String,
    pub expires_at: DateTime<Utc>,
    pub total_amount_minor: i64,
    pub currency: String,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct IssuedTicketDto {
    pub ticket_id: Uuid,
    pub seat_id: Uuid,
    pub passenger_name: String,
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

fn generate_pnr() -> String {
    const CHARS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut rng = rand::thread_rng();
    let suffix: String = (0..6)
        .map(|_| CHARS[rng.gen_range(0..CHARS.len())] as char)
        .collect();
    format!("JT-{suffix}")
}

pub async fn search_trips(
    pool: &PgPool,
    tenant_id: Uuid,
    params: SearchTripsParams,
) -> AppResult<Vec<TripSearchItem>> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    let rows: Vec<TripSearchItem> = sqlx::query_as(
        r#"
        SELECT
            t.id AS trip_id,
            r.name AS route_name,
            b.plate_number AS bus_plate,
            b.amenities,
            ts_from.stop_sequence AS from_stop_seq,
            s_from.name AS from_stop_name,
            ts_to.stop_sequence AS to_stop_seq,
            s_to.name AS to_stop_name,
            ts_from.planned_departure AS departure_at,
            ts_to.estimated_arrival,
            GREATEST(rs_to.fare_from_start_minor - rs_from.fare_from_start_minor, 0) AS base_segment_fare_minor,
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
            ) AS available_seats_count
        FROM trips t
        JOIN routes r ON r.id = t.route_id
        JOIN buses b ON b.id = t.bus_id
        JOIN trip_stops ts_from ON ts_from.trip_id = t.id
        JOIN stops s_from ON s_from.id = ts_from.stop_id
        JOIN trip_stops ts_to ON ts_to.trip_id = t.id
        JOIN stops s_to ON s_to.id = ts_to.stop_id
        JOIN route_stops rs_from ON rs_from.route_id = r.id AND rs_from.stop_sequence = ts_from.stop_sequence
        JOIN route_stops rs_to ON rs_to.route_id = r.id AND rs_to.stop_sequence = ts_to.stop_sequence
        WHERE t.status IN ('SCHEDULED', 'BOARDING')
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
    .fetch_all(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(rows)
}

pub async fn get_trip_seat_map(
    pool: &PgPool,
    tenant_id: Uuid,
    trip_id: Uuid,
    from_stop_seq: i32,
    to_stop_seq: i32,
) -> AppResult<Vec<SeatMapItem>> {
    if from_stop_seq >= to_stop_seq {
        return Err(AppError::Validation("from_stop_seq must be less than to_stop_seq".to_string()));
    }

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    let base_fare_minor: i64 = sqlx::query_scalar(
        r#"
        SELECT GREATEST(rs_to.fare_from_start_minor - rs_from.fare_from_start_minor, 0)
        FROM trips t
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

    let items = raw_seats
        .into_iter()
        .map(|r| {
            let mult = r.price_multiplier.to_f64().unwrap_or(1.0);
            let fare = ((base_fare_minor as f64) * mult).round() as i64;
            SeatMapItem {
                seat_id: r.seat_id,
                seat_number: r.seat_number,
                deck: r.deck,
                row_idx: r.row_idx,
                col_idx: r.col_idx,
                seat_position: r.seat_position,
                seat_tier: r.seat_tier,
                price_multiplier: mult,
                is_bookable: r.is_bookable,
                availability: r.availability,
                estimated_fare_minor: fare,
            }
        })
        .collect();

    Ok(items)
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

    let (currency, seat_hold_secs, max_seats): (String, i32, i32) = sqlx::query_as(
        "SELECT currency, seat_hold_secs, max_seats_per_order FROM tenant_configs WHERE tenant_id = $1",
    )
    .bind(tenant_id)
    .fetch_one(&mut **tx)
    .await?;

    if req.seats.len() > max_seats as usize {
        return Err(AppError::Validation(format!(
            "Cannot book more than {max_seats} seats per order"
        )));
    }

    let base_fare_minor: i64 = sqlx::query_scalar(
        r#"
        SELECT GREATEST(rs_to.fare_from_start_minor - rs_from.fare_from_start_minor, 0)
        FROM trips t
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

    let expected_segments = (req.to_stop_seq - req.from_stop_seq) as usize;
    let hold_id = Uuid::new_v4();
    let expires_at = Utc::now() + Duration::seconds(i64::from(seat_hold_secs));
    let mut total_amount_minor: i64 = 0;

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

        let mult: Decimal = sqlx::query_scalar("SELECT price_multiplier FROM seats WHERE id = $1")
            .bind(seat_req.seat_id)
            .fetch_one(&mut **tx)
            .await?;

        let seat_fare = ((base_fare_minor as f64) * mult.to_f64().unwrap_or(1.0)).round() as i64;
        total_amount_minor += seat_fare;
    }

    let pnr = generate_pnr();
    let channel = req.channel.clone().unwrap_or_else(|| "APP".to_string());

    let booking_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO bookings (
            tenant_id, pnr, passenger_user_id, trip_id,
            from_stop_seq, to_stop_seq, hold_id, status,
            total_amount_minor, currency, channel
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, 'PENDING_PAYMENT', $8, $9, $10)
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
    .bind(total_amount_minor)
    .bind(&currency)
    .bind(&channel)
    .fetch_one(&mut **tx)
    .await?;

    // Store passenger metadata on pending tickets (QR signed once confirmed)
    for seat_req in &req.seats {
        sqlx::query(
            r#"
            INSERT INTO tickets (
                tenant_id, booking_id, seat_id, passenger_name, passenger_phone,
                qr_payload, qr_signature, boarding_status
            )
            VALUES ($1, $2, $3, $4, $5, '', '', 'ISSUED')
            "#,
        )
        .bind(tenant_id)
        .bind(booking_id)
        .bind(seat_req.seat_id)
        .bind(seat_req.passenger_name.trim())
        .bind(&seat_req.passenger_phone)
        .execute(&mut **tx)
        .await?;
    }

    Ok(LockSeatsResponse {
        booking_id,
        hold_id,
        pnr,
        expires_at,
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

async fn confirm_booking_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: Uuid,
    booking_id: Uuid,
) -> AppResult<ConfirmBookingResponse> {
    let (pnr, trip_id, from_seq, to_seq, hold_id, status): (
        String,
        Uuid,
        i32,
        i32,
        Option<Uuid>,
        String,
    ) = sqlx::query_as(
        r#"
        SELECT pnr, trip_id, from_stop_seq, to_stop_seq, hold_id, status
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
            SELECT id AS ticket_id, seat_id, passenger_name, qr_payload, qr_signature, boarding_status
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

    let hold_uuid = hold_id.ok_or_else(|| AppError::Conflict("Missing hold reference".to_string()))?;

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

    if updated_avail.rows_affected() == 0 {
        return Err(AppError::Conflict(
            "Seat hold expired before payment confirmation".to_string(),
        ));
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

    let ticket_rows: Vec<(Uuid, Uuid, String, String)> = sqlx::query_as(
        r#"
        SELECT tk.id, tk.seat_id, tk.passenger_name, s.seat_number
        FROM tickets tk
        JOIN seats s ON s.id = tk.seat_id
        WHERE tk.booking_id = $1
        "#,
    )
    .bind(booking_id)
    .fetch_all(&mut **tx)
    .await?;

    let mut issued = Vec::with_capacity(ticket_rows.len());
    for (ticket_id, seat_id, passenger_name, seat_number) in ticket_rows {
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
            seat_id,
            passenger_name,
            qr_payload: encoded,
            qr_signature: sig,
            boarding_status: "ISSUED".to_string(),
        });
    }

    sqlx::query("UPDATE bookings SET status = 'CONFIRMED', updated_at = NOW() WHERE id = $1")
        .bind(booking_id)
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
        return Err(AppError::Forbidden("Ticket does not belong to this trip or company".to_string()));
    }

    let current_status: String = sqlx::query_scalar(
        "SELECT boarding_status FROM tickets WHERE id = $1 FOR UPDATE",
    )
    .bind(payload.ticket_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Ticket not found".to_string()))?;

    if current_status == "BOARDED" {
        tx.commit().await?;
        return Ok(ValidateTicketResponse {
            ticket_id: payload.ticket_id,
            seat_number: payload.seat_number,
            boarding_status: "BOARDED".to_string(),
            already_boarded: true,
        });
    }

    if current_status != "ISSUED" {
        return Err(AppError::Conflict(format!(
            "Ticket cannot be boarded from status {current_status}"
        )));
    }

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

    tx.commit().await?;

    Ok(ValidateTicketResponse {
        ticket_id: payload.ticket_id,
        seat_number: payload.seat_number,
        boarding_status: "BOARDED".to_string(),
        already_boarded: false,
    })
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
