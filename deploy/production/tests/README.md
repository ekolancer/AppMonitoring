# Production regression tests

The production runtime and deployment path do not require Python. Python and Node in this tests directory are developer-side harnesses only.

Use setup-ui-fixture.py with a disposable empty local appmon-prod namespace and APPMON_UI_TEST_ROOT. It runs the actual Compose initializer/setup and stores temporary test credentials privately. Follow UI-RESTORE.md and HTTP-INTERNAL.md for browser tests. ui-restore-guards.py verifies authorization, malformed archives and no active DB overwrite. native-backup-after-ui.py verifies Rust native backup/restore after UI activation. Never run fixture cleanup against an existing installation.

validate-local.py and production_restore_verify.rs are the older prepared-snapshot importer regression, retained for explicit snapshot inputs; no production Python adapter is required or shipped. Historical CLI-only evidence remains in docs/migration/production-final-20261215, superseded by native Rust production evidence.

## Repository Compose lifecycle

Run `node deploy/production/tests/repository-compose-smoke.cjs` from the repository with Docker available. It builds source and tests HTTP login/history, repeated build/up, force-recreate and preservation of history, backup files and credentials/key fingerprints. The default project has a unique `appmon-compose-check-` prefix and uses port39224; set APPMON_TEST_PORT for a different unused port. Production project names are rejected. No secret values enter the result JSON (default `/tmp/appmon-repository-compose-result.json`). Fixture volumes are retained for inspection; the script prints a cleanup command for that disposable project only. Never substitute an existing production project name. This lifecycle check does not replace the full NetWatch restore suite.
