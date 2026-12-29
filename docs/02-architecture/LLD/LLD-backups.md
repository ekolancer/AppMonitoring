# AppMon backups · backup

> Document type • Low-level design for developers | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../../README.md) · [Glossary](../../glossary.md) · [Index](README.md) · [Use case](../../01-requirements/use-cases/UC-006-backups.md) · [Schema](../database-schema.md)

## Code path

[backend/src/backup.rs](../../../backend/src/backup.rs#L1099) maps `POST /backup` to [`submit`](../../../backend/src/backup.rs#L794). [Component C-006](../HLD.md#c-006) implements [FR-006](../../01-requirements/SRS.md#fr-006).

## Interaction

```mermaid
sequenceDiagram
    participant A as Administrator
    participant R as Router
    participant M as backup
    A->>R: POST /backup
    R->>M: submit
    alt Preconditions met
        M-->>A: Backup job
    else Request fails
        M-->>A: Error response
    end
```

## Expected behavior

Confirm that backups are enabled and storage is available. Track the job through /backup/status and list the archives after completion. Select the resulting archive for verification.

**Edge cases.** On failure, check job status and free space. Follow the offline maintenance procedure to restore a native archive.

Related data • [backup_artifacts](../../01-requirements/data-dictionary.md#backup_artifacts) · [backup_log](../../01-requirements/data-dictionary.md#backup_log).

[Module endpoints](../../03-technical/api-documentation.md#backup)

## Implementation and regression checks

submit rejects requests when backups are disabled. The body must be empty or an empty JSON object. Trace the job through claim_job, process_next, and finish_job. verify_file checks the manifest and archive. For encrypted archives, private_identity validates the separate identity file before decryption. decode_archive uses pg_restore to check readability without writing to a database. Test an archive modified after manifest creation.
