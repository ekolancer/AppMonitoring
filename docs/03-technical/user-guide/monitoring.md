# Monitor domains and respond to outages

> Document type • User guide | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../../README.md) · [Glossary](../../glossary.md) · [Index](README.md) · [Administration](administration.md) · [Troubleshooting](../sop/SOP-diagnosis.md)

## Sign in and find a domain

The interface currently uses Indonesian labels. This guide gives their English equivalents.

1. Open the AppMon address provided by your administrator. Enter your username and password. If prompted, provide the current second-factor code.
2. Open **All domains** or press Ctrl+K on Windows or Linux and Cmd+K on macOS. Search for the domain.
3. Select **Offline** for unavailable services or **SSL warning** for certificates. Open the domain details and check the latest observation time.
4. Distinguish a failed check from an old result or a domain with no observations. If data is stale, check when the last probe ran before reporting a new outage.

## Respond to an incident

1. Open **Incidents and alerts**. Match the domain and time to the check result.
2. Select **Acknowledge incident** if you are taking responsibility and the action is available. The system records acknowledgement separately from recovery.
3. Choose **Add note** to record findings and timestamps. Keep credentials and tokens out of notes. Use **Add change marker** for relevant changes when available.
4. Select **Add RCA** once you know the cause. If someone else has acknowledged the incident, refresh the page to see who is handling it.

## Read reports

Open **SLA & time-series**, then select a domain and period. Compare coverage before comparing domains. An interval without observations provides no evidence of service health.

Open **PDF reports**. Choose **Monitoring** for up to 100 recent observations matching the domain filter, with times in Jakarta time. Choose **Performance** for a single domain and period. **SSL** includes all domains that meet the report criteria.

If the backup menu is missing, check your account role. If your session expires, sign in again and check the current state before repeating an action.

UI sources • [Navigation](../../../frontend/src/components/shell/Sidebar.jsx) · [Incidents](../../../frontend/src/pages/IncidentsPage.jsx) · [Help](../../../frontend/src/pages/HelpPage.jsx) · [PDF reports](../../../frontend/src/pages/ReportsPage.jsx)
