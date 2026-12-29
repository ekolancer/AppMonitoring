# UC-002 · Domain inventory

> Document type • Use case | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../../README.md) · [Glossary](../../glossary.md) · [Index](README.md) · [Module design](../../02-architecture/LLD/LLD-domain.md) · [API reference](../../03-technical/api-documentation.md)

**Actor** • Administrator. Decide which services participate in monitoring.

## Preconditions

Open Domain Management with an administrator account.

## Main flow

1. Submit a batch of 1–50 authorized domain names.
2. Normalize names, remove duplicates within the batch, and lock the configuration revision before applying changes.
3. Review accepted domains in the inventory.

## Exceptions and rules

Reject empty batches, more than 50 entries, or a request without administrator rights. See [FR-002](../SRS.md#fr-002) and [component C-002](../../02-architecture/HLD.md#c-002).
