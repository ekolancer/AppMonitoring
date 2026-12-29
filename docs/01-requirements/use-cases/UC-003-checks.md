# UC-003 · On-demand checks

> Document type • Use case | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../../README.md) · [Glossary](../../glossary.md) · [Index](README.md) · [Module design](../../02-architecture/LLD/LLD-checks.md) · [API reference](../../03-technical/api-documentation.md)

**Actor** • Administrator. Check the current state of a service before its next scheduled observation.

## Preconditions

Select a managed, active domain that is not paused.

## Main flow

1. Request a check with an idempotency key.
2. Store the job and return HTTP 202 with status_url. Track execution separately through /jobs/{job_id}.
3. Read the latest observation once the job completes.

## Exceptions and rules

If the response is lost, repeat the same request with the same key. Correct invalid timeout values before submitting a new job. See [FR-003](../SRS.md#fr-003) and [component C-003](../../02-architecture/HLD.md#c-003).
