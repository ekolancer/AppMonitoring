# UC-008 · PDF export

> Document type • Use case | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../../README.md) · [Glossary](../../glossary.md) · [Index](README.md) · [Module design](../../02-architecture/LLD/LLD-reports.md) · [API reference](../../03-technical/api-documentation.md)

**Actor** • User. Share monitoring summaries outside the application.

## Preconditions

Open PDF reports with an active session.

## Main flow

1. Select the monitoring report.
2. Read stored observations and render them as PDF pages.
3. Save AppMon-Monitoring.pdf.

## Exceptions and rules

If the request fails, inspect the error response before saving a file. See [FR-008](../SRS.md#fr-008) and [component C-008](../../02-architecture/HLD.md#c-008).
