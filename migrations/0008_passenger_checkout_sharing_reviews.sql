-- Migration 0008: Passenger Discovery, Promo Codes, Checkout, Share-My-Trip,
-- Self-Service Cancellations/Rescheduling, Payment Transactions, and Trip Reviews

-- 1. Promo codes (per-tenant discounts)
CREATE TABLE promo_codes (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id          UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    code               VARCHAR(32) NOT NULL,
    description        TEXT,
    discount_type      TEXT NOT NULL CHECK (discount_type IN ('PERCENT', 'FIXED_MINOR')),
    discount_value     BIGINT NOT NULL CHECK (discount_value > 0),
    max_discount_minor BIGINT CHECK (max_discount_minor IS NULL OR max_discount_minor >= 0),
    min_order_minor    BIGINT NOT NULL DEFAULT 0 CHECK (min_order_minor >= 0),
    max_uses           INT CHECK (max_uses IS NULL OR max_uses > 0),
    used_count         INT NOT NULL DEFAULT 0 CHECK (used_count >= 0),
    valid_from         TIMESTAMPTZ,
    valid_until        TIMESTAMPTZ,
    is_active          BOOLEAN NOT NULL DEFAULT TRUE,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (tenant_id, code)
);
CREATE INDEX idx_promo_codes_lookup ON promo_codes (tenant_id, code) WHERE is_active = TRUE;

-- 2. Extend bookings with checkout, add-ons, payment, refund, and Share-My-Trip fields
ALTER TABLE bookings
    ADD COLUMN IF NOT EXISTS promo_code_id UUID REFERENCES promo_codes(id) ON DELETE SET NULL,
    ADD COLUMN IF NOT EXISTS subtotal_minor BIGINT NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS discount_minor BIGINT NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS luggage_bags_extra INT NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS luggage_fee_minor BIGINT NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS flexi_ticket BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN IF NOT EXISTS flexi_fee_minor BIGINT NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS payment_method TEXT,
    ADD COLUMN IF NOT EXISTS payment_status TEXT NOT NULL DEFAULT 'UNPAID'
        CHECK (payment_status IN ('UNPAID', 'PENDING', 'PAID', 'REFUNDED', 'FAILED')),
    ADD COLUMN IF NOT EXISTS payment_reference TEXT,
    ADD COLUMN IF NOT EXISTS refund_amount_minor BIGINT NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS share_token VARCHAR(64) UNIQUE,
    ADD COLUMN IF NOT EXISTS idempotency_key TEXT,
    ADD COLUMN IF NOT EXISTS cancelled_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS cancellation_reason TEXT;

CREATE UNIQUE INDEX IF NOT EXISTS idx_bookings_tenant_idempotency
    ON bookings (tenant_id, idempotency_key)
    WHERE idempotency_key IS NOT NULL;

CREATE INDEX IF NOT EXISTS idx_bookings_passenger
    ON bookings (passenger_user_id, created_at DESC)
    WHERE passenger_user_id IS NOT NULL;

-- Backfill subtotal_minor for any existing bookings
UPDATE bookings
SET subtotal_minor = total_amount_minor
WHERE subtotal_minor = 0 AND total_amount_minor > 0;

-- 3. Payment transactions table for checkout & idempotency audit trail
CREATE TABLE payment_transactions (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id          UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    booking_id         UUID NOT NULL REFERENCES bookings(id) ON DELETE CASCADE,
    passenger_user_id  UUID REFERENCES users(id),
    payment_method     TEXT NOT NULL CHECK (payment_method IN ('CARD', 'MOBILE_MONEY', 'WALLET', 'CASH', 'FREE')),
    provider           TEXT NOT NULL DEFAULT 'SANDBOX',
    external_ref       TEXT,
    idempotency_key    TEXT,
    amount_minor       BIGINT NOT NULL CHECK (amount_minor >= 0),
    currency           CHAR(3) NOT NULL,
    status             TEXT NOT NULL CHECK (status IN ('PENDING', 'SUCCEEDED', 'FAILED', 'REFUNDED')),
    created_at         TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (tenant_id, idempotency_key)
);
CREATE INDEX idx_payment_tx_booking ON payment_transactions (booking_id, created_at DESC);

