# PDF export · reports

> Document type • Low-level design for developers | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../../README.md) · [Glossary](../../glossary.md) · [Index](README.md) · [Use case](../../01-requirements/use-cases/UC-008-reports.md) · [Schema](../database-schema.md)

## Code path

[backend/src/reports.rs](../../../backend/src/reports.rs#L1097) maps `GET /report/pdf` to [`monitoring`](../../../backend/src/reports.rs#L313). [Component C-008](../HLD.md#c-008) implements [FR-008](../../01-requirements/SRS.md#fr-008).

## Interaction

```mermaid
sequenceDiagram
    participant A as User
    participant R as Router
    participant M as reports
    A->>R: GET /report/pdf
    R->>M: monitoring
    alt Preconditions met
        M-->>A: PDF file
    else Request fails
        M-->>A: Error response
    end
```

## Expected behavior

Open PDF reports with an active session. Read stored observations and render them as PDF pages. Save AppMon-Monitoring.pdf.

**Edge cases.** If the request fails, inspect the error response before saving a file.

Related data • [check_history](../../01-requirements/data-dictionary.md#check_history).

[Module endpoints](../../03-technical/api-documentation.md#reports)

## Implementation and regression checks

The monitoring handler accepts a limit of 1–500 and uses 50 when omitted. [ReportsPage](../../../frontend/src/pages/ReportsPage.jsx) calls [exportPdf](../../../frontend/src/lib/api.js), which defaults to 100. Results sort by checked_at and then id, both descending. The query requests one extra row to detect additional matches. The renderer displays times in Asia/Jakarta and marks missing latency as unknown. See renderer_escapes_literals_has_correct_xref_and_repeats_page_headers for repeated AppMon page headers.
