# AppMon system requirements

> Document type • SRS for analysts and testers | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../README.md) · [Glossary](../glossary.md) · [Index](README.md) · [Business requirements](BRD.md) · [Architecture](../02-architecture/HLD.md)

## Scope

Eight workflows connect business needs to implementation and acceptance checks. Use isolated accounts and test data. The API catalog also covers settings, notifications, maintenance, security scans, and NetWatch imports.

### FR-001

**Account access · User.** Validate the credentials, create a session, and return a token with its expiration and account role. Check the current identity using /auth/me. On failure, discard the token. Ask the user to sign in again when the session expires.

[BR-001](BRD.md#br-001) · [UC-001](use-cases/UC-001-session.md) · [API contract](../03-technical/api-documentation.md#auth)

### FR-002

**Domain inventory · Administrator.** Normalize names, remove duplicates within the batch, and lock the configuration revision before applying changes. Review accepted domains in the inventory. Reject empty batches, more than 50 entries, or a request without administrator rights.

[BR-002](BRD.md#br-002) · [UC-002](use-cases/UC-002-domain.md) · [API contract](../03-technical/api-documentation.md#domains)

### FR-003

**On-demand checks · Administrator.** Store the job and return HTTP 202 with status_url. Track execution separately through /jobs/{job_id}. Read the latest observation once the job completes. If the response is lost, repeat the same request with the same key. Correct invalid timeout values before submitting a new job.

[BR-003](BRD.md#br-003) · [UC-003](use-cases/UC-003-checks.md) · [API contract](../03-technical/api-documentation.md#monitoring)

### FR-004

**Incident acknowledgement · User.** Lock the incident row, check its state, and record the account and time. Verify that the acknowledgement appears independently of service recovery. If another user has acknowledged the incident or the service has recovered, refresh the list. Preserve the existing acknowledgement.

[BR-004](BRD.md#br-004) · [UC-004](use-cases/UC-004-incidents.md) · [API contract](../03-technical/api-documentation.md#incidents)

### FR-005

**Service availability · User.** Compare the result with observation coverage and incidents from the same period. Identify which intervals have measured availability and which remain unknown. If coverage is incomplete, label the gaps before drawing conclusions.

[BR-005](BRD.md#br-005) · [UC-005](use-cases/UC-005-sla.md) · [API contract](../03-technical/api-documentation.md#analytics)

### FR-006

**AppMon backups · Administrator.** Track the job through /backup/status and list the archives after completion. Select the resulting archive for verification. On failure, check job status and free space. Follow the offline maintenance procedure to restore a native archive.

[BR-006](BRD.md#br-006) · [UC-006](use-cases/UC-006-backups.md) · [API contract](../03-technical/api-documentation.md#backup)

### FR-007

**WebShield findings · Linux agent.** Validate the event at the Hub and check the response on the agent. Review accepted findings in WebShield. When the Hub is unavailable, inspect the local queue. Check key status if the Hub denies access.

[BR-007](BRD.md#br-007) · [UC-007](use-cases/UC-007-agents.md) · [API contract](../03-technical/api-documentation.md#webshield)

### FR-008

**PDF export · User.** Read stored observations and render them as PDF pages. Save AppMon-Monitoring.pdf. If the request fails, inspect the error response before saving a file.

[BR-008](BRD.md#br-008) · [UC-008](use-cases/UC-008-reports.md) · [API contract](../03-technical/api-documentation.md#reports)

## Cross-cutting requirements

- **NFR-001** API readiness checks the schema and configuration with a two-second timeout. See [AppState](../../backend/src/app.rs).
- **NFR-002** Manual resubmission uses a request identity to retrieve an existing job. See [monitoring](../../backend/src/monitoring.rs).
- **NFR-003** API and background work have separate [database pools](../../backend/src/database.rs). Production latency objectives and contractual availability targets are [TBD — confirm with team].

## Traceability matrix

| Business need | Function | Use case | Design | API |
|---|---|---|---|---|
| [BR-001](BRD.md#br-001) | [FR-001](SRS.md#fr-001) | [UC-001](use-cases/UC-001-session.md) | [C-001](../02-architecture/HLD.md#c-001) · [auth](../02-architecture/LLD/LLD-session.md) | [POST /auth/login](../03-technical/api-documentation.md#auth) |
| [BR-002](BRD.md#br-002) | [FR-002](SRS.md#fr-002) | [UC-002](use-cases/UC-002-domain.md) | [C-002](../02-architecture/HLD.md#c-002) · [domains](../02-architecture/LLD/LLD-domain.md) | [POST /monitor/domains](../03-technical/api-documentation.md#domains) |
| [BR-003](BRD.md#br-003) | [FR-003](SRS.md#fr-003) | [UC-003](use-cases/UC-003-checks.md) | [C-003](../02-architecture/HLD.md#c-003) · [monitoring](../02-architecture/LLD/LLD-checks.md) | [POST /jobs/monitoring](../03-technical/api-documentation.md#monitoring) |
| [BR-004](BRD.md#br-004) | [FR-004](SRS.md#fr-004) | [UC-004](use-cases/UC-004-incidents.md) | [C-004](../02-architecture/HLD.md#c-004) · [incidents](../02-architecture/LLD/LLD-incidents.md) | [POST /incidents/{incident_id}/acknowledge](../03-technical/api-documentation.md#incidents) |
| [BR-005](BRD.md#br-005) | [FR-005](SRS.md#fr-005) | [UC-005](use-cases/UC-005-sla.md) | [C-005](../02-architecture/HLD.md#c-005) · [analytics](../02-architecture/LLD/LLD-sla.md) | [GET /sla/{domain}](../03-technical/api-documentation.md#analytics) |
| [BR-006](BRD.md#br-006) | [FR-006](SRS.md#fr-006) | [UC-006](use-cases/UC-006-backups.md) | [C-006](../02-architecture/HLD.md#c-006) · [backup](../02-architecture/LLD/LLD-backups.md) | [POST /backup](../03-technical/api-documentation.md#backup) |
| [BR-007](BRD.md#br-007) | [FR-007](SRS.md#fr-007) | [UC-007](use-cases/UC-007-agents.md) | [C-007](../02-architecture/HLD.md#c-007) · [webshield](../02-architecture/LLD/LLD-agents.md) | [POST /v2/webshield/results](../03-technical/api-documentation.md#webshield) |
| [BR-008](BRD.md#br-008) | [FR-008](SRS.md#fr-008) | [UC-008](use-cases/UC-008-reports.md) | [C-008](../02-architecture/HLD.md#c-008) · [reports](../02-architecture/LLD/LLD-reports.md) | [GET /report/pdf](../03-technical/api-documentation.md#reports) |
