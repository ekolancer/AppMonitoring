# Manage domains and backups

> Document type • Administrator guide | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../../README.md) · [Glossary](../../glossary.md) · [Index](README.md) · [User guide](monitoring.md) · [Recovery](../sop/SOP-recovery.md)

The English action names below correspond to the Indonesian labels in the application.

## Add domains

1. Sign in as an administrator. Open **Domain Management** and select **Add Domain**.
2. Enter only domains approved for monitoring. Review spelling before saving. The backend accepts up to 50 names per addition request.
3. Review the list. Active status controls whether the domain is enabled. Pausing controls whether it participates in scheduled checks.
4. Run a manual check on an eligible domain. Wait for a new observation timestamp. Avoid submitting a second job after the first has been accepted.

## Create a backup

Select **Backup and recovery**, then **Create backup**. Wait for the archive to appear and check job status. Record the archive name for verification. Follow the [recovery procedure](../sop/SOP-recovery.md) for AppMon backups.

Use **Restore NetWatch history** only for legacy files of verified origin. **Check and restore** begins preparation. Activation is a separate action that can replace the active database.

## Review security findings

Distinguish domain **Security scan** results from **WebShield** findings submitted by agents. Match the agent, file path, time, and risk level before escalating a finding. A risk score alone cannot establish that an incident occurred.

Sources • [Domains](../../../frontend/src/pages/DomainManagementPage.jsx) · [Backups](../../../frontend/src/pages/BackupPage.jsx) · [Legacy recovery](../../../frontend/src/components/NetwatchRestore.jsx)
