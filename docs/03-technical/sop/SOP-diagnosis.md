# Diagnose service problems

> Document type • Support procedure | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../../README.md) · [Glossary](../../glossary.md) · [Index](README.md) · [API](../api-documentation.md) · [Release procedure](SOP-deployment-procedure.md)

**Trigger** • Sign-in failures, stale dashboard data, or issues after deployment.

**Record** • Timestamp, affected service, request_id when available, symptoms, and retest results.

| Symptom | Check | Next step |
|---|---|---|
| Page unavailable | Check bind address and port with docker compose ps -a. Review frontend logs. | If only local access works, compare the bind address and proxy path with the intended network configuration. |
| API unready | Compare /api/health/live and /api/health/ready on the same host. | If live succeeds and ready returns 503, check setup logs, database connectivity, and settings. Avoid repeating bootstrap. |
| Sign-in failure | Capture the HTTP status and request_id. | Stop repeated attempts on 429. Check the account and second factor on 401, and the role on 403. |
| Stale observations | Check timestamps, pause state, /api/monitor/status, and job status with a valid session. | Trace delayed jobs in backend logs. Distinguish failed checks from missing observations. |
| Delayed messages | Review delivery history and Telegram settings. | Compare the queue state with provider results before resending. |
| Agent stops reporting | Check last_heartbeat, Hub URL, credential_file permissions, and local queue size. | Restore connectivity and watch the next heartbeat. Preserve queued events. |

For the base stack on the default port, run these checks.

```sh
docker compose ps -a
docker compose logs --tail=100 db setup backend frontend
curl -i http://127.0.0.1:3223/api/health/live
curl -i http://127.0.0.1:3223/api/health/ready
```

Retest the original symptom before closing the case. If it persists, send redacted evidence to the service owner. Contacts, escalation thresholds, and response deadlines are [TBD — confirm with team].