-- 4. Post-trip passenger ratings & reviews
CREATE TABLE trip_reviews (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id          UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    booking_id         UUID NOT NULL UNIQUE REFERENCES bookings(id) ON DELETE CASCADE,
    trip_id            UUID NOT NULL REFERENCES trips(id) ON DELETE CASCADE,
    passenger_user_id  UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    overall_rating     SMALLINT NOT NULL CHECK (overall_rating BETWEEN 1 AND 5),
    driver_rating      SMALLINT CHECK (driver_rating IS NULL OR driver_rating BETWEEN 1 AND 5),
    bus_rating         SMALLINT CHECK (bus_rating IS NULL OR bus_rating BETWEEN 1 AND 5),
    comment            TEXT,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX idx_trip_reviews_tenant ON trip_reviews (tenant_id, created_at DESC);

-- 5. Enable RLS on new tenant-scoped tables + allow passenger self-service reads on own bookings/tickets
ALTER TABLE promo_codes ENABLE ROW LEVEL SECURITY;
ALTER TABLE promo_codes FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation_promo_codes ON promo_codes
    USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID);

ALTER TABLE payment_transactions ENABLE ROW LEVEL SECURITY;
ALTER TABLE payment_transactions FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation_payment_transactions ON payment_transactions
    USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID);

ALTER TABLE trip_reviews ENABLE ROW LEVEL SECURITY;
ALTER TABLE trip_reviews FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation_trip_reviews ON trip_reviews
    USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID);

DROP POLICY IF EXISTS tenant_isolation_bookings ON bookings;
CREATE POLICY tenant_isolation_bookings ON bookings
    USING (
        tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID
        OR passenger_user_id = NULLIF(current_setting('app.current_user', true), '')::UUID
    )
    WITH CHECK (
        tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID
    );

DROP POLICY IF EXISTS tenant_isolation_tickets ON tickets;
CREATE POLICY tenant_isolation_tickets ON tickets
    USING (
        tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID
        OR EXISTS (
            SELECT 1 FROM bookings b
            WHERE b.id = tickets.booking_id
              AND b.passenger_user_id = NULLIF(current_setting('app.current_user', true), '')::UUID
        )
    )
    WITH CHECK (
        tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID
    );

-- Controlled SECURITY DEFINER helpers for cross-tenant passenger lookup & public share tokens
CREATE OR REPLACE FUNCTION resolve_passenger_booking_tenant(p_booking_id UUID, p_user_id UUID)
RETURNS UUID
LANGUAGE sql
SECURITY DEFINER
SET search_path = public
AS $$
    SELECT tenant_id
    FROM bookings
    WHERE id = p_booking_id
      AND passenger_user_id = p_user_id
    LIMIT 1;
$$;

CREATE OR REPLACE FUNCTION resolve_booking_by_share_token(p_share_token TEXT)
RETURNS TABLE (booking_id UUID, tenant_id UUID, trip_id UUID)
LANGUAGE sql
SECURITY DEFINER
SET search_path = public
AS $$
    SELECT id AS booking_id, tenant_id, trip_id
    FROM bookings
    WHERE share_token = p_share_token
      AND status IN ('CONFIRMED', 'PENDING_PAYMENT')
    LIMIT 1;
$$;

CREATE OR REPLACE FUNCTION resolve_public_trip_tenant(p_trip_id UUID)
RETURNS UUID
LANGUAGE sql
SECURITY DEFINER
SET search_path = public
AS $$
    SELECT t.tenant_id
    FROM trips t
    JOIN tenants tn ON tn.id = t.tenant_id
    WHERE t.id = p_trip_id
      AND tn.status = 'ACTIVE'
    LIMIT 1;
$$;

DO $$
BEGIN
    IF EXISTS (SELECT FROM pg_catalog.pg_roles WHERE rolname = 'app_runtime') THEN
        GRANT SELECT, INSERT, UPDATE, DELETE ON promo_codes, payment_transactions, trip_reviews TO app_runtime;
        GRANT EXECUTE ON FUNCTION resolve_passenger_booking_tenant(UUID, UUID) TO app_runtime;
        GRANT EXECUTE ON FUNCTION resolve_booking_by_share_token(TEXT) TO app_runtime;
        GRANT EXECUTE ON FUNCTION resolve_public_trip_tenant(UUID) TO app_runtime;
    END IF;
END
$$;
