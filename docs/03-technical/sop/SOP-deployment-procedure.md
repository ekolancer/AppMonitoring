# Release and rollback

> Document type • Standard operating procedure for release operators | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../../README.md) · [Glossary](../../glossary.md) · [Index](README.md) · [Deployment](../deployment-guide.md) · [Recovery](SOP-recovery.md)

**Trigger** • A code release or image change.

**Operators** • Authorized release operator and database administrator.

**Evidence** • Git revision, image IDs, backup filename, timestamps, checks, and release decision. Redact secrets from all records.

## Before deployment

1. Verify the Compose project, overlays, and target volumes. Record `git rev-parse HEAD` and `docker compose images`. Examples assume the base stack. Preserve the target environment’s options when using overlays.
2. Review [migration changes](../../../backend/migrations). Confirm that separate copies of the database and configuration exist and that [archive verification](SOP-recovery.md) succeeds. Defer deployment until the recovery strategy is agreed.
3. Run `docker compose config -q`, the [deployment guide checks](../deployment-guide.md), and a release test in an isolated environment. Review [CI](../../../.github/workflows/ci.yml) and [dependency checks](../../../.github/workflows/dependency-monitor.yml).

## Deployment

1. During the maintenance window, run `docker compose up -d --build`. Inspect `docker compose ps -a` and `docker compose logs --tail=100 setup backend`.
2. Verify successful setup, API readiness, login page access, test account sign-in, and domain list access. Compare observation times before and after release. Avoid triggering production alerts for testing.
3. Record the results and new image IDs. Escalate failed migrations or unexplained data changes.

## Failure and rollback

Halt further deployment and retain failure evidence. If the schema remains compatible, use the previous tested images and configuration, then repeat the checks. If compatibility is unknown, keep the older backend away from the new schema. Restore a copy into a separate database and obtain authorization before switching. Preserve the volumes. Recovery deadlines and approvers are [TBD — confirm with team].
