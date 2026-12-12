# Backend Features Required Before Frontend and Mobile Development

This checklist prioritizes the backend work that should be completed before building the web and mobile clients.

## Must-have blockers

### 1. Production payment lifecycle

- Integrate real payment providers.
- Add payment webhooks with signature verification.
- Handle payment retries and failures.
- Execute provider-backed refunds.
- Add a double-entry ledger and operator settlements.

### 2. Complete booking state machine

- Release expired seat holds.
- Support confirmed, cancelled, expired, and refunded states.
- Reschedule bookings with correct inventory reallocation.
- Protect multi-segment seat reservations from conflicts.
- Make booking and payment operations idempotent.

### 3. Concurrency and security testing

- Test concurrent seat locks.
- Test tenant isolation and RLS policies.
- Test booking ownership and authorization.
- Test webhook replay protection.
- Test duplicate offline ticket scans.

### 4. Stable authentication and authorization

- Finalize passenger, crew, terminal-agent, operations, and admin roles.
- Verify refresh, logout, and token-revocation behavior.
- Enforce authorization on bookings, tickets, manifests, and telemetry.
- Define production secret storage and encryption.

### 5. Reliable crew boarding workflow

- Validate signed QR tickets.
- Download offline manifests.
- Synchronize offline scan queues.
- Prevent duplicate scans.
- Support boarding and alighting state transitions.
- Keep multi-segment headcounts correct.

### 6. Reliable live tracking

- Add Redis-backed cross-instance WebSocket fan-out.
- Authorize passenger and operator tracking channels.
- Detect GPS heartbeat loss and stale buses.
- Continuously update ETAs and route-deviation alerts.
- Support automatic stop arrival and departure handling.

### 7. Finalize the API contract

- Complete OpenAPI documentation for every endpoint.
- Standardize error responses.
- Standardize pagination and filtering.
- Support the `Idempotency-Key` header.
- Define API versioning rules.
- Freeze stable DTOs for web and mobile clients.

## Strongly recommended before launch

### 8. Notifications

- Add push notifications.
- Add SMS/email provider abstractions.
- Notify passengers about delays and departures.
- Notify passengers about boarding and approaching destinations.

### 9. Rate limiting and abuse protection

- Limit booking locks per user and IP.
- Throttle login and OTP attempts.
- Protect share links.
- Throttle payment requests.

### 10. Operational financial tools

- Add POS cash-drawer reconciliation.
- Add settlement and payout reporting.
- Maintain refund audit history.
- Add booking and payment reconciliation exports.

### 11. Production observability

- Add structured logs.
- Add metrics and tracing.
- Add payment, booking, and boarding audit logs.
- Alert on failed webhooks, stale telemetry, and seat-lock anomalies.

## Minimum required before client development

The absolute minimum backend scope is:

1. Payment webhooks.
2. Correct booking state transitions.
3. RLS and concurrency tests.
4. Crew offline boarding.
5. Live tracking fan-out.
6. A finalized OpenAPI contract.

The remaining items can be developed alongside the frontend using mocked integrations where necessary.
