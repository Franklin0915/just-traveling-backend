-- Migration 0006: Bus Classes, Seat Layout Presets/Grid Matrix, Route Bus Selection,
-- Customizable Company Ticket Templates, Ticket Fare Types, and Ticket Lifecycle Extensions

-- 1. Seat Layouts: layout_type (2+1, 2+2, etc.), bus_class, aisle_col, and full 2D grid_cells metadata
ALTER TABLE seat_layouts
    ADD COLUMN IF NOT EXISTS layout_type TEXT NOT NULL DEFAULT '2+2'
        CHECK (layout_type IN ('2+2', '2+1', '1+2', '1+1', '2+3', 'CUSTOM')),
    ADD COLUMN IF NOT EXISTS bus_class TEXT NOT NULL DEFAULT 'NORMAL'
        CHECK (bus_class IN ('NORMAL', 'EXECUTIVE', 'VIP', 'SLEEPER', 'DOUBLE_DECKER', 'MINI_BUS')),
    ADD COLUMN IF NOT EXISTS aisle_col INT,
    ADD COLUMN IF NOT EXISTS grid_cells JSONB NOT NULL DEFAULT '[]'::jsonb;

-- 2. Seats: optional gender restriction for modern long-distance coach rules
ALTER TABLE seats
    ADD COLUMN IF NOT EXISTS gender_restriction TEXT NOT NULL DEFAULT 'NONE'
        CHECK (gender_restriction IN ('NONE', 'FEMALE_ONLY', 'MALE_ONLY'));

-- 3. Buses: service class (Normal, Executive, VIP, etc.), class fare multiplier, and cached seat capacity
ALTER TABLE buses
    ADD COLUMN IF NOT EXISTS bus_class TEXT NOT NULL DEFAULT 'NORMAL'
        CHECK (bus_class IN ('NORMAL', 'EXECUTIVE', 'VIP', 'SLEEPER', 'DOUBLE_DECKER', 'MINI_BUS')),
    ADD COLUMN IF NOT EXISTS class_fare_multiplier NUMERIC(5,2) NOT NULL DEFAULT 1.00
        CHECK (class_fare_multiplier > 0),
    ADD COLUMN IF NOT EXISTS seat_capacity INT NOT NULL DEFAULT 0;

-- Backfill seat_capacity for any existing buses
UPDATE buses b
SET seat_capacity = COALESCE((
    SELECT COUNT(*)::INT
    FROM seats s
    WHERE s.layout_id = b.layout_id AND s.is_bookable = TRUE
), 0);

-- 4. Route-to-Bus Assignments (operations can designate eligible/preferred buses & optional fare override per route)
CREATE TABLE route_bus_assignments (
    id                       UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id                UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    route_id                 UUID NOT NULL REFERENCES routes(id) ON DELETE CASCADE,
    bus_id                   UUID NOT NULL REFERENCES buses(id) ON DELETE CASCADE,
    is_preferred             BOOLEAN NOT NULL DEFAULT FALSE,
    fare_multiplier_override NUMERIC(5,2) CHECK (fare_multiplier_override IS NULL OR fare_multiplier_override > 0),
    notes                    TEXT,
    created_at               TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (route_id, bus_id)
);
CREATE INDEX idx_route_bus_assignments_route ON route_bus_assignments (route_id);
CREATE INDEX idx_route_bus_assignments_bus ON route_bus_assignments (bus_id);

