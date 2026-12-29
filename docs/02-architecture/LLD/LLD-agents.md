# WebShield findings · webshield

> Document type • Low-level design for developers | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../../README.md) · [Glossary](../../glossary.md) · [Index](README.md) · [Use case](../../01-requirements/use-cases/UC-007-agents.md) · [Schema](../database-schema.md)

## Code path

[backend/src/webshield.rs](../../../backend/src/webshield.rs#L899) maps `POST /v2/webshield/results` to [`ingest_v2`](../../../backend/src/webshield.rs#L434). [Component C-007](../HLD.md#c-007) implements [FR-007](../../01-requirements/SRS.md#fr-007).

## Interaction

```mermaid
sequenceDiagram
    participant A as Linux agent
    participant R as Router
    participant M as webshield
    A->>R: POST /v2/webshield/results
    R->>M: ingest_v2
    alt Preconditions met
        M-->>A: Event response
    else Request fails
        M-->>A: Error response
    end
```

## Expected behavior

Register the agent and provide its key and approved watch roots. Validate the event at the Hub and check the response on the agent. Review accepted findings in WebShield.

**Edge cases.** When the Hub is unavailable, inspect the local queue. Check key status if the Hub denies access.

Related data • [agents](../../01-requirements/data-dictionary.md#agents) · [scan_results](../../01-requirements/data-dictionary.md#scan_results).

[Module endpoints](../../03-technical/api-documentation.md#webshield)

## Implementation and regression checks

ingest_v2 passes Event to ingest_inner with v2 validation enabled. normalize_event requires event_id and observed_at. Timestamps may be at most five minutes ahead. file_content requires file_size and file_hash. deleted and unreadable require a score of zero and no hash. Scores 0–39, 40–59, 60–79, and 80–100 map to low, medium, high, and critical. Test scores 39 and 40 and replay the same event ID.
