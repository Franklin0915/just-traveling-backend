-- Migration 0001: Extensions, Tenants, Tenant Configs, Users, and RBAC Memberships
CREATE EXTENSION IF NOT EXISTS "pgcrypto";
CREATE EXTENSION IF NOT EXISTS "postgis";

CREATE TABLE tenants (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    slug                TEXT NOT NULL UNIQUE,
    name                TEXT NOT NULL,
    custom_domain       TEXT UNIQUE,
    status              TEXT NOT NULL DEFAULT 'ACTIVE' CHECK (status IN ('ACTIVE', 'SUSPENDED', 'ONBOARDING')),
    public_key_ed25519  BYTEA NOT NULL,
    private_key_enc     BYTEA NOT NULL,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE tenant_configs (
    tenant_id           UUID PRIMARY KEY REFERENCES tenants(id) ON DELETE CASCADE,
    currency            CHAR(3) NOT NULL DEFAULT 'USD',
    timezone            TEXT NOT NULL DEFAULT 'UTC',
    seat_hold_secs      INT NOT NULL DEFAULT 420 CHECK (seat_hold_secs BETWEEN 60 AND 1800),
    max_seats_per_order INT NOT NULL DEFAULT 6 CHECK (max_seats_per_order BETWEEN 1 AND 20),
    max_speed_kmh       INT NOT NULL DEFAULT 105 CHECK (max_speed_kmh BETWEEN 40 AND 160),
    branding            JSONB NOT NULL DEFAULT '{}'::jsonb,
    refund_policy       JSONB NOT NULL DEFAULT '[]'::jsonb,
    pricing_rules       JSONB NOT NULL DEFAULT '{}'::jsonb,
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE users (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    email               TEXT NOT NULL UNIQUE,
    phone               TEXT,
    full_name           TEXT NOT NULL,
    password_hash       TEXT NOT NULL,
    is_platform_admin   BOOLEAN NOT NULL DEFAULT FALSE,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE tenant_memberships (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id           UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    user_id             UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    role                TEXT NOT NULL CHECK (
                            role IN (
                                'TENANT_OWNER',
                                'OPS_MANAGER',
                                'DISPATCHER',
                                'TERMINAL_AGENT',
                                'FINANCE_ADMIN',
                                'DRIVER',
                                'CONDUCTOR',
                                'PASSENGER'
                            )
                        ),
    is_active           BOOLEAN NOT NULL DEFAULT TRUE,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (tenant_id, user_id)
);

-- Enable Row-Level Security on tenant-scoped tables
ALTER TABLE tenant_configs ENABLE ROW LEVEL SECURITY;
ALTER TABLE tenant_configs FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation_configs ON tenant_configs
    USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID);

ALTER TABLE tenant_memberships ENABLE ROW LEVEL SECURITY;
ALTER TABLE tenant_memberships FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation_memberships ON tenant_memberships
    USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID);

-- Grants for non-superuser runtime role (if present)
DO $$
BEGIN
    IF EXISTS (SELECT FROM pg_catalog.pg_roles WHERE rolname = 'app_runtime') THEN
        GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO app_runtime;
        GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA public TO app_runtime;
    END IF;
END
$$;
