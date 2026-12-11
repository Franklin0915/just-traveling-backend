-- Migration 0002: Fleet, Custom Seat Layouts, and Seats (Window / Aisle / Multi-Deck)

CREATE TABLE seat_layouts (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    name            TEXT NOT NULL,
    rows_count      INT NOT NULL CHECK (rows_count > 0),
    cols_count      INT NOT NULL CHECK (cols_count > 0),
    decks_count     INT NOT NULL DEFAULT 1 CHECK (decks_count IN (1, 2)),
    layout_meta     JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE seats (
    id               UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id        UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    layout_id        UUID NOT NULL REFERENCES seat_layouts(id) ON DELETE CASCADE,
    seat_number      VARCHAR(10) NOT NULL,
    deck             SMALLINT NOT NULL DEFAULT 1 CHECK (deck IN (1, 2)),
    row_idx          SMALLINT NOT NULL CHECK (row_idx >= 0),
    col_idx          SMALLINT NOT NULL CHECK (col_idx >= 0),
    seat_position    TEXT NOT NULL CHECK (seat_position IN ('WINDOW', 'AISLE', 'MIDDLE', 'SINGLE')),
    seat_tier        TEXT NOT NULL DEFAULT 'STANDARD' CHECK (seat_tier IN ('STANDARD', 'EXTRA_LEGROOM', 'VIP', 'SLEEPER')),
    price_multiplier NUMERIC(5,2) NOT NULL DEFAULT 1.00,
    is_bookable      BOOLEAN NOT NULL DEFAULT TRUE,
    UNIQUE (layout_id, seat_number)
);
CREATE INDEX idx_seats_layout ON seats (layout_id, deck, row_idx, col_idx);

CREATE TABLE buses (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    layout_id       UUID NOT NULL REFERENCES seat_layouts(id),
    plate_number    TEXT NOT NULL,
    fleet_code      TEXT,
    model           TEXT,
    amenities       TEXT[] NOT NULL DEFAULT '{}',
    status          TEXT NOT NULL DEFAULT 'ACTIVE' CHECK (status IN ('ACTIVE', 'MAINTENANCE', 'RETIRED')),
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (tenant_id, plate_number)
);

-- Enable RLS
ALTER TABLE seat_layouts ENABLE ROW LEVEL SECURITY;
ALTER TABLE seat_layouts FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation_seat_layouts ON seat_layouts
    USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID);

ALTER TABLE seats ENABLE ROW LEVEL SECURITY;
ALTER TABLE seats FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation_seats ON seats
    USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID);

ALTER TABLE buses ENABLE ROW LEVEL SECURITY;
ALTER TABLE buses FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation_buses ON buses
    USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID);

DO $$
BEGIN
    IF EXISTS (SELECT FROM pg_catalog.pg_roles WHERE rolname = 'app_runtime') THEN
        GRANT SELECT, INSERT, UPDATE, DELETE ON seat_layouts, seats, buses TO app_runtime;
    END IF;
END
$$;
