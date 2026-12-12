-- Migration 0009: Deferred tenant payment onboarding
--
-- A tenant may exist before it has a Paystack settlement account. Paid
-- passenger checkout must remain disabled until the account is connected.

CREATE TABLE tenant_payment_accounts (
    id                       UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id                UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    provider                 TEXT NOT NULL DEFAULT 'PAYSTACK'
                             CHECK (provider IN ('PAYSTACK')),
    status                   TEXT NOT NULL DEFAULT 'NOT_CONNECTED'
                             CHECK (status IN (
                                 'NOT_CONNECTED',
                                 'PENDING_VERIFICATION',
                                 'CONNECTED',
                                 'SUSPENDED'
                             )),
    paystack_subaccount_code TEXT UNIQUE,
    currency                 TEXT NOT NULL,
    connected_at             TIMESTAMPTZ,
    created_at               TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at               TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (tenant_id, provider),
    CHECK (
        (status = 'CONNECTED' AND paystack_subaccount_code IS NOT NULL AND connected_at IS NOT NULL)
        OR status <> 'CONNECTED'
    )
);

CREATE INDEX idx_tenant_payment_accounts_status
    ON tenant_payment_accounts (status);

ALTER TABLE tenant_payment_accounts ENABLE ROW LEVEL SECURITY;
ALTER TABLE tenant_payment_accounts FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation_payment_accounts ON tenant_payment_accounts
    USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID);

GRANT SELECT, INSERT, UPDATE, DELETE ON tenant_payment_accounts TO app_runtime;
