# UC-006 · AppMon backups

> Document type • Use case | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../../README.md) · [Glossary](../../glossary.md) · [Index](README.md) · [Module design](../../02-architecture/LLD/LLD-backups.md) · [API reference](../../03-technical/api-documentation.md)

**Actor** • Administrator. Keep a verifiable copy of application data for recovery.

## Preconditions

Confirm that backups are enabled and storage is available.

## Main flow

1. Request a backup from Backup and recovery.
2. Track the job through /backup/status and list the archives after completion.
3. Select the resulting archive for verification.

## Exceptions and rules

On failure, check job status and free space. Follow the offline maintenance procedure to restore a native archive. See [FR-006](../SRS.md#fr-006) and [component C-006](../../02-architecture/HLD.md#c-006).
