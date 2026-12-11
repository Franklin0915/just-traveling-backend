-- Migration 0003: Stops, Routes, Trips, Multi-Segment Seat Availability, Bookings, Tickets, Telemetry

CREATE TABLE stops (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id         UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    name              TEXT NOT NULL,
    city              TEXT NOT NULL,
    address           TEXT,
    location          GEOGRAPHY(Point, 4326) NOT NULL,
    geofence_radius_m INT NOT NULL DEFAULT 250,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX idx_stops_geo ON stops USING GIST (location);
CREATE INDEX idx_stops_city ON stops (tenant_id, city);

CREATE TABLE routes (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id         UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    code              TEXT NOT NULL,
    name              TEXT NOT NULL,
    route_geometry    GEOGRAPHY(LineString, 4326),
    total_distance_km NUMERIC(8,2) NOT NULL DEFAULT 0,
    base_fare_minor   BIGINT NOT NULL DEFAULT 0,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (tenant_id, code)
);

CREATE TABLE route_stops (
    id                     UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id              UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    route_id               UUID NOT NULL REFERENCES routes(id) ON DELETE CASCADE,
    stop_id                UUID NOT NULL REFERENCES stops(id),
    stop_sequence          INT NOT NULL CHECK (stop_sequence >= 1),
    distance_from_start_km NUMERIC(8,2) NOT NULL DEFAULT 0,
    offset_minutes         INT NOT NULL DEFAULT 0,
    dwell_minutes          INT NOT NULL DEFAULT 5,
    fare_from_start_minor  BIGINT NOT NULL DEFAULT 0,
    UNIQUE (route_id, stop_sequence)
);

CREATE TABLE trips (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    route_id        UUID NOT NULL REFERENCES routes(id),
    bus_id          UUID NOT NULL REFERENCES buses(id),
    driver_id       UUID REFERENCES users(id),
    conductor_id    UUID REFERENCES users(id),
    departure_at    TIMESTAMPTZ NOT NULL,
    status          TEXT NOT NULL DEFAULT 'SCHEDULED' CHECK (
                        status IN ('SCHEDULED', 'BOARDING', 'IN_TRANSIT', 'COMPLETED', 'CANCELLED')
                    ),
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX idx_trips_departure ON trips (tenant_id, departure_at, status);

CREATE TABLE trip_stops (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id         UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    trip_id           UUID NOT NULL REFERENCES trips(id) ON DELETE CASCADE,
    stop_id           UUID NOT NULL REFERENCES stops(id),
    stop_sequence     INT NOT NULL,
    planned_arrival   TIMESTAMPTZ NOT NULL,
    planned_departure TIMESTAMPTZ NOT NULL,
    estimated_arrival TIMESTAMPTZ,
    actual_arrival    TIMESTAMPTZ,
    actual_departure  TIMESTAMPTZ,
    UNIQUE (trip_id, stop_sequence)
);

-- Multi-Segment Seat Inventory Matrix
CREATE TABLE seat_availability (
    id          BIGSERIAL PRIMARY KEY,
    tenant_id   UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    trip_id     UUID NOT NULL REFERENCES trips(id) ON DELETE CASCADE,
    seat_id     UUID NOT NULL REFERENCES seats(id),
    segment_seq INT NOT NULL CHECK (segment_seq >= 1),
    status      TEXT NOT NULL DEFAULT 'AVAILABLE' CHECK (status IN ('AVAILABLE', 'LOCKED', 'BOOKED')),
    hold_id     UUID,
    expires_at  TIMESTAMPTZ,
    UNIQUE (trip_id, seat_id, segment_seq)
);
CREATE INDEX idx_seat_avail_lookup ON seat_availability (trip_id, segment_seq, status);
CREATE INDEX idx_seat_avail_expiry ON seat_availability (expires_at) WHERE status = 'LOCKED';

CREATE TABLE bookings (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id          UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    pnr                VARCHAR(12) NOT NULL UNIQUE,
    passenger_user_id  UUID REFERENCES users(id),
    trip_id            UUID NOT NULL REFERENCES trips(id),
    from_stop_seq      INT NOT NULL,
    to_stop_seq        INT NOT NULL,
    hold_id            UUID,
    status             TEXT NOT NULL DEFAULT 'PENDING_PAYMENT' CHECK (
                           status IN ('PENDING_PAYMENT', 'CONFIRMED', 'CANCELLED', 'REFUNDED', 'EXPIRED')
                       ),
    total_amount_minor BIGINT NOT NULL CHECK (total_amount_minor >= 0),
    currency           CHAR(3) NOT NULL DEFAULT 'USD',
    channel            TEXT NOT NULL DEFAULT 'APP' CHECK (channel IN ('APP', 'WEB', 'TERMINAL_POS')),
    created_at         TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at         TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE tickets (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    booking_id      UUID NOT NULL REFERENCES bookings(id) ON DELETE CASCADE,
    seat_id         UUID NOT NULL REFERENCES seats(id),
    passenger_name  TEXT NOT NULL,
    passenger_phone TEXT,
    qr_payload      TEXT NOT NULL,
    qr_signature    TEXT NOT NULL,
    boarding_status TEXT NOT NULL DEFAULT 'ISSUED' CHECK (
                        boarding_status IN ('ISSUED', 'BOARDED', 'ALIGHTED', 'NO_SHOW', 'CANCELLED')
                    ),
    boarded_at      TIMESTAMPTZ,
    validated_by    UUID REFERENCES users(id),
    offline_synced  BOOLEAN NOT NULL DEFAULT FALSE,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX idx_tickets_booking ON tickets (booking_id);

CREATE TABLE telemetry_logs (
    id          BIGSERIAL PRIMARY KEY,
    tenant_id   UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    trip_id     UUID NOT NULL REFERENCES trips(id) ON DELETE CASCADE,
    bus_id      UUID NOT NULL REFERENCES buses(id),
    location    GEOGRAPHY(Point, 4326) NOT NULL,
    speed_kmh   REAL NOT NULL,
    heading_deg REAL,
    accuracy_m  REAL,
    recorded_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX idx_telemetry_trip_time ON telemetry_logs (trip_id, recorded_at DESC);

-- Enable RLS across all tenant-owned tables
ALTER TABLE stops ENABLE ROW LEVEL SECURITY;
ALTER TABLE stops FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation_stops ON stops
    USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID);

ALTER TABLE routes ENABLE ROW LEVEL SECURITY;
ALTER TABLE routes FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation_routes ON routes
    USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID);

ALTER TABLE route_stops ENABLE ROW LEVEL SECURITY;
ALTER TABLE route_stops FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation_route_stops ON route_stops
    USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID);

ALTER TABLE trips ENABLE ROW LEVEL SECURITY;
ALTER TABLE trips FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation_trips ON trips
    USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID);

ALTER TABLE trip_stops ENABLE ROW LEVEL SECURITY;
ALTER TABLE trip_stops FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation_trip_stops ON trip_stops
    USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID);

ALTER TABLE seat_availability ENABLE ROW LEVEL SECURITY;
ALTER TABLE seat_availability FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation_seat_availability ON seat_availability
    USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID);

ALTER TABLE bookings ENABLE ROW LEVEL SECURITY;
ALTER TABLE bookings FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation_bookings ON bookings
    USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID);

ALTER TABLE tickets ENABLE ROW LEVEL SECURITY;
ALTER TABLE tickets FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation_tickets ON tickets
    USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID);

ALTER TABLE telemetry_logs ENABLE ROW LEVEL SECURITY;
ALTER TABLE telemetry_logs FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation_telemetry_logs ON telemetry_logs
    USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID);

DO $$
BEGIN
    IF EXISTS (SELECT FROM pg_catalog.pg_roles WHERE rolname = 'app_runtime') THEN
        GRANT SELECT, INSERT, UPDATE, DELETE ON stops, routes, route_stops, trips, trip_stops, seat_availability, bookings, tickets, telemetry_logs TO app_runtime;
        GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA public TO app_runtime;
    END IF;
END
$$;
