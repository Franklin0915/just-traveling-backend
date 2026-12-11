-- Migration 0005: Auth Lifecycle, Verification Tokens, Refresh Tokens, Account Deletion, and Super Admin

ALTER TABLE users
    ADD COLUMN IF NOT EXISTS email_verified BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN IF NOT EXISTS email_verified_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS phone_verified BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN IF NOT EXISTS phone_verified_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS is_active BOOLEAN NOT NULL DEFAULT TRUE,
    ADD COLUMN IF NOT EXISTS deleted_at TIMESTAMPTZ;

ALTER TABLE tenants
    ADD COLUMN IF NOT EXISTS verification_status TEXT NOT NULL DEFAULT 'PENDING'
        CHECK (verification_status IN ('PENDING', 'VERIFIED', 'REJECTED')),
    ADD COLUMN IF NOT EXISTS verified_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS verified_by UUID REFERENCES users(id),
    ADD COLUMN IF NOT EXISTS verification_notes TEXT;

CREATE TABLE verification_tokens (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id     UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    purpose     TEXT NOT NULL CHECK (purpose IN ('EMAIL_VERIFY', 'PHONE_VERIFY', 'PASSWORD_RESET')),
    target      TEXT NOT NULL,
    code_hash   TEXT NOT NULL,
    expires_at  TIMESTAMPTZ NOT NULL,
    consumed_at TIMESTAMPTZ,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX idx_verification_tokens_lookup
    ON verification_tokens (user_id, purpose, expires_at)
    WHERE consumed_at IS NULL;

CREATE TABLE refresh_tokens (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id     UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    tenant_id   UUID REFERENCES tenants(id) ON DELETE CASCADE,
    token_hash  TEXT NOT NULL UNIQUE,
    expires_at  TIMESTAMPTZ NOT NULL,
    revoked_at  TIMESTAMPTZ,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX idx_refresh_tokens_user ON refresh_tokens (user_id) WHERE revoked_at IS NULL;

-- Allow authenticated user to inspect/remove their own memberships across tenants
-- while still preventing cross-tenant inserts/updates without app.current_tenant.
DROP POLICY IF EXISTS tenant_isolation_memberships ON tenant_memberships;
CREATE POLICY tenant_isolation_memberships ON tenant_memberships
    USING (
        tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID
        OR user_id = NULLIF(current_setting('app.current_user', true), '')::UUID
    )
    WITH CHECK (
        tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID
    );

-- Controlled SECURITY DEFINER overview stats function for platform super admins
CREATE OR REPLACE FUNCTION platform_overview_counts()
RETURNS TABLE (
    total_tenants BIGINT,
    active_tenants BIGINT,
    suspended_tenants BIGINT,
    pending_verification_tenants BIGINT,
    verified_tenants BIGINT,
    total_users BIGINT,
    active_users BIGINT,
    platform_admins BIGINT,
    total_trips BIGINT,
    total_confirmed_bookings BIGINT
)
LANGUAGE sql
SECURITY DEFINER
SET search_path = public
AS $$
    SELECT
        (SELECT COUNT(*) FROM tenants),
        (SELECT COUNT(*) FROM tenants WHERE status = 'ACTIVE'),
        (SELECT COUNT(*) FROM tenants WHERE status = 'SUSPENDED'),
        (SELECT COUNT(*) FROM tenants WHERE verification_status = 'PENDING'),
        (SELECT COUNT(*) FROM tenants WHERE verification_status = 'VERIFIED'),
        (SELECT COUNT(*) FROM users WHERE deleted_at IS NULL),
        (SELECT COUNT(*) FROM users WHERE deleted_at IS NULL AND is_active = TRUE),
        (SELECT COUNT(*) FROM users WHERE deleted_at IS NULL AND is_platform_admin = TRUE),
        (SELECT COUNT(*) FROM trips),
        (SELECT COUNT(*) FROM bookings WHERE status = 'CONFIRMED');
$$;

DO $$
BEGIN
    IF EXISTS (SELECT FROM pg_catalog.pg_roles WHERE rolname = 'app_runtime') THEN
        GRANT SELECT, INSERT, UPDATE, DELETE ON verification_tokens, refresh_tokens TO app_runtime;
        GRANT EXECUTE ON FUNCTION platform_overview_counts() TO app_runtime;
    END IF;
END
$$;
