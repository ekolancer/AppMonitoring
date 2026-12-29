# System architecture

> Document type • High-level design for engineering teams | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../README.md) · [Glossary](../glossary.md) · [Index](README.md) · [Walkthrough](../03-technical/system-architecture.md) · [Integrations](api-integration.md) · [Schema](database-schema.md) · [Deployment](../03-technical/deployment-guide.md)

## System context and process boundaries

```mermaid
flowchart LR
    Browser -->|HTTP or HTTPS| N[Nginx and React]
    A[Linux agent] -->|API v2| N
    N -->|/api/| API[Axum port 8000]
    subgraph Rust
      API --> P[API pool]
      W[Tokio workers] --> Q[Worker pool]
      M[Metrics port 9000]
    end
    P --> DB[(PostgreSQL 16)]
    Q --> DB
    W --> T[Managed domains]
    W --> G[Telegram]
    W --> B[(Backup volume)]
    W --> H[Optional heartbeat]
```

The [Cargo workspace](../../Cargo.toml) contains the backend, migration bundle, and agent. The [appmon-ui frontend](../../frontend/package.json) is version 2.4.0 and uses React 19 and Vite 8.0.0-beta.15. The [backend](../../backend/Cargo.toml) uses Rust 2024, Tokio for asynchronous tasks, Axum for HTTP, and SQLx for PostgreSQL. The [database image](../../deploy/production/Dockerfile.db) installs TimescaleDB 2.17.2.

[main.rs](../../backend/src/main.rs) starts monitoring, alert delivery, alert jobs, security scans, backups, storage forecasts, heartbeats, and result revision tracking in the same process. Restarting the backend interrupts those tasks. [AppState](../../backend/src/app.rs) shares a cancellation signal and separates the API and worker connection pools when a worker pool is available. Metrics use a separate listener.

## Deployment and consistency

Compose starts config-init, db, setup, backend, and frontend in dependency order. The WebShield agent runs separately. The [SQLx migrator](../../backend/migration-bundle/lib.rs) embeds migrations at build time, so rebuild Rust after migration changes. The [schedule index](../../backend/migrations/0006_phase5_query_guards.sql) prevents duplicate scheduled slots. The [incident index](../../backend/migrations/0005_scheduler_incidents_outbox.sql) allows one open incident per domain. PostgreSQL persists the queue so checks and deliveries can finish after the HTTP response.

## Workflow components

### C-001

**Account access.** Validate the credentials, create a session, and return a token with its expiration and account role. [Module design](LLD/LLD-session.md) · [UC-001](../01-requirements/use-cases/UC-001-session.md)

### C-002

**Domain inventory.** Normalize names, remove duplicates within the batch, and lock the configuration revision before applying changes. [Module design](LLD/LLD-domain.md) · [UC-002](../01-requirements/use-cases/UC-002-domain.md)

### C-003

**On-demand checks.** Store the job and return HTTP 202 with status_url. Track execution separately through /jobs/{job_id}. [Module design](LLD/LLD-checks.md) · [UC-003](../01-requirements/use-cases/UC-003-checks.md)

### C-004

**Incident acknowledgement.** Lock the incident row, check its state, and record the account and time. [Module design](LLD/LLD-incidents.md) · [UC-004](../01-requirements/use-cases/UC-004-incidents.md)

### C-005

**Service availability.** Compare the result with observation coverage and incidents from the same period. [Module design](LLD/LLD-sla.md) · [UC-005](../01-requirements/use-cases/UC-005-sla.md)

### C-006

**AppMon backups.** Track the job through /backup/status and list the archives after completion. [Module design](LLD/LLD-backups.md) · [UC-006](../01-requirements/use-cases/UC-006-backups.md)

### C-007

**WebShield findings.** Validate the event at the Hub and check the response on the agent. [Module design](LLD/LLD-agents.md) · [UC-007](../01-requirements/use-cases/UC-007-agents.md)

### C-008

**PDF export.** Read stored observations and render them as PDF pages. [Module design](LLD/LLD-reports.md) · [UC-008](../01-requirements/use-cases/UC-008-reports.md)
