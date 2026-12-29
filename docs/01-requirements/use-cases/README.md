# Use cases

> Document type • Section index | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../../README.md) · [Glossary](../../glossary.md)

Identify the actor, then follow the requirement and design links in each scenario.

```mermaid
flowchart LR
    U[User] --> A[Sign in]
    U --> I[Acknowledge incident]
    U --> S[Review SLA and reports]
    D[Administrator] --> T[Manage domains]
    D --> P[Request checks]
    D --> B[Create backups]
    G[Linux agent] --> W[Submit findings]
```

- [UC-001 · Account access](UC-001-session.md) — Restrict access to authenticated accounts and enforce assigned roles.
- [UC-002 · Domain inventory](UC-002-domain.md) — Decide which services participate in monitoring.
- [UC-003 · On-demand checks](UC-003-checks.md) — Check the current state of a service before its next scheduled observation.
- [UC-004 · Incident acknowledgement](UC-004-incidents.md) — Show who has taken responsibility for a reported outage.
- [UC-005 · Service availability](UC-005-sla.md) — Compare measured availability with observation coverage.
- [UC-006 · AppMon backups](UC-006-backups.md) — Keep a verifiable copy of application data for recovery.
- [UC-007 · WebShield findings](UC-007-agents.md) — Store file observations for review by operators.
- [UC-008 · PDF export](UC-008-reports.md) — Share monitoring summaries outside the application.
