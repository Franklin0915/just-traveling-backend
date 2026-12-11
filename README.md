# Just Traveling Backend

A multi-tenant, high-concurrency **Intercity Bus Operations, Crew Telemetry, and Passenger Ticketing Backend** built with **Rust** and **PostgreSQL (+ PostGIS & Redis)**.

## Core Pillars

1. **Operations (Transport Companies)** — Multi-tenant fleet management, custom bus seat-map layouts (window/aisle/sleeper/decks), multi-stop routes, dynamic pricing, crew scheduling, live fleet dispatch, and financial settlement ledgers.
2. **Driver & Crew (On-Bus Mobile)** — Offline-first cryptographically signed QR ticket validation, live GPS + speed telemetry streaming, hybrid traffic-aware ETA calculation (Google Maps Routes API + GPS dead reckoning), and stop/incident management.
3. **Passengers (Web & Mobile)** — Multi-segment route search, interactive seat selection with real-time locking, omnichannel payments, digital boarding passes, live bus tracking with dynamic ETAs, trip sharing, and self-service rescheduling/refunds.

## Documentation

- **[SYSTEM_PLAN.md](./SYSTEM_PLAN.md)** — Complete end-to-end architecture blueprint, gap analysis & modern intercity feature research, Rust + PostgreSQL + PostGIS tech stack, multi-tenant RLS design, database schema, ETA/telemetry pipeline, API surface, and phased implementation roadmap.

## Target Tech Stack

- **Language & Runtime:** Rust (`tokio`)
- **API & Realtime:** `axum`, `tower`, `tower-http`, WebSockets / SSE
- **Database:** PostgreSQL 16+ (`sqlx`, `PostGIS`, Row-Level Security, Partitioned Telemetry)
- **Cache, Locks & Pub/Sub:** Redis / Valkey
- **Routing & Live Traffic:** Google Maps Platform (Routes API + Roads API) paired with self-hosted PostGIS/OSRM/Valhalla cost optimization
- **Offline Boarding Security:** `ed25519-dalek` signed QR payloads
