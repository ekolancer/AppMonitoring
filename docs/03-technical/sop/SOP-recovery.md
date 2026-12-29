# Verify and restore backups

> Document type • Administrator and database operator procedure | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../../README.md) · [Glossary](../../glossary.md) · [Index](README.md) · [Administrator guide](../user-guide/administration.md) · [Troubleshooting](SOP-diagnosis.md)

## Identify the source

| Source | Procedure | Review point |
|---|---|---|
| AppMon archive and manifest | Maintenance CLI | Verify the new destination database |
| Historical NetWatch dump | Administrator UI when enabled | Review ready status before approving activation |

**Prerequisites** • Verify the source, a safe copy of active data, storage capacity, key availability, and maintenance authorization. Record the archive name, checksum, schema revision, operator, and time. Keep keys out of tickets.

## AppMon archives

**Before verifying encrypted archives**, mount the identity file in the maintenance container and set `APPMON_BACKUP_IDENTITY_FILE` to its absolute path inside the container. The [backend](../../../backend/src/backup.rs) requires a regular file no larger than 16 KiB outside both archive and copy directories with no group or public permissions. Base Compose does not mount this file. The maintenance profile sets `APPMON_MAINTENANCE=1`.

These examples assume the default project. For a named installation, use the same `-p` option on every command. For the lab, start each command with `docker compose -p appmon-lab --profile maintenance`.

1. Create a backup in the UI. Set ARCHIVE to the listed filename and confirm the project and volumes belong to the intended installation.
2. Run `docker compose --profile maintenance run --rm maintenance configured backup-verify "$ARCHIVE"`. Check valid, sha256, and schema_version. A false restore_performed value means the command only verified the file.
3. Stop if verification fails. Before an offline restore, stop writers, keep the source database reachable, and choose an unused destination name. It must begin with appmon_restore_, contain at most 63 characters, and use only lowercase ASCII letters, digits, and underscores.
4. In an approved recovery environment with a trusted archive and DESTINATION set, run `docker compose --profile maintenance run --rm maintenance configured backup-restore "$ARCHIVE" "$DESTINATION" --trusted-archive`.
5. Verify the schema, domain count, sample history, accounts, and readiness using an isolated connection. Obtain approval before switching production. On failure, retain the original database and record the error code. Installation-specific cutover procedure [TBD — confirm with team].

[restore_http](../../../backend/src/backup.rs) returns MAINTENANCE_REQUIRED to administrators. Native restore runs through the maintenance CLI.

## NetWatch dumps

In **Backup and recovery**, select one trusted .dump file up to 50 MiB. Confirm its origin and select **Check and restore**. Wait for checks in a separate database. At ready, compare the result with the source. Stop if they differ. Activation requires recent authentication and can replace the active data. After activation, wait for readiness, sign in with an account from the backup, and check both historical and new observations. Never repeat activation while status is activating.

Sources • [UI](../../../frontend/src/components/NetwatchRestore.jsx) · [API](../../../backend/src/netwatch_restore.rs) · [Worker](../../../backend/src/netwatch_restore_worker.rs) · [Compose](../../../compose.yaml)
