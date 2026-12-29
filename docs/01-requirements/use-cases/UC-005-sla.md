# UC-005 · Service availability

> Document type • Use case | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../../README.md) · [Glossary](../../glossary.md) · [Index](README.md) · [Module design](../../02-architecture/LLD/LLD-sla.md) · [API reference](../../03-technical/api-documentation.md)

**Actor** • User. Compare measured availability with observation coverage.

## Preconditions

Open SLA & time-series and choose a domain and reporting period.

## Main flow

1. Request the domain summary.
2. Compare the result with observation coverage and incidents from the same period.
3. Identify which intervals have measured availability and which remain unknown.

## Exceptions and rules

If coverage is incomplete, label the gaps before drawing conclusions. See [FR-005](../SRS.md#fr-005) and [component C-005](../../02-architecture/HLD.md#c-005).
