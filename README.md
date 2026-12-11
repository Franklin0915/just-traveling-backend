# Just Traveling Backend

A multi-tenant, high-concurrency **Intercity Bus Operations, Crew Telemetry, and Passenger Ticketing Backend** built with **Rust (`axum` + `sqlx`)** and **PostgreSQL (+ PostGIS & Redis)**.

## Core Pillars

1. **Operations (Transport Companies)** — Multi-tenant fleet management, custom bus seat-map layouts (window/aisle/sleeper/decks), multi-stop routes, dynamic pricing, crew scheduling, live fleet dispatch, and financial settlement ledgers.
2. **Driver & Crew (On-Bus Mobile)** — Offline-first cryptographically signed QR ticket validation (`Ed25519`), live GPS + speed telemetry streaming, hybrid traffic-aware ETA calculation (Google Maps Routes API + GPS EMA speed), and stop/incident management.
3. **Passengers (Web & Mobile)** — Multi-segment route search, interactive seat selection with real-time locking (`SELECT ... FOR UPDATE`), digital boarding passes, live bus tracking via WebSockets, and self-service management.

## Documentation

- **[SYSTEM_PLAN.md](./SYSTEM_PLAN.md)** — Complete end-to-end architecture blueprint, gap analysis & modern intercity feature research, multi-tenant RLS design, database schema, ETA/telemetry pipeline, and roadmap.

## Workspace Structure

```text
├── crates/
│   ├── jt-core       # Errors, JWT auth, RBAC roles, Argon2, Ed25519 offline QR signing
│   ├── jt-db         # Postgres/Redis connection pools + transaction-scoped RLS helper
│   ├── jt-ops        # Tenant onboarding, configs, seat layouts, buses, stops, routes, trips
│   ├── jt-booking    # Multi-segment search, seat locking, confirmation, ticket validation
│   ├── jt-telemetry  # GPS/speed ingestion, EMA smoother, Google Routes hybrid ETA, WS feed
│   └── jt-api        # Axum HTTP + WebSocket server, OpenAPI docs (/docs), lock reaper
├── migrations/       # PostgreSQL + PostGIS + RLS SQL migrations
├── scripts/          # DB role initialization script (app_runtime non-superuser)
└── docker-compose.yml
```

## Quick Start

1. Copy `.env.example` to `.env` and configure secrets (`JWT_SECRET`, `GOOGLE_ROUTES_API_KEY`).
2. Start PostgreSQL (PostGIS) and Redis:
   ```bash
   docker compose up -d
   ```
3. Run migrations (against `DATABASE_MIGRATE_URL`, e.g. with `sqlx migrate run`).
4. Run the API server:
   ```bash
   cargo run -p jt-api
   ```
5. Open interactive API docs at `http://localhost:8080/docs`.
