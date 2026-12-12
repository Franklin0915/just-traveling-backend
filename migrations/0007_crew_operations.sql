-- Migration 0007: Driver & Crew Operations
-- Adds co-driver support, pre-departure inspections, shift handovers,
-- ticket alighting timestamps, offline scan idempotency, and on-road incidents/SOS.

-- 1. Support co-driver / relief driver on schedules & trips
ALTER TABLE schedules
    ADD COLUMN IF NOT EXISTS co_driver_id UUID REFERENCES users(id);

ALTER TABLE trips
    ADD COLUMN IF NOT EXISTS co_driver_id UUID REFERENCES users(id);

-- 2. Track alighting timestamp & crew validator on tickets
ALTER TABLE tickets
    ADD COLUMN IF NOT EXISTS alighted_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS alighted_by UUID REFERENCES users(id);

-- 3. Pre-departure vehicle inspection checklist
CREATE TABLE crew_inspections (
    id                    UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id             UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    trip_id               UUID NOT NULL REFERENCES trips(id) ON DELETE CASCADE,
    bus_id                UUID NOT NULL REFERENCES buses(id),
    inspector_user_id     UUID NOT NULL REFERENCES users(id),
    tires_ok              BOOLEAN NOT NULL,
    brakes_ok             BOOLEAN NOT NULL,
    lights_ok             BOOLEAN NOT NULL,
    first_aid_kit_ok      BOOLEAN NOT NULL,
    fire_extinguisher_ok  BOOLEAN NOT NULL,
    mirrors_windshield_ok BOOLEAN NOT NULL,
    fuel_level_pct        SMALLINT NOT NULL CHECK (fuel_level_pct BETWEEN 0 AND 100),
    odometer_km           INT CHECK (odometer_km IS NULL OR odometer_km >= 0),
    overall_status        TEXT NOT NULL CHECK (overall_status IN ('PASSED', 'FAILED_MINOR', 'FAILED_CRITICAL')),
    checklist_extra       JSONB NOT NULL DEFAULT '{}'::jsonb,
    notes                 TEXT,
    inspected_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX idx_crew_inspections_trip ON crew_inspections (trip_id, inspected_at DESC);

-- 4. Crew shift start / handover / end log
CREATE TABLE crew_shift_logs (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id           UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    trip_id             UUID NOT NULL REFERENCES trips(id) ON DELETE CASCADE,
    crew_user_id        UUID NOT NULL REFERENCES users(id),
    action              TEXT NOT NULL CHECK (action IN ('START_SHIFT', 'HANDOVER', 'END_SHIFT')),
    handover_to_user_id UUID REFERENCES users(id),
    odometer_km         INT CHECK (odometer_km IS NULL OR odometer_km >= 0),
    notes               TEXT,
    recorded_at         TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX idx_crew_shift_logs_trip ON crew_shift_logs (trip_id, recorded_at DESC);

-- 5. Idempotency table for offline QR scan batch sync
CREATE TABLE crew_scan_idempotency (
    tenant_id       UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    idempotency_key TEXT NOT NULL,
    trip_id         UUID NOT NULL REFERENCES trips(id) ON DELETE CASCADE,
    ticket_id       UUID NOT NULL REFERENCES tickets(id) ON DELETE CASCADE,
    seat_number     VARCHAR(10) NOT NULL,
    boarding_status TEXT NOT NULL,
    already_boarded BOOLEAN NOT NULL,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (tenant_id, idempotency_key)
);

-- 6. On-road incidents, delay broadcasts, breakdowns & SOS alerts
CREATE TABLE trip_incidents (
    id                      UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id               UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    trip_id                 UUID NOT NULL REFERENCES trips(id) ON DELETE CASCADE,
    bus_id                  UUID NOT NULL REFERENCES buses(id),
    reported_by             UUID NOT NULL REFERENCES users(id),
    incident_type           TEXT NOT NULL CHECK (
                                incident_type IN (
                                    'HEAVY_TRAFFIC',
                                    'MECHANICAL_CHECK',
                                    'POLICE_CHECKPOINT',
                                    'WEATHER',
                                    'ACCIDENT',
                                    'BREAKDOWN',
                                    'SOS',
                                    'OTHER'
                                )
                            ),
    severity                TEXT NOT NULL CHECK (severity IN ('INFO', 'WARNING', 'CRITICAL', 'SOS')),
    status                  TEXT NOT NULL DEFAULT 'OPEN' CHECK (status IN ('OPEN', 'ACKNOWLEDGED', 'RESOLVED')),
    estimated_delay_minutes INT CHECK (estimated_delay_minutes IS NULL OR estimated_delay_minutes >= 0),
    location                GEOGRAPHY(Point, 4326),
    description             TEXT,
    resolved_by             UUID REFERENCES users(id),
    resolved_at             TIMESTAMPTZ,
    resolution_notes        TEXT,
    created_at              TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX idx_trip_incidents_trip ON trip_incidents (trip_id, created_at DESC);
CREATE INDEX idx_trip_incidents_status ON trip_incidents (tenant_id, status, severity);

-- Enable Row-Level Security on all new tenant-scoped tables
ALTER TABLE crew_inspections ENABLE ROW LEVEL SECURITY;
ALTER TABLE crew_inspections FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation_crew_inspections ON crew_inspections
    USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID);

ALTER TABLE crew_shift_logs ENABLE ROW LEVEL SECURITY;
ALTER TABLE crew_shift_logs FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation_crew_shift_logs ON crew_shift_logs
    USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID);

ALTER TABLE crew_scan_idempotency ENABLE ROW LEVEL SECURITY;
ALTER TABLE crew_scan_idempotency FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation_crew_scan_idempotency ON crew_scan_idempotency
    USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID);

ALTER TABLE trip_incidents ENABLE ROW LEVEL SECURITY;
ALTER TABLE trip_incidents FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation_trip_incidents ON trip_incidents
    USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID);

DO $$
BEGIN
    IF EXISTS (SELECT FROM pg_catalog.pg_roles WHERE rolname = 'app_runtime') THEN
        GRANT SELECT, INSERT, UPDATE, DELETE ON crew_inspections, crew_shift_logs, crew_scan_idempotency, trip_incidents TO app_runtime;
    END IF;
END
$$;