-- 5. Customizable Company Ticket Templates (per-tenant branding, layout style, policies, visible fields)
CREATE TABLE ticket_templates (
    id                    UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id             UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    name                  TEXT NOT NULL,
    description           TEXT,
    bus_class             TEXT CHECK (
                              bus_class IS NULL
                              OR bus_class IN ('NORMAL', 'EXECUTIVE', 'VIP', 'SLEEPER', 'DOUBLE_DECKER', 'MINI_BUS')
                          ),
    channel               TEXT CHECK (
                              channel IS NULL
                              OR channel IN ('APP', 'WEB', 'TERMINAL_POS')
                          ),
    layout_style          TEXT NOT NULL DEFAULT 'MODERN_CARD' CHECK (
                              layout_style IN ('MODERN_CARD', 'CLASSIC_BOARDING_PASS', 'THERMAL_80MM', 'COMPACT_MOBILE')
                          ),
    is_default            BOOLEAN NOT NULL DEFAULT FALSE,
    is_active             BOOLEAN NOT NULL DEFAULT TRUE,
    ticket_prefix         VARCHAR(12) NOT NULL DEFAULT 'TK',
    pnr_prefix            VARCHAR(12) NOT NULL DEFAULT 'JT',
    company_display_name  TEXT,
    logo_url              TEXT,
    primary_color         VARCHAR(16) NOT NULL DEFAULT '#1E3A8A',
    accent_color          VARCHAR(16) NOT NULL DEFAULT '#F59E0B',
    header_text           TEXT,
    subheader_text        TEXT,
    boarding_instructions TEXT,
    luggage_policy        TEXT,
    terms_and_conditions  TEXT,
    footer_text           TEXT,
    support_phone         TEXT,
    support_email         TEXT,
    website_url           TEXT,
    display_options       JSONB NOT NULL DEFAULT '{"show_qr_code":true,"show_seat_number":true,"show_seat_tier":true,"show_bus_plate":true,"show_bus_class":true,"show_layout_type":true,"show_fare_breakdown":true,"show_passenger_phone":true,"show_boarding_bay":true}'::jsonb,
    custom_fields         JSONB NOT NULL DEFAULT '[]'::jsonb,
    created_at            TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at            TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (tenant_id, name)
);
CREATE INDEX idx_ticket_templates_tenant_active ON ticket_templates (tenant_id, is_active);

-- 6. Customizable Ticket Fare Types (e.g., ADULT, CHILD, STUDENT, VIP_FLEX)
CREATE TABLE ticket_types (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id           UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    code                VARCHAR(32) NOT NULL,
    name                TEXT NOT NULL,
    description         TEXT,
    fare_multiplier     NUMERIC(5,2) NOT NULL DEFAULT 1.00 CHECK (fare_multiplier >= 0),
    discount_minor      BIGINT NOT NULL DEFAULT 0 CHECK (discount_minor >= 0),
    luggage_allowance_kg INT NOT NULL DEFAULT 20 CHECK (luggage_allowance_kg >= 0),
    is_refundable       BOOLEAN NOT NULL DEFAULT TRUE,
    is_reschedulable    BOOLEAN NOT NULL DEFAULT TRUE,
    is_active           BOOLEAN NOT NULL DEFAULT TRUE,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (tenant_id, code)
);

-- 7. Bookings & Tickets metadata extensions
ALTER TABLE bookings
    ADD COLUMN IF NOT EXISTS ticket_template_id UUID REFERENCES ticket_templates(id) ON DELETE SET NULL,
    ADD COLUMN IF NOT EXISTS notes TEXT;

ALTER TABLE tickets
    ADD COLUMN IF NOT EXISTS ticket_number VARCHAR(32),
    ADD COLUMN IF NOT EXISTS ticket_template_id UUID REFERENCES ticket_templates(id) ON DELETE SET NULL,
    ADD COLUMN IF NOT EXISTS ticket_type_id UUID REFERENCES ticket_types(id) ON DELETE SET NULL,
    ADD COLUMN IF NOT EXISTS fare_minor BIGINT NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS custom_data JSONB NOT NULL DEFAULT '{}'::jsonb,
    ADD COLUMN IF NOT EXISTS updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW();

CREATE UNIQUE INDEX IF NOT EXISTS idx_tickets_tenant_number
    ON tickets (tenant_id, ticket_number)
    WHERE ticket_number IS NOT NULL;

-- Enable RLS on new tenant-scoped tables
ALTER TABLE route_bus_assignments ENABLE ROW LEVEL SECURITY;
ALTER TABLE route_bus_assignments FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation_route_bus_assignments ON route_bus_assignments
    USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID);

ALTER TABLE ticket_templates ENABLE ROW LEVEL SECURITY;
ALTER TABLE ticket_templates FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation_ticket_templates ON ticket_templates
    USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID);

ALTER TABLE ticket_types ENABLE ROW LEVEL SECURITY;
ALTER TABLE ticket_types FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation_ticket_types ON ticket_types
    USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID);

DO $$
BEGIN
    IF EXISTS (SELECT FROM pg_catalog.pg_roles WHERE rolname = 'app_runtime') THEN
        GRANT SELECT, INSERT, UPDATE, DELETE ON route_bus_assignments, ticket_templates, ticket_types TO app_runtime;
    END IF;
END
$$;
