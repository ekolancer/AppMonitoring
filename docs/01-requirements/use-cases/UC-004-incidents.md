# UC-004 · Incident acknowledgement

> Document type • Use case | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../../README.md) · [Glossary](../../glossary.md) · [Index](README.md) · [Module design](../../02-architecture/LLD/LLD-incidents.md) · [API reference](../../03-technical/api-documentation.md)

**Actor** • User. Show who has taken responsibility for a reported outage.

## Preconditions

Open Incidents and alerts and select an open, unacknowledged incident.

## Main flow

1. Confirm acknowledgement.
2. Lock the incident row, check its state, and record the account and time.
3. Verify that the acknowledgement appears independently of service recovery.

## Exceptions and rules

If another user has acknowledged the incident or the service has recovered, refresh the list. Preserve the existing acknowledgement. See [FR-004](../SRS.md#fr-004) and [component C-004](../../02-architecture/HLD.md#c-004).
