-- Migration 0004: Recurring Schedules and Manual Seat Blocking

CREATE TABLE schedules (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    route_id        UUID NOT NULL REFERENCES routes(id) ON DELETE CASCADE,
    bus_id          UUID NOT NULL REFERENCES buses(id),
    driver_id       UUID REFERENCES users(id),
    conductor_id    UUID REFERENCES users(id),
    name            TEXT NOT NULL,
    days_of_week    SMALLINT[] NOT NULL CHECK (cardinality(days_of_week) > 0),
    departure_time  TIME NOT NULL,
    effective_from  DATE NOT NULL,
    effective_until DATE NOT NULL,
    is_active       BOOLEAN NOT NULL DEFAULT TRUE,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CHECK (effective_until >= effective_from)
);
CREATE INDEX idx_schedules_active_dates ON schedules (tenant_id, is_active, effective_from, effective_until);

ALTER TABLE schedules ENABLE ROW LEVEL SECURITY;
ALTER TABLE schedules FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation_schedules ON schedules
    USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID);

-- Allow manual operations seat blocking (e.g., crew/VIP hold)
ALTER TABLE seat_availability DROP CONSTRAINT IF EXISTS seat_availability_status_check;
ALTER TABLE seat_availability
    ADD CONSTRAINT seat_availability_status_check
    CHECK (status IN ('AVAILABLE', 'LOCKED', 'BOOKED', 'BLOCKED'));
ALTER TABLE seat_availability ADD COLUMN IF NOT EXISTS block_reason TEXT;

DO $$
BEGIN
    IF EXISTS (SELECT FROM pg_catalog.pg_roles WHERE rolname = 'app_runtime') THEN
        GRANT SELECT, INSERT, UPDATE, DELETE ON schedules TO app_runtime;
    END IF;
END
$$;
