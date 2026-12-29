# On-demand checks · monitoring

> Document type • Low-level design for developers | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../../README.md) · [Glossary](../../glossary.md) · [Index](README.md) · [Use case](../../01-requirements/use-cases/UC-003-checks.md) · [Schema](../database-schema.md)

## Code path

[backend/src/monitoring.rs](../../../backend/src/monitoring.rs#L898) maps `POST /jobs/monitoring` to [`canonical`](../../../backend/src/monitoring.rs#L690). [Component C-003](../HLD.md#c-003) implements [FR-003](../../01-requirements/SRS.md#fr-003).

## Interaction

```mermaid
sequenceDiagram
    participant A as Administrator
    participant R as Router
    participant M as monitoring
    A->>R: POST /jobs/monitoring
    R->>M: canonical
    alt Preconditions met
        M-->>A: HTTP 202 and status URL
    else Request fails
        M-->>A: Error response
    end
```

## Expected behavior

Select a managed, active domain that is not paused. Store the job and return HTTP 202 with status_url. Track execution separately through /jobs/{job_id}. Read the latest observation once the job completes.

**Edge cases.** If the response is lost, repeat the same request with the same key. Correct invalid timeout values before submitting a new job.

Related data • [jobs](../../01-requirements/data-dictionary.md#jobs) · [monitor_job_attempts](../../01-requirements/data-dictionary.md#monitor_job_attempts) · [monitor_latest_results](../../01-requirements/data-dictionary.md#monitor_latest_results) · [check_history](../../01-requirements/data-dictionary.md#check_history).

[Module endpoints](../../03-technical/api-documentation.md#monitoring)

## Implementation and regression checks

canonical passes Submit to submit_with_mode. normalize checks the count before deduplication. replay_submission compares payload digests and returns JOB_PAYLOAD_CONFLICT if a reused key has a different payload. One target produces a standalone job. Multiple targets produce a parent and one child per host. An unknown target can receive a managed=false identity without joining the schedule. Inspect lease_until when tracing claim, renew_lease, and reclaim_expired.
