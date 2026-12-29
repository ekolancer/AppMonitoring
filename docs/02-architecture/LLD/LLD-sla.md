# Service availability · analytics

> Document type • Low-level design for developers | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../../README.md) · [Glossary](../../glossary.md) · [Index](README.md) · [Use case](../../01-requirements/use-cases/UC-005-sla.md) · [Schema](../database-schema.md)

## Code path

[backend/src/analytics.rs](../../../backend/src/analytics.rs#L2452) maps `GET /sla/{domain}` to [`one`](../../../backend/src/analytics.rs#L1316). [Component C-005](../HLD.md#c-005) implements [FR-005](../../01-requirements/SRS.md#fr-005).

## Interaction

```mermaid
sequenceDiagram
    participant A as User
    participant R as Router
    participant M as analytics
    A->>R: GET /sla/{domain}
    R->>M: one
    alt Preconditions met
        M-->>A: Availability summary
    else Request fails
        M-->>A: Error response
    end
```

## Expected behavior

Open SLA & time-series and choose a domain and reporting period. Compare the result with observation coverage and incidents from the same period. Identify which intervals have measured availability and which remain unknown.

**Edge cases.** If coverage is incomplete, label the gaps before drawing conclusions.

Related data • [check_history](../../01-requirements/data-dictionary.md#check_history) · [monitor_incidents](../../01-requirements/data-dictionary.md#monitor_incidents) · [monitor_sla_target_versions](../../01-requirements/data-dictionary.md#monitor_sla_target_versions).

[Module endpoints](../../03-technical/api-documentation.md#analytics)

## Implementation and regression checks

month_period starts at midnight on the first day of the month in Asia/Jakarta and ends at the next month boundary or the current time, whichever comes first. It accepts years 1970–2200 and months 1–12 and requires a positive interval. Coverage equals known time divided by eligible time. Inspect eligible_windows and included_seconds for maintenance exclusions. See coverage_gaps_split_around_known_time_maintenance_and_pause.
