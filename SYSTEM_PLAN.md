# Just Traveling — Intercity Bus Backend System Plan & Architecture

> **Scope:** Multi-tenant SaaS & white-label backend for intercity bus transport companies, covering **Operations**, **Driver/Crew**, and **Passengers**, built in **Rust** with **PostgreSQL + PostGIS** and **Redis**.

---

## Table of Contents

1. [Executive Summary & Design Goals](#1-executive-summary--design-goals)
2. [Idea Polish: Gaps, Blind Spots & Modern Intercity Features](#2-idea-polish-gaps-blind-spots--modern-intercity-features)
3. [Recommended Rust & Database Tech Stack](#3-recommended-rust--database-tech-stack)
4. [Multi-Tenant Architecture & Customization](#4-multi-tenant-architecture--customization)
5. [Detailed Feature Blueprint (3 Phases)](#5-detailed-feature-blueprint-3-phases)
6. [Live Location, Speed, Traffic & Accurate ETA Engine](#6-live-location-speed-traffic--accurate-eta-engine)
7. [Core Database Schema & Multi-Segment Inventory](#7-core-database-schema--multi-segment-inventory)
8. [Rust Modular Monolith Project Structure](#8-rust-modular-monolith-project-structure)
9. [API & Real-Time Event Surface](#9-api--real-time-event-surface)
10. [Security, Reliability & Financial Integrity](#10-security-reliability--financial-integrity)
11. [End-to-End Implementation Roadmap](#11-end-to-end-implementation-roadmap)

---

## 1. Executive Summary & Design Goals

**Just Traveling** is an intercity bus platform supporting multiple independent transport companies (**tenants**) on a unified backend. Every tenant can customize their fleet layouts, routes, pricing rules, cancellation policies, branding, and staff permissions while benefiting from shared infrastructure for real-time tracking, ticketing, and payments.

### Non-Negotiable Engineering Goals

| Goal | Target | Mechanism |
|---|---|---|
| **Zero Double-Bookings** | 0% seat collision under peak load | Multi-segment inventory + PostgreSQL `SELECT ... FOR UPDATE` + timed `LOCKED` holds |
| **Strict Tenant Isolation** | Zero cross-company data leakage | PostgreSQL **Row-Level Security (RLS)** via transaction-scoped `SET LOCAL` |
| **Offline-Resilient Boarding** | Works in 0-bar highway dead zones | **Ed25519-signed QR tickets** + synced manifest cache on crew devices |
| **Accurate, Affordable ETA** | Real-time traffic + live bus speed | Hybrid **Google Maps Routes API** (periodic/corridor-cached) + **GPS EMA speed interpolation** |
| **Financial Auditability** | Reconcilable to the cent | Immutable double-entry ledger + idempotent payment webhooks |

---

## 2. Idea Polish: Gaps, Blind Spots & Modern Intercity Features

Your initial concept captures the three essential pillars (Operations, Crew, Passengers). Below are the critical architectural realities and modern industry features (inspired by **FlixBus**, **RedBus**, **Omio**, and **BlaBlaCar Bus**) that turn a prototype into a production-grade intercity platform.

### 2.1 Google Earth vs. Google Maps Platform (Technical Clarification)
* **Clarification:** **Google Earth** is a 3D satellite/terrain visualization product and does *not* provide live road traffic or routing APIs.
* **What You Actually Need:** **Google Maps Platform — Routes API** (the modern replacement for Directions & Distance Matrix APIs) + **Roads API (Snap-to-Roads)**.
  * **Routes API** gives live traffic-aware duration (`duration_in_traffic`), congestion polylines, and toll/route metadata.
  * **Why Hybrid Matters (Cost Control):** Calling Google Routes API every 5 seconds per bus will burn thousands of dollars a month. Instead, combine **live GPS speed from the driver's device** + **PostGIS route progress** for second-by-second updates, and call Google Routes API **every 90–120 seconds** (or on route deviation / approaching geofences), caching traffic multipliers across buses traveling the same highway corridor.

### 2.2 Multi-Segment (Partial-Route) Seat Inventory
* **The Blind Spot:** Treating a bus trip as a single inventory block (`trip_id + seat_id`).
* **Intercity Reality:** An intercity bus runs **City A → City B → City C → City D**. If Passenger 1 books Seat `12A` from **A → B**, Seat `12A` *must remain available* for Passenger 2 from **B → D** or **C → D**.
* **Solution:** Track seat availability per **route segment** (`A→B`, `B→C`, `C→D`) so partial journeys pack buses to maximum utilization without conflict.

### 2.3 Seat Locking During Checkout (Race Conditions)
* **The Blind Spot:** Two passengers select the last window seat (`1A`) simultaneously and both reach the payment screen.
* **Solution:** When a user clicks "Continue to Payment," lock the requested seat-segments in PostgreSQL (`status = 'LOCKED'`, `expires_at = NOW() + 7 minutes`) inside a transaction using `SELECT ... FOR UPDATE`. If payment fails or times out, a background worker + lazy query check immediately frees the seat.

### 2.4 Highway Dead Zones & Offline Ticket Validation
* **The Blind Spot:** Assuming the conductor/driver always has mobile internet when boarding passengers at highway pickup stops or rural terminals.
* **Solution:**
  1. Tickets contain a compact **Ed25519 cryptographically signed QR payload** (Ticket ID, Trip ID, Seat, Boarding/Dropoff Stop Sequence, Expiry, Signature).
  2. Before departure (while at the main terminal on Wi-Fi/4G), the crew app downloads the encrypted **Trip Manifest + Tenant Public Key**.
  3. On the road with **no signal**, the crew app scans the QR code, verifies the Ed25519 signature locally in <5ms, checks against the local manifest (preventing duplicate scans on the same device), and queues the `BOARDED` event in local SQLite.
  4. Once signal returns, the crew app flushes the queued check-ins idempotently to the Rust backend.

### 2.5 What Modern Intercity Apps Also Include (Missing Features to Add)
1. **Terminal Cash / Agent POS Bookings:** Many intercity passengers still walk up to a terminal booth or travel agent and pay cash. Operations needs a fast **Counter/POS mode** with agent cash-drawer reconciliation.
2. **Multiple Pickup & Drop-off Points per City:** A trip from City A to City B often stops at *Main Terminal*, *North Highway Junction*, and *Airport Gate* with geofenced arrival alerts.
3. **Custom Bus Seat Map Builder (Not Just Window/Aisle):** Support 2+2, 2+1 executive, sleeper/semi-sleeper, double-decker (Lower/Upper deck), front-row/extra-legroom tags, "Ladies-only" adjacent seat rules (optional per tenant), inaccessible/blocked seats (wheelchair bay, restroom, stairs, driver).
4. **Luggage & Parcel/Waybill Add-ons:** Standard included bags + paid excess baggage + intercity small-parcel shipping in the undercarriage (a massive revenue stream for bus operators).
5. **Dynamic Pricing & Fare Tiers:** Base fare + segment distance pricing + demand-based tiers (e.g., first 20% seats cheap, last 20% higher, weekend/holiday multipliers, promo codes, loyalty points).
6. **Flexi-Tickets & Automated Refund Rules:** Self-service rescheduling and tiered refunds (e.g., >24h = 90% refund, 6–24h = 50% refund, <6h = no refund — configurable per tenant).
7. **Live "Share My Trip" Link:** Passengers can send a secure read-only tracking link to family/friends picking them up at the destination without requiring the recipient to install the app.
8. **Driver Safety, Speeding & Hours-of-Service (HOS):** Alert Operations if a bus exceeds highway speed thresholds (`speed_kmh > tenant.max_speed_limit`), deviates >500m from the planned corridor, or if a driver approaches maximum legal driving hours without a relief driver.
9. **Passenger Manifest & Regulatory Compliance:** One-click exportable passenger manifest (Name, ID/Passport number if required, Seat, Next-of-Kin Emergency Contact, Boarding Status) for roadside inspections or emergencies.
10. **Omnichannel Notifications:** Push (FCM/APNs), SMS, and **WhatsApp** notifications for e-tickets, boarding bay numbers, 30-minute departure reminders, delay alerts, and "Approaching your drop-off stop in 10 minutes" wake-up alerts.

---

## 3. Recommended Rust & Database Tech Stack

### 3.1 Core Backend Stack

| Layer | Choice | Why This Choice |
|---|---|---|
| **Language** | **Rust (2024 Edition)** | Memory safety, predictable sub-millisecond tail latency, effortless concurrency for WebSockets & telemetry ingestion |
| **Async Runtime** | `tokio` | Industry standard async runtime for high-throughput I/O |
| **HTTP / WS Framework** | `axum` + `tower` + `tower-http` | Ergonomic extractors (perfect for `TenantContext` + RBAC), native WebSockets/SSE, composable middleware |
| **Primary Database** | **PostgreSQL 16+** | ACID transactions, Row-Level Security (RLS) for multi-tenancy, JSONB for tenant configs, declarative table partitioning |
| **Spatial Engine** | **PostGIS** | Native `GEOGRAPHY(Point, 4326)` & `LineString` route geometry, `ST_LineLocatePoint` for exact route progress, geofence checks |
| **SQL Driver** | `sqlx` (compile-time checked SQL) | Direct control over `BEGIN`, `SET LOCAL`, `SELECT ... FOR UPDATE`, and PostGIS functions without ORM abstraction leaks |
| **Cache, Locks & Pub/Sub** | **Redis / Valkey** (`fred` or `deadpool-redis`) | Live vehicle state (`HSET`), WebSocket fan-out (`PUB/SUB`), search response caching, rate limiting |
| **Background Workers** | `apalis` (Redis/Postgres) or Postgres `SKIP LOCKED` | Seat lock expiration, periodic ETA refresh, notification dispatch, webhook retries |
| **Auth & Crypto** | `jsonwebtoken`, `argon2`, `ed25519-dalek`, `aes-gcm` | JWT auth, password hashing, offline QR signatures, encrypted tenant payment secrets |
| **API Docs** | `utoipa` + Scalar / Swagger UI | Auto-generated OpenAPI 3.1 spec straight from Rust structs/handlers for mobile & web teams |
| **Observability** | `tracing`, `tracing-subscriber`, OpenTelemetry, Prometheus | Structured logs tagged with `tenant_id`, `trip_id`, `request_id` |

### 3.2 Why `sqlx` over `Diesel` or `SeaORM` here?
1. **Multi-tenant RLS:** We need explicit transaction wrappers executing `SELECT set_config('app.current_tenant', $1, true)` before queries.
2. **Row-level locking:** Multi-segment seat booking relies heavily on precise `SELECT ... FOR UPDATE` and CTEs.
3. **PostGIS:** Writing raw, compile-time-verified spatial SQL (`ST_DWithin`, `ST_LineLocatePoint`) is clean and zero-overhead in `sqlx`.

---

## 4. Multi-Tenant Architecture & Customization

### 4.1 Tenant Isolation Model: Shared Schema + PostgreSQL RLS
Instead of managing hundreds of separate databases (operational nightmare) or relying solely on developers remembering `WHERE tenant_id = ?` (security risk):

1. Every tenant-owned table carries `tenant_id UUID NOT NULL REFERENCES tenants(id)`.
2. **PostgreSQL Row-Level Security (RLS)** is enabled on all tenant tables:
   ```sql
   ALTER TABLE buses ENABLE ROW LEVEL SECURITY;
   ALTER TABLE buses FORCE ROW LEVEL SECURITY;

   CREATE POLICY tenant_isolation ON buses
     USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID)
     WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::UUID);
   ```
3. **Connection Pool Safety (`PgPool`):**
   - Never use session-level `SET` on pooled connections (leaks tenant context to the next request!).
   - Always begin a transaction and use **`SET LOCAL`** (`set_config('app.current_tenant', tenant_id, true)`), which automatically clears when the transaction commits or rolls back.
   - Connect the API with a non-superuser role (`app_runtime`) that cannot bypass RLS; reserve the migration role for CI/CD migrations only.
4. **Cross-Tenant Marketplace Searches:**
   - For a shared passenger aggregator app searching across *all* verified transport companies, search queries run through a controlled read-only view/role (or explicit public-catalog table) returning only `published` trips, while company operations, passenger PII, and financials remain strictly isolated per tenant.

### 4.2 Tenant Resolution Strategies
The Rust `TenantResolver` middleware/extractor resolves the active tenant from:
1. **Authenticated JWT Claim** (`tenant_id` inside token for Operations & Crew).
2. **Custom Domain / Subdomain** (`Host: tickets.vipcoach.com` or `vipcoach.justtraveling.com`) for white-label tenant portals.
3. **Explicit Header** (`X-Tenant-Slug: vip-coach`) for multi-tenant mobile clients.

### 4.3 Per-Tenant Customization Capabilities

Each tenant has a typed configuration stored in `tenant_configs` (validated JSONB + indexed columns):

| Category | Customizable Settings |
|---|---|
| **Branding & White-Label** | Company name, logo URLs, primary/accent colors, custom domain, ticket header/footer notes, support phone/email |
| **Fleet & Seat Layouts** | Reusable seat-map templates (rows, columns, aisle positions, decks, window/aisle/sleeper tags, amenity icons like AC/Wi-Fi/USB) |
| **Booking & Hold Rules** | Seat hold TTL (e.g., 5–15 mins), max seats per transaction, advance booking horizon (days), ladies-only adjacency toggle |
| **Pricing & Fees** | Currency (`USD`, `GHS`, `NGN`, `KES`, `EUR`), tax/VAT %, seat-tier surcharges (e.g., +15% front row, +10% window), luggage fees |
| **Cancellation & Reschedule** | Tiered refund schedule (hours before departure → refund %), reschedule fee, wallet credit vs. source refund |
| **Operations & Safety** | Speeding alert threshold (`km/h`), route-deviation alert radius (`meters`), minimum driver rest gap between trips |
| **Payment Integrations** | Per-tenant payout bank/mobile-money details or tenant-owned Stripe/Paystack/Flutterwave keys (encrypted at rest with envelope AES-256-GCM) |

---

## 5. Detailed Feature Blueprint (3 Phases)

### Phase 1: Operations Side (Transport Company Admin & Dispatch)
* **Onboarding & RBAC:**
  * Tenant registration, KYC/verification, role definitions (`TENANT_OWNER`, `OPS_MANAGER`, `DISPATCHER`, `TERMINAL_AGENT`, `FINANCE_ADMIN`, `DRIVER`, `CONDUCTOR`).
* **Fleet & Seat Layout Management:**
  * Vehicle registry (plate number, VIN, model, year, AC/Wi-Fi/USB/toilet amenities, insurance & roadworthy expiry alerts, maintenance status).
  * Visual Seat Map JSON Designer: define grid dimensions (`rows x cols`), `deck` (1 or 2), `seat_type` (`window`, `aisle`, `middle`, `sleeper_lower`, `sleeper_upper`), `cell_type` (`seat`, `aisle`, `driver`, `door`, `stairs`, `restroom`), and `tier` (`standard`, `vip`, `extra_legroom`).
* **Stops, Routes & Dynamic Schedules:**
  * Stop registry with exact PostGIS coordinates, terminal bay/gate info, and boarding instructions.
  * Ordered `route_stops` with cumulative distance, standard travel time, and planned stop dwell time.
  * Recurring schedule templates (e.g., Mon/Wed/Fri 06:30 AM) that materialize concrete `trips` 30–90 days ahead, with one-off overrides (holiday extra buses, cancellations, bus swaps).
* **Ticketing, Terminal POS & Pricing:**
  * Base segment fare matrix (`stop_i -> stop_j`), promo codes, group discounts, and demand-based pricing rules.
  * Counter/POS booking endpoint for walk-in cash passengers + shift cash reconciliation reports.
  * Manual seat blocking (e.g., reserve seat 1–2 for relief crew or VIPs).
* **Live Dispatch Command Center:**
  * Real-time WebSocket map showing all active buses, live speed, current delay (`+12 min`), next stop ETA, passenger load (`38/45 boarded`), and automated alerts (speeding, off-route, lost GPS heartbeat, breakdown).
* **Staff & Driver Management:**
  * Assign primary driver, co-driver/relief driver, and conductor to trips; license/medical expiry reminders; driver hours-of-service tracking.

### Phase 2: Driver & Crew Side (On-Bus Mobile Companion)
* **Authentication & Shift Handover:**
  * Crew logs in and views assigned today/upcoming trips, vehicle assignment, and pre-departure inspection checklist (tires, brakes, lights, first-aid kit, fuel).
* **Offline-First Ticket Validation & Boarding:**
  * Pre-fetch encrypted trip manifest + tenant Ed25519 public key before departure.
  * Fast QR scan + fallback PNR/phone lookup.
  * Validations check:
    1. Cryptographic signature validity.
    2. Correct `trip_id` and boarding stop validity (`passenger.boarding_stop <= current_stop`).
    3. Duplicate scan prevention (already `BOARDED`).
  * Real-time headcount per stop (e.g., *"Stop 2 (Kumasi): 14 boarding, 6 alighting"*).
  * Sync queue pushes offline scans to backend with idempotency keys as soon as mobile data reconnects.
* **Live Location & Speed Telemetry:**
  * Background GPS stream (every **5–10s** when moving, **45–60s** when stationary at a terminal or speed = 0) sending: `lat`, `lon`, `speed_kmh`, `heading_deg`, `accuracy_m`, `recorded_at`, `battery_pct`.
  * Offline telemetry buffering on device (batch upload on reconnect so trip breadcrumb history has no gaps).
* **Navigation, Traffic & Accurate ETA:**
  * Crew sees traffic congestion ahead along the corridor, next stop ETA, schedule adherence indicator (`On Time` / `8 min behind`), and automated stop-arrival/departure state transitions (via geofence or one-tap confirm).
* **On-Road Incident & Emergency Reporting:**
  * One-tap delay reason broadcast (*Heavy Traffic*, *Mechanical Check*, *Police Checkpoint*, *Weather*) that automatically notifies waiting passengers down the line.
  * SOS / Breakdown trigger alerting Operations Dispatch with exact GPS pin so a rescue bus can be dispatched and passengers notified.

### Phase 3: Passenger Side (Web & Mobile Apps)
* **Discovery & Multi-Stop Search:**
  * Search by Origin City/Stop, Destination City/Stop, Date, Passenger Count, Return Trip, and Filters (departure window, operator rating, AC/Wi-Fi, price, direct vs. multi-stop).
* **Interactive Seat Selection (Window / Aisle / Tier):**
  * Renders the bus's exact multi-deck grid layout with clear visual indicators for **Window**, **Aisle**, **Middle**, **Extra Legroom**, **Available**, **Booked**, **Locked (by another user)**, and **Ladies-Only** (if enabled by tenant).
  * Shows exact segment availability (seat is free for your `From -> To` leg even if occupied later/earlier) and live countdown timer during checkout hold.
* **Checkout, Add-Ons & Payments:**
  * Passenger details (auto-filled from profile), optional extra luggage/parcel add-on, promo code application, travel protection/flexi-ticket toggle.
  * Multi-provider payment orchestration (Cards, Mobile Money, Apple/Google Pay, In-app Wallet) with webhook verification.
* **Digital Boarding Pass & Offline Access:**
  * Instant E-Ticket with signed QR code, PNR, seat number, boarding stop pin + Google Maps "Directions to Boarding Point", terminal bay, driver/bus plate info (released 1–2 hrs pre-departure).
  * Apple Wallet / Google Wallet pass export + PDF receipt/invoice.
* **Live Bus Tracking & Passenger ETA:**
  * Real-time bus marker moving smoothly on map (WebSocket stream), live speed indicator, traffic status, and **personalized ETA to the passenger's boarding stop** (pre-boarding) and **ETA to their destination stop** (on-board).
  * **"Share My Trip"**: Generate a tokenized public URL so family/friends can monitor arrival live.
* **Smart Alerts & Post-Trip:**
  * Automated Push/SMS/WhatsApp alerts: *"Your bus is 15 mins away from North Junction"*, *"Delay: +15 mins due to highway traffic"*, *"Arriving at your destination in 10 mins"*.
  * Self-service cancellation/rescheduling (according to tenant policy), trip history, e-invoices, star ratings & driver/bus reviews, and in-app SOS button.

---

## 6. Live Location, Speed, Traffic & Accurate ETA Engine

Relying on raw GPS speed alone fails when traffic starts 5 km ahead; relying solely on Google Routes API every 5 seconds is prohibitively expensive. **Just Traveling** uses a **3-Layer Hybrid ETA Pipeline**:

```text
[Driver/Crew Mobile App]
   │  (GPS: lat, lon, speed_kmh, heading, accuracy every 5-10s; adaptive 60s if idle)
   ▼
[Rust Telemetry Ingestion API / WS]
   │  1. Validate & filter noisy GPS (accuracy > 50m discarded)
   │  2. Compute EMA smoothed speed (alpha * v_now + (1-alpha) * v_prev)
   ├──► [Redis Live State]  ──► HSET trip:{id}:live {lat, lon, speed, heading, eta_json}
   │                        ──► PUBLISH trip:{id}:updates  ──► [WebSockets: Ops + Passengers]
   ├──► [Postgres Partitioned Telemetry] (Async batch insert every 15-30s for audit/replay)
   ▼
[Hybrid ETA Worker]
   ├─► Layer 1 (Every ping): PostGIS ST_LineLocatePoint snaps bus to route polyline
   │                         Calculates remaining distance D_rem to next stops
   ├─► Layer 2 (Every 90-120s or route deviation):
   │     Calls Google Maps Routes API (with TRAFFIC_AWARE_OPTIMAL)
   │     Stores corridor traffic factor & remaining road-time baseline in Redis
   └─► Layer 3 (Fusion Formula):
         ETA_stop = Now + TrafficAdjustedTravelTime(D_rem, v_ema, google_traffic_factor)
                        + Sum(PlannedDwellTime of intermediate stops)
```

### 6.1 ETA Calculation Details
1. **Map Progress & Deviation Check (PostGIS):**
   - Each route has a pre-computed `LineString` geometry (`route_geometry`).
   - `ST_LineLocatePoint(route_geometry, bus_point)` yields fractional progress `p ∈ [0.0, 1.0]`.
   - `ST_Distance` checks perpendicular distance from `route_geometry`. If `> 500m` for 2+ consecutive pings, emit an `OFF_ROUTE` alert to Operations and trigger an immediate Google Routes API recalculation.
2. **Smoothed Speed (Exponential Moving Average):**
   - Prevents sudden ETA jumps when a bus slows briefly for a speed bump:
     $$v_{\text{smooth}} = 0.3 \cdot v_{\text{gps}} + 0.7 \cdot v_{\text{prev}}$$
3. **Blended Speed / Traffic Fusion:**
   - Near-term leg (next 5–15 km): Weighted blend of `v_smooth` (actual current bus pace) and Google Routes API live traffic speed along the ahead polyline.
   - Far-term leg (>15 km): Driven primarily by **Google Routes API** live traffic duration + scheduled **stop dwell times** (e.g., +5 min per intermediate terminal stop, adjusted by historical dwell data).
4. **API Cost Optimization Rules:**
   - **Adaptive Frequency:** Do not call Google Routes API when `status != IN_TRANSIT` or when `speed == 0` at a scheduled stop.
   - **Corridor Caching:** If Bus B is 5 minutes behind Bus A on the same route segment, reuse Bus A's cached Google traffic segment factor (`TTL = 120s`).
   - **Optional Self-Hosted Fallback:** If scaling to thousands of buses, deploy **Valhalla / OSRM** for geometric snapping/base distances and reserve Google Routes API purely for congestion-heavy metro corridors and final arrival ETAs.

---

## 7. Core Database Schema & Multi-Segment Inventory

### 7.1 Entity-Relationship Overview

```text
tenants ──┬── tenant_configs
          ├── tenant_memberships ── users
          ├── buses ── seat_layouts ── seats (window / aisle / middle / deck)
          ├── stops (PostGIS GEOGRAPHY)
          ├── routes ── route_stops (ordered 1..N)
          ├── schedules ── trips ── trip_stops (planned vs ETA vs actual)
          │                  ├── seat_availability (trip_id + seat_id + segment_seq)
          │                  ├── bookings ── tickets (Ed25519 QR, boarding status)
          │                  └── telemetry_logs (partitioned by time)
          └── ledger_accounts ── ledger_entries (double-entry financials)
```

### 7.2 Key PostgreSQL DDL Blueprint

```sql
CREATE EXTENSION IF NOT EXISTS "pgcrypto";
CREATE EXTENSION IF NOT EXISTS "postgis";

-- 1. TENANTS & CUSTOMIZATION
CREATE TABLE tenants (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    slug            TEXT UNIQUE NOT NULL,
    name            TEXT NOT NULL,
    custom_domain   TEXT UNIQUE,
    status          TEXT NOT NULL DEFAULT 'ACTIVE', -- ACTIVE, SUSPENDED, ONBOARDING
    public_key_ed25519 BYTEA NOT NULL,              -- Verifies offline QR tickets
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE tenant_configs (
    tenant_id       UUID PRIMARY KEY REFERENCES tenants(id) ON DELETE CASCADE,
    currency        CHAR(3) NOT NULL DEFAULT 'USD',
    seat_hold_secs  INT NOT NULL DEFAULT 420,       -- 7 minutes default
    max_speed_kmh   INT NOT NULL DEFAULT 105,
    branding        JSONB NOT NULL DEFAULT '{}'::jsonb,
    refund_policy   JSONB NOT NULL DEFAULT '[]'::jsonb,
    pricing_rules   JSONB NOT NULL DEFAULT '{}'::jsonb,
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- 2. FLEET & CUSTOM SEAT LAYOUTS (Window / Aisle / Multi-deck)
CREATE TABLE seat_layouts (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       UUID NOT NULL REFERENCES tenants(id),
    name            TEXT NOT NULL,                  -- e.g., "45-Seater Executive 2+2"
    rows_count      INT NOT NULL,
    cols_count      INT NOT NULL,
    decks_count     INT NOT NULL DEFAULT 1,
    layout_meta     JSONB NOT NULL                  -- aisles, doors, driver, stairs
);

CREATE TABLE seats (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       UUID NOT NULL REFERENCES tenants(id),
    layout_id       UUID NOT NULL REFERENCES seat_layouts(id) ON DELETE CASCADE,
    seat_number     VARCHAR(10) NOT NULL,           -- e.g., "1A", "12B"
    deck            SMALLINT NOT NULL DEFAULT 1,
    row_idx         SMALLINT NOT NULL,
    col_idx         SMALLINT NOT NULL,
    seat_position   TEXT NOT NULL CHECK (seat_position IN ('WINDOW', 'AISLE', 'MIDDLE', 'SINGLE')),
    seat_tier       TEXT NOT NULL DEFAULT 'STANDARD', -- STANDARD, EXTRA_LEGROOM, VIP, SLEEPER
    price_multiplier NUMERIC(5,2) NOT NULL DEFAULT 1.00,
    is_bookable     BOOLEAN NOT NULL DEFAULT TRUE,
    UNIQUE (layout_id, seat_number)
);

CREATE TABLE buses (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       UUID NOT NULL REFERENCES tenants(id),
    layout_id       UUID NOT NULL REFERENCES seat_layouts(id),
    plate_number    TEXT NOT NULL,
    fleet_code      TEXT,
    amenities       TEXT[] NOT NULL DEFAULT '{}',   -- {'AC','WIFI','USB','TOILET'}
    status          TEXT NOT NULL DEFAULT 'ACTIVE', -- ACTIVE, MAINTENANCE, RETIRED
    UNIQUE (tenant_id, plate_number)
);

-- 3. STOPS, ROUTES & MULTI-STOP TRIPS
CREATE TABLE stops (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       UUID NOT NULL REFERENCES tenants(id),
    name            TEXT NOT NULL,
    city            TEXT NOT NULL,
    address         TEXT,
    location        GEOGRAPHY(Point, 4326) NOT NULL,
    geofence_radius_m INT NOT NULL DEFAULT 250
);
CREATE INDEX idx_stops_geo ON stops USING GIST (location);

CREATE TABLE routes (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       UUID NOT NULL REFERENCES tenants(id),
    code            TEXT NOT NULL,
    name            TEXT NOT NULL,
    route_geometry  GEOGRAPHY(LineString, 4326),    -- Planned highway polyline
    total_distance_km NUMERIC(8,2) NOT NULL
);

CREATE TABLE route_stops (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       UUID NOT NULL REFERENCES tenants(id),
    route_id        UUID NOT NULL REFERENCES routes(id) ON DELETE CASCADE,
    stop_id         UUID NOT NULL REFERENCES stops(id),
    stop_sequence   INT NOT NULL,                   -- 1, 2, 3, ... N
    distance_from_start_km NUMERIC(8,2) NOT NULL,
    offset_minutes  INT NOT NULL,                   -- Scheduled mins from departure
    dwell_minutes   INT NOT NULL DEFAULT 5,
    UNIQUE (route_id, stop_sequence)
);

CREATE TABLE trips (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       UUID NOT NULL REFERENCES tenants(id),
    route_id        UUID NOT NULL REFERENCES routes(id),
    bus_id          UUID NOT NULL REFERENCES buses(id),
    driver_id       UUID,
    conductor_id    UUID,
    departure_at    TIMESTAMPTZ NOT NULL,
    status          TEXT NOT NULL DEFAULT 'SCHEDULED', -- SCHEDULED, BOARDING, IN_TRANSIT, COMPLETED, CANCELLED
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE trip_stops (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       UUID NOT NULL REFERENCES tenants(id),
    trip_id         UUID NOT NULL REFERENCES trips(id) ON DELETE CASCADE,
    stop_id         UUID NOT NULL REFERENCES stops(id),
    stop_sequence   INT NOT NULL,
    planned_arrival TIMESTAMPTZ NOT NULL,
    planned_departure TIMESTAMPTZ NOT NULL,
    estimated_arrival TIMESTAMPTZ,                  -- Live updated by Hybrid ETA Engine
    actual_arrival  TIMESTAMPTZ,
    actual_departure TIMESTAMPTZ,
    UNIQUE (trip_id, stop_sequence)
);

-- 4. MULTI-SEGMENT INVENTORY ENGINE (Prevents Double-Booking)
-- For a trip with N stops, there are (N - 1) segments: seq 1 = Stop 1->2, seq 2 = Stop 2->3...
CREATE TABLE seat_availability (
    id              BIGSERIAL PRIMARY KEY,
    tenant_id       UUID NOT NULL REFERENCES tenants(id),
    trip_id         UUID NOT NULL REFERENCES trips(id) ON DELETE CASCADE,
    seat_id         UUID NOT NULL REFERENCES seats(id),
    segment_seq     INT NOT NULL,
    status          TEXT NOT NULL DEFAULT 'AVAILABLE' CHECK (status IN ('AVAILABLE', 'LOCKED', 'BOOKED')),
    hold_id         UUID,
    expires_at      TIMESTAMPTZ,
    UNIQUE (trip_id, seat_id, segment_seq)
);
CREATE INDEX idx_seat_avail_lookup ON seat_availability (trip_id, segment_seq, status);
CREATE INDEX idx_seat_avail_expiry ON seat_availability (expires_at) WHERE status = 'LOCKED';

-- 5. BOOKINGS & OFFLINE-VERIFIABLE TICKETS
CREATE TABLE bookings (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       UUID NOT NULL REFERENCES tenants(id),
    pnr             VARCHAR(12) UNIQUE NOT NULL,
    passenger_user_id UUID,
    trip_id         UUID NOT NULL REFERENCES trips(id),
    from_stop_seq   INT NOT NULL,
    to_stop_seq     INT NOT NULL,
    hold_id         UUID,
    status          TEXT NOT NULL DEFAULT 'PENDING_PAYMENT', -- PENDING_PAYMENT, CONFIRMED, CANCELLED, REFUNDED
    total_amount_minor BIGINT NOT NULL,             -- Store money in minor units (cents/pesewas)
    currency        CHAR(3) NOT NULL,
    channel         TEXT NOT NULL DEFAULT 'APP',    -- APP, WEB, TERMINAL_POS
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE tickets (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       UUID NOT NULL REFERENCES tenants(id),
    booking_id      UUID NOT NULL REFERENCES bookings(id) ON DELETE CASCADE,
    seat_id         UUID NOT NULL REFERENCES seats(id),
    passenger_name  TEXT NOT NULL,
    passenger_phone TEXT,
    qr_payload      TEXT NOT NULL,
    qr_signature    TEXT NOT NULL,                  -- Ed25519 signature for offline crew validation
    boarding_status TEXT NOT NULL DEFAULT 'ISSUED', -- ISSUED, BOARDED, ALIGHTED, NO_SHOW
    boarded_at      TIMESTAMPTZ,
    validated_by    UUID,
    offline_synced  BOOLEAN NOT NULL DEFAULT FALSE
);

-- 6. TELEMETRY HISTORY (Partitioned by recorded_at)
CREATE TABLE telemetry_logs (
    id              BIGSERIAL,
    tenant_id       UUID NOT NULL,
    trip_id         UUID NOT NULL,
    bus_id          UUID NOT NULL,
    location        GEOGRAPHY(Point, 4326) NOT NULL,
    speed_kmh       REAL NOT NULL,
    heading_deg     REAL,
    accuracy_m      REAL,
    recorded_at     TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (id, recorded_at)
) PARTITION BY RANGE (recorded_at);
```

### 7.3 Concurrency-Safe Seat Locking Flow (Rust + `sqlx`)
When a passenger locks Seat `1A` from Stop 1 to Stop 3 (covering `segment_seq IN (1, 2)`):
1. Begin transaction & apply `SET LOCAL app.current_tenant`.
2. `SELECT id, status, expires_at FROM seat_availability WHERE trip_id = $1 AND seat_id = $2 AND segment_seq >= $3 AND segment_seq < $4 FOR UPDATE`.
3. Verify `rows.len() == (to_stop_seq - from_stop_seq)` and every row is either `'AVAILABLE'` or `('LOCKED' AND expires_at <= NOW())`.
4. If valid, update all target rows to `status = 'LOCKED', hold_id = $hold_id, expires_at = NOW() + interval` and insert `PENDING_PAYMENT` booking.
5. If any row is `'BOOKED'` or actively `'LOCKED'`, rollback immediately and return `409 Conflict` (`Seat already held or booked`).

---

## 8. Rust Modular Monolith Project Structure

Start as a **Modular Monolith** inside a single Cargo workspace. This gives strict domain boundaries without microservice network overhead, while allowing telemetry or notifications to be extracted into standalone binaries later if needed.

```text
just-traveling-backend/
├── Cargo.toml                      # Workspace definition
├── docker-compose.yml              # Postgres 16 + PostGIS, Redis/Valkey, OSRM (optional)
├── migrations/                     # SQLx versioned migrations + RLS policies
├── crates/
│   ├── jt-core/                    # Shared types: TenantContext, Money, AppError, RBAC, Crypto (Ed25519/AES)
│   ├── jt-db/                      # PgPool setup, RLS transaction wrapper (with_tenant_tx), Redis client
│   ├── jt-ops/                     # Tenant onboarding, buses, seat layouts, routes, schedules, pricing, POS
│   ├── jt-booking/                 # Multi-segment search, seat locking, bookings, QR ticket signing, refunds
│   ├── jt-payments/                # Payment provider trait (Stripe/Paystack/MoMo), webhooks, double-entry ledger
│   ├── jt-telemetry/               # Crew GPS ingestion, EMA speed, PostGIS map-matching, Google Routes ETA, WS fanout
│   ├── jt-crew/                    # Crew shifts, offline manifest export, offline scan sync reconciliation, SOS
│   ├── jt-notifications/           # Push (FCM/APNs), SMS, WhatsApp, Email async workers
│   └── jt-api/                     # Main Axum HTTP/WebSocket server binary, OpenAPI (utoipa), background workers
└── tests/                          # Integration tests with testcontainers (RLS isolation & concurrent seat-lock tests)
```

---

## 9. API & Real-Time Event Surface

### 9.1 Operations (`/api/v1/ops/...`) — *Requires Tenant Staff JWT*
* `POST /tenants/config` — Update branding, hold TTL, refund tiers, speed thresholds.
* `POST /seat-layouts` & `POST /buses` — Create custom bus seat grids (window/aisle/sleeper) & register fleet.
* `POST /stops`, `POST /routes`, `POST /schedules/generate-trips` — Build corridors & materialize trips.
* `POST /pos/bookings` — Terminal agent cash/card walk-in ticketing.
* `GET /dispatch/fleet/live` — Snapshot + WebSocket `/ws/ops/fleet` for all active company buses, delays, and alerts.
* `GET /trips/{id}/manifest` — Export compliance passenger manifest.

### 9.2 Driver & Crew (`/api/v1/crew/...`) — *Requires Driver/Conductor JWT*
* `GET /trips/assigned` — Assigned upcoming trips + pre-departure checklist.
* `GET /trips/{id}/offline-manifest` — Signed manifest bundle for offline QR verification.
* `POST /tickets/validate` & `POST /tickets/sync-offline-scans` — Online scan or idempotent batch sync of offline scans.
* `POST /trips/{id}/telemetry` (or `/ws/crew/telemetry`) — Stream GPS + speed + heading.
* `POST /trips/{id}/stops/{seq}/status` — Mark `ARRIVED` / `DEPARTED` at stop.
* `POST /trips/{id}/incidents` — Broadcast traffic delay / mechanical breakdown / SOS.

### 9.3 Passengers (`/api/v1/public/...` & `/api/v1/passenger/...`)
* `GET /public/search?from=...&to=...&date=...` — Cross-tenant or white-label trip search.
* `GET /public/trips/{id}/seats?from_seq=1&to_seq=3` — Live seat map showing `window`/`aisle`, price, and segment availability.
* `POST /bookings/lock` — Lock selected seat(s) and start hold countdown timer.
* `POST /bookings/{id}/checkout` — Initiate payment session.
* `GET /passenger/bookings/{id}/pass` — Digital boarding pass + signed QR + Wallet links.
* `GET /public/track/{share_token}` & `WS /ws/trips/{id}/track` — Live bus location, speed, traffic status, and dynamic ETA.
* `POST /passenger/bookings/{id}/reschedule` & `POST /passenger/bookings/{id}/cancel` — Self-service policy-driven changes.

### 9.4 Webhooks (`/webhooks/payments/{provider}`)
* Signature-verified, idempotent endpoints transitioning `LOCKED` → `CONFIRMED` + emitting QR tickets + recording double-entry ledger credits.

---

## 10. Security, Reliability & Financial Integrity

1. **Double-Entry Financial Ledger:** Never just update a `wallet_balance` integer. Record immutable debit/credit rows (`passenger_payment` → `platform_commission` + `tenant_payable` → `tenant_payout`) so operator settlements are 100% auditable.
2. **Idempotency Keys:** Require `Idempotency-Key` headers on booking locks, payment confirmations, and offline crew scan syncs so flaky mobile networks never double-charge or double-board.
3. **Envelope Encryption for Tenant Secrets:** Encrypt operator-provided payment gateway API keys using a KMS master key / AES-256-GCM before storing in PostgreSQL.
4. **Rate Limiting & Anti-Scalping:** Apply `tower_governor` / Redis sliding-window rate limits on `/bookings/lock` per user/IP to prevent bots from hoarding seats.
5. **Automated RLS & Concurrency Tests:** Every CI run executes `testcontainers` integration tests verifying:
   - Tenant A cannot read/modify Tenant B's buses, manifests, or revenue.
   - 50 concurrent async tasks attempting to lock the same seat-segment result in **exactly 1 success and 49 clean `409 Conflict` responses**.

---

## 11. End-to-End Implementation Roadmap

### Milestone 0: Foundation & Infrastructure (Weeks 1–2)
- Initialize Cargo workspace (`jt-core`, `jt-db`, `jt-api`), Docker Compose (PostgreSQL 16 + PostGIS, Redis).
- Configure `sqlx` migrations, `app_runtime` DB role, RLS policies, and `with_tenant_tx` helper.
- Set up CI/CD (`cargo clippy`, `cargo test`, `sqlx prepare`), structured `tracing`, and OpenAPI (`utoipa`).

### Milestone 1: Multi-Tenancy, Fleet & Route Engine (Weeks 3–4)
- Tenant onboarding, config engine, JWT auth + RBAC extractors.
- Custom Seat Layout builder (`WINDOW`, `AISLE`, `MIDDLE`, multi-deck) & Bus registry.
- PostGIS Stop registry, ordered Routes (`LineString` geometry), Schedules, and Trip materialization job.

### Milestone 2: Multi-Segment Search, Locking & Payments (Weeks 5–7)
- Fast multi-segment trip search + Redis caching.
- Transactional seat locking (`SELECT ... FOR UPDATE`), hold expiration cleanup worker.
- Payment provider adapter + idempotent webhook processor + double-entry ledger.
- Ed25519 QR ticket signing + Terminal POS cash booking endpoint.

### Milestone 3: Crew Telemetry, Offline Boarding & Hybrid ETA (Weeks 8–10)
- Crew trip assignment, offline manifest bundle endpoint, and idempotent offline QR scan sync.
- High-throughput GPS + speed ingestion -> Redis live state + partitioned `telemetry_logs`.
- PostGIS map progress (`ST_LineLocatePoint`), EMA speed smoother, and **Google Maps Routes API** traffic-aware hybrid ETA worker with corridor caching.

### Milestone 4: Passenger Live Tracking, Notifications & Self-Service (Weeks 11–13)
- WebSocket / SSE fan-out for live bus tracking (Ops Dispatch + Passenger App + Public Share Link).
- Geofenced stop arrival/departure triggers & proactive Push/SMS/WhatsApp alerts.
- Policy-driven cancellations, refunds, rescheduling, luggage add-ons, and ratings/SOS.

### Milestone 5: Hardening, Load Testing & Launch (Weeks 14–16)
- Concurrency stress tests (double-booking chaos tests, 1,000+ concurrent GPS telemetry streams).
- Security audit (RLS penetration tests, webhook replay tests, rate-limit tuning).
- Production deployment (containerized Rust binary, managed Postgres+PostGIS, managed Redis, Prometheus/Grafana dashboards).
