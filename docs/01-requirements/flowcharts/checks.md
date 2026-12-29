# Manual and scheduled checks

> Document type • Process diagrams | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../../README.md) · [Glossary](../../glossary.md) · [Index](README.md) · [Requirements](../SRS.md) · [User guide](../../03-technical/user-guide/monitoring.md)

## Submission and execution

```mermaid
flowchart TD
  A[Administrator submits targets] --> B{Valid role and input?}
  B -->|No| C[Show error]
  B -->|Yes| D{Existing request?}
  D -->|Yes| E{Same payload?}
  E -->|Yes| F[Return existing job]
  E -->|No| G[Report key conflict]
  D -->|No| H[Store eligible jobs]
  I[Scheduled check due] --> H
  H --> J[Worker claims a lease]
  J --> K{Target still eligible?}
  K -->|Yes| L[Check target]
  K -->|No| M[Stop obsolete job]
  L --> N[Commit result]
  N --> O[Read updated summary and observation time]
```

A lease grants a worker temporary rights to process a job. Manual and scheduled checks share a queue. See [submit_with_mode, enqueue_due, claim, and reclaim_expired](../../../backend/src/monitoring.rs). HTTP 202 confirms acceptance of a manual job.

## Incident follow-up

```mermaid
flowchart TD
  A[Select incident] --> B{Already acknowledged?}
  B -->|Yes| C[Read existing acknowledgement]
  B -->|No| D{Already recovered?}
  D -->|Yes| E[Review incident history]
  D -->|No| F[Record actor and time]
  F --> G[Write audit event and commit]
```

[acknowledge](../../../backend/src/incidents.rs) locks the incident before checking both states. Two users who opened the same screen can therefore receive different outcomes.
