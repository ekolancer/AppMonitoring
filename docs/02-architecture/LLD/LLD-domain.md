# Domain inventory · domains

> Document type • Low-level design for developers | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../../README.md) · [Glossary](../../glossary.md) · [Index](README.md) · [Use case](../../01-requirements/use-cases/UC-002-domain.md) · [Schema](../database-schema.md)

## Code path

[backend/src/domains.rs](../../../backend/src/domains.rs#L1051) maps `POST /monitor/domains` to [`add`](../../../backend/src/domains.rs#L199). [Component C-002](../HLD.md#c-002) implements [FR-002](../../01-requirements/SRS.md#fr-002).

## Interaction

```mermaid
sequenceDiagram
    participant A as Administrator
    participant R as Router
    participant M as domains
    A->>R: POST /monitor/domains
    R->>M: add
    alt Preconditions met
        M-->>A: Inventory update
    else Request fails
        M-->>A: Error response
    end
```

## Expected behavior

Open Domain Management with an administrator account. Normalize names, remove duplicates within the batch, and lock the configuration revision before applying changes. Review accepted domains in the inventory.

**Edge cases.** Reject empty batches, more than 50 entries, or a request without administrator rights.

Related data • [monitored_domains](../../01-requirements/data-dictionary.md#monitored_domains) · [config_state](../../01-requirements/data-dictionary.md#config_state).

[Module endpoints](../../03-technical/api-documentation.md#domains)

## Implementation and regression checks

add collects normalized names in a BTreeSet. The transaction locks config_state before individual domain rows. It skips managed entries that are already active in the inventory. Reactivating an archived entry changes its generation. The limit of 1,000 counts identities with no retired_at timestamp. Exceeding it returns DOMAIN_LIMIT_REACHED. Verify lifecycle and audit records after reactivation.
