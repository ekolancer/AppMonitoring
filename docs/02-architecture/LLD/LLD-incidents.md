# Incident acknowledgement · incidents

> Document type • Low-level design for developers | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../../README.md) · [Glossary](../../glossary.md) · [Index](README.md) · [Use case](../../01-requirements/use-cases/UC-004-incidents.md) · [Schema](../database-schema.md)

## Code path

[backend/src/incidents.rs](../../../backend/src/incidents.rs#L772) maps `POST /incidents/{incident_id}/acknowledge` to [`acknowledge`](../../../backend/src/incidents.rs#L268). [Component C-004](../HLD.md#c-004) implements [FR-004](../../01-requirements/SRS.md#fr-004).

## Interaction

```mermaid
sequenceDiagram
    participant A as User
    participant R as Router
    participant M as incidents
    A->>R: POST /incidents/{incident_id}/acknowledge
    R->>M: acknowledge
    alt Preconditions met
        M-->>A: Acknowledgement details
    else Request fails
        M-->>A: Error response
    end
```

## Expected behavior

Open Incidents and alerts and select an open, unacknowledged incident. Lock the incident row, check its state, and record the account and time. Verify that the acknowledgement appears independently of service recovery.

**Edge cases.** If another user has acknowledged the incident or the service has recovered, refresh the list. Preserve the existing acknowledgement.

Related data • [monitor_incidents](../../01-requirements/data-dictionary.md#monitor_incidents) · [audit_events](../../01-requirements/data-dictionary.md#audit_events).

[Module endpoints](../../03-technical/api-documentation.md#incidents)

## Implementation and regression checks

acknowledge uses SELECT FOR UPDATE with the incident UUID. A missing row returns not_found. The handler checks INCIDENT_ALREADY_ACKNOWLEDGED before INCIDENT_ALREADY_RECOVERED. One transaction writes acknowledged_by_user_id, acknowledged_by, acknowledged_at, and an incident.acknowledge audit entry. Test two simultaneous requests and verify that only the first acknowledgement persists.
