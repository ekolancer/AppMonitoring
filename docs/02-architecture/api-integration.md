# Integrations and trust boundaries

> Document type • Service integration contracts | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../README.md) · [Glossary](../glossary.md) · [Index](README.md) · [API reference](../03-technical/api-documentation.md) · [Architecture](HLD.md)

## Web client

[api.js](../../frontend/src/lib/api.js) attaches a bearer token when available, selects JSON or binary content, and uses If-None-Match for metadata caching. Replacing a token resets the metadata session. [AuthContext](../../frontend/src/context/AuthContext.jsx) handles `appmon:unauthorized`. Legacy archive activation emits `appmon:restore-starting` and `appmon:restore-completed`.

## Linux agent and Hub

The [sample configuration](../../agent/deploy/config.example.json) provides a hub_url ending in /api, credential_file, state_dir, and watch_roots. It sets a 60-second heartbeat and 300-second intervals for rule synchronization and reconciliation. The [Hub client](../../agent/src/hub.rs) builds v2/webshield routes and sends x-api-key. Rule synchronization supports If-None-Match. Check credentials after a 401 or 403 response. The [runtime](../../agent/src/runtime.rs) maintains a [local spool](../../agent/src/spool.rs) with item and byte limits. Review the [Linux service](../../agent/deploy/appmon-agent.service) and run `appmon-agent check-config --config PATH` before starting the agent.

## Notifications

The [Telegram sender](../../backend/src/alert_delivery.rs) connects to api.telegram.org on TCP port 443 using TLS. Trace claim, classify, and finish to distinguish queued work, provider responses, and retries. [Alert jobs](../../backend/src/alert_jobs.rs) handle commands such as /status and /help. Enable delivery separately from monitoring. Check outbox and attempt records before assuming a recipient received a message.

## Health signals

The [heartbeat worker](../../backend/src/heartbeat.rs) reads a URL from the file specified in APPMON_HEARTBEAT_URL_FILE and uses APPMON_HEARTBEAT_INTERVAL_SECONDS for timing. APPMON_HEARTBEAT_CA_DER_FILE supplies an additional certificate path. Make those files accessible to the backend process. Actual receiver and escalation policy [TBD — confirm with team].

## Archives

The [backup module](../../backend/src/backup.rs) uses PostgreSQL tools in the [runtime image](../../Dockerfile). The [NetWatch worker](../../backend/src/netwatch_restore_worker.rs) handles historical imports. Preserve legacy filenames, API paths, and audit identifiers when updating the displayed brand.
