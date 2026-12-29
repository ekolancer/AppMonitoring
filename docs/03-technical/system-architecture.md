# From a click to a check result

> Document type • Developer walkthrough | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../README.md) · [Glossary](../glossary.md) · [Index](README.md) · [High-level design](../02-architecture/HLD.md) · [Local setup](deployment-guide.md)

## Why can the dashboard load before a result changes?

Nginx serves the application while the backend runs checks independently. Loading the page, accepting a job, and observing the target are separate events.

```mermaid
sequenceDiagram
    participant U as Dashboard
    participant A as API
    participant D as PostgreSQL
    participant W as Worker
    U->>A: POST /jobs/monitoring
    A->>D: Store jobs
    A-->>U: 202 and status_url
    W->>D: Claim a job under a lease
    W->>W: Check the domain
    W->>D: Commit results
    U->>A: GET /monitor/results/summary
    A->>D: Read summary
    A-->>U: Stored observations
```

## Follow the code

1. [App.jsx](../../frontend/src/App.jsx) selects a page. [AuthContext](../../frontend/src/context/AuthContext.jsx) manages the session and reauthentication dialog.
2. The [HTTP client](../../frontend/src/lib/api.js) applies the token, path prefix, and metadata cache. [Nginx](../../frontend/nginx-appmon.conf) forwards requests.
3. The [router](../../backend/src/app.rs) combines modules and assigns request IDs. [Monitoring](../../backend/src/monitoring.rs) handles submission, scheduling, claims, and expired leases.
4. [History](../../backend/src/history.rs) serves summaries and revision events. Review the [monitoring tests](../../backend/tests/monitoring.rs) before changing behavior.
5. For schema changes, start with the [migrations](../../backend/migrations). Update the dictionary, ERD, and SQL schema together.
