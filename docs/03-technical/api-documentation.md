# AppMon API

> Document type • Integrator reference | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../README.md) · [Glossary](../glossary.md) · [Index](README.md) · [Integrations](../02-architecture/api-integration.md) · [Requirements](../01-requirements/SRS.md)

## Using the catalog

The router explicitly registers 137 method and path combinations across 121 paths in 22 Rust modules. Through [Nginx](../../frontend/nginx-appmon.conf), prefix API paths with `/api`. The examples use the proxy paths. The module catalog uses backend paths. Access `GET /metrics` through the internal metrics listener on port 9000 by default. The base Compose stack does not publish this port. Replace values in braces with actual identifiers. Source line numbers refer to the revision in the header.

## Sessions and health checks

```sh
curl -fsS http://127.0.0.1:3223/api/health/live
curl -fsS http://127.0.0.1:3223/api/health/ready
```

Liveness returns `{"status":"live"}`. Successful readiness returns status ready and restore_id. An unready service returns HTTP 503 with code NOT_READY. `GET /health` requires a user session.

Send POST /api/auth/login as application/json with username, password, and an optional mfa_code. Replace the example placeholders before sending.

```json
{"username":"<account>","password":"<secret>","mfa_code":"<code>"}
```

LoginResponse includes access_token, token_type set to bearer, username, role, expires_in, and mfa_enabled. Empty recovery_codes are omitted. Send `Authorization: Bearer <access_token>` for session requests. Registered devices use x-api-key for agent operations. The [UI types](../../frontend/src/lib/api-types.d.ts) describe a subset of the login fields. See [LoginResponse](../../backend/src/auth.rs) for the full contract.

## Common requests

| Request through Nginx | Input and behavior |
|---|---|
| POST /api/monitor/domains | Administrators submit `{"domains":["example.invalid"]}`. Supply 1–50 entries before normalization. The example illustrates the structure only. |
| POST /api/jobs/monitoring | Administrators provide domains, timeout_seconds (1–20, default 20), a nonzero tls_port (default 443), and override_pause (default false). The mandatory Idempotency-Key header accepts 1–128 visible ASCII characters without spaces. |
| GET /api/jobs/{job_id} | Follow status_url from the 202 response and inspect execution status. |
| GET /api/monitor/results/events | The SSE stream requires a bearer token and supports Last-Event-ID. Connection limits may produce 429 RESULT_STREAM_LIMIT. |
| POST /api/incidents/{incident_id}/acknowledge | Supply a UUID. The response includes incident_id, acknowledged_by_user_id, acknowledged_by, and acknowledged_at. Acknowledged or resolved incidents produce a conflict. |
| GET /api/report/pdf?limit=50 | Retrieve 1–500 recent check_history rows. The server defaults to 50 when omitted. The [web client](../../frontend/src/lib/api.js) requests 100 by default. The domain filter is optional. This endpoint rejects year, month, include, start_date, end_date, and as_of. |
| POST /api/backup | Administrators send an empty body or `{}`. Idempotency-Key is optional. Check /api/backup/status. |
| POST /api/backup/upload | Administrators submit JSON with `manifest` and `content_base64`. The backend checks size and SHA-256. Encrypted archives require offline maintenance. |
| POST /api/backup/netwatch | Send binary application/octet-stream data, a URL-encoded X-Backup-Filename, and X-Backup-Trusted set to true after verifying the source. Activation requires recent authentication and a separate request. |

Example job acceptance response with placeholder values from [accepted](../../backend/src/monitoring.rs).

```json
{"job_id":"<id>","kind":"monitoring","status":"pending","submitted_at":"<timestamp>","status_url":"/api/jobs/<id>","request_id":"<request-id>"}
```

## Errors and limits

The [request boundary](../../backend/src/app.rs) formats errors with code, detail, and request_id. Save the ID for correlation. Renew the session on 401, check permissions on 403, reload current state on 409, and delay retries on 429. Proxy errors can differ. [Nginx](../../frontend/nginx-main.conf) limits login to 10 requests per minute per address with a burst of 9.

**Upload limits.** The [proxy](../../frontend/nginx-appmon.conf) normally accepts up to 1 MiB. For [AppMon archives](../../backend/src/backup.rs), the 70 MiB limit applies to the JSON body including Base64. The decoded file can contain at most 50 MiB. Send [NetWatch](../../backend/src/netwatch_restore.rs) files directly as binary data up to 50 MiB.

## Endpoint catalog

The extractor column lists selected Rust types in the handler signature. Principal indicates a session, Json a structured body, and Query a URL query string. Other functions may enforce additional role checks. Follow the handler links for endpoint-specific rules. A dash means the signature has none of the selected extractors.

## alert_commands

| Method | Path | Handler | Selected extractors |
|---|---|---|---|
| POST | [`/alerts/test`](../../backend/src/alert_commands.rs#L269) | [`test`](../../backend/src/alert_commands.rs#L104) | `Principal`, `HeaderMap`, `Bytes` |
| POST | [`/alerts/ssl-digest/trigger`](../../backend/src/alert_commands.rs#L270) | [`digest`](../../backend/src/alert_commands.rs#L113) | `Principal`, `HeaderMap`, `Bytes` |
| POST | [`/alerts/telegram-webhook`](../../backend/src/alert_commands.rs#L271) | [`webhook`](../../backend/src/alert_commands.rs#L178) | `HeaderMap`, `Bytes` |

## alerts

| Method | Path | Handler | Selected extractors |
|---|---|---|---|
| GET | [`/alerts/state`](../../backend/src/alerts.rs#L225) | [`states`](../../backend/src/alerts.rs#L16) | `Principal`, `Query<StateQuery>` |
| DELETE | [`/alerts/state/{domain}`](../../backend/src/alerts.rs#L226) | [`reset`](../../backend/src/alerts.rs#L188) | `Principal`, `Path<String>` |
| GET | [`/alerts/outbox`](../../backend/src/alerts.rs#L227) | [`outbox`](../../backend/src/alerts.rs#L84) | `Principal` |
| POST | [`/alerts/outbox/{id}/retry`](../../backend/src/alerts.rs#L228) | [`retry`](../../backend/src/alerts.rs#L134) | `Principal`, `Path<i32>` |

## analytics

| Method | Path | Handler | Selected extractors |
|---|---|---|---|
| GET | [`/sla`](../../backend/src/analytics.rs#L2450) | [`all`](../../backend/src/analytics.rs#L1915) | `Principal`, `Query<Month>` |
| GET | [`/analytics/domains/compare`](../../backend/src/analytics.rs#L2451) | [`compare_domains`](../../backend/src/analytics.rs#L1362) | `Principal`, `Query<DomainComparison>` |
| GET | [`/sla/{domain}`](../../backend/src/analytics.rs#L2452) | [`one`](../../backend/src/analytics.rs#L1316) | `Principal`, `Path<String>`, `Query<DomainSlaPeriod>` |
| GET | [`/sla/{domain}/incidents`](../../backend/src/analytics.rs#L2453) | [`incident_list`](../../backend/src/analytics.rs#L1954) | `Principal`, `Path<String>`, `Query<IncidentQuery>` |
| GET | [`/sla/{domain}/compare`](../../backend/src/analytics.rs#L2454) | [`compare_sla`](../../backend/src/analytics.rs#L1703) | `Principal`, `Path<String>`, `Query<ComparisonMonths>` |
| GET | [`/incidents/{incident_id}/deployments/{marker_id}/compare`](../../backend/src/analytics.rs#L2455) | [`compare_deployment`](../../backend/src/analytics.rs#L1817) | `Principal`, `Query<DeploymentWindow>` |
| GET | [`/timeseries/{domain}/latency`](../../backend/src/analytics.rs#L2459) | [`latency`](../../backend/src/analytics.rs#L2023) | `Principal`, `Path<String>`, `Query<Window>` |
| GET | [`/timeseries/{domain}/latency/baseline`](../../backend/src/analytics.rs#L2460) | [`historical_baseline`](../../backend/src/analytics.rs#L2111) | `Principal`, `Path<String>`, `Query<BaselineQuery>` |
| GET | [`/timeseries/{domain}/dns`](../../backend/src/analytics.rs#L2464) | [`dns_trend`](../../backend/src/analytics.rs#L2172) | `Principal`, `Path<String>`, `Query<NetworkStageMonth>` |
| GET | [`/timeseries/{domain}/tcp`](../../backend/src/analytics.rs#L2465) | [`tcp_trend`](../../backend/src/analytics.rs#L2189) | `Principal`, `Path<String>`, `Query<NetworkStageMonth>` |
| GET | [`/timeseries/{domain}/tls`](../../backend/src/analytics.rs#L2466) | [`tls_trend`](../../backend/src/analytics.rs#L2206) | `Principal`, `Path<String>`, `Query<NetworkStageMonth>` |
| GET | [`/timeseries/{domain}/ttfb`](../../backend/src/analytics.rs#L2467) | [`ttfb_trend`](../../backend/src/analytics.rs#L2223) | `Principal`, `Path<String>`, `Query<NetworkStageMonth>` |
| GET | [`/timeseries/{domain}/uptime`](../../backend/src/analytics.rs#L2468) | [`uptime`](../../backend/src/analytics.rs#L2011) | `Principal`, `Path<String>`, `Query<Window>` |
| GET | [`/timeseries/{domain}/aggregated`](../../backend/src/analytics.rs#L2469) | [`aggregated`](../../backend/src/analytics.rs#L2278) | `Principal`, `Path<String>`, `Query<Window>` |
| POST | [`/timeseries/refresh`](../../backend/src/analytics.rs#L2473) | [`refresh`](../../backend/src/analytics.rs#L2378) | `Principal`, `Json<Refresh>` |

## app

| Method | Path | Handler | Selected extractors |
|---|---|---|---|
| GET | [`/health/live`](../../backend/src/app.rs#L265) | [`live`](../../backend/src/app.rs#L210) | — |
| GET | [`/health/ready`](../../backend/src/app.rs#L266) | [`ready`](../../backend/src/app.rs#L217) | — |
| GET | [`/metrics`](../../backend/src/app.rs#L303) | [`metrics`](../../backend/src/app.rs#L272) | — |

## auth

| Method | Path | Handler | Selected extractors |
|---|---|---|---|
| POST | [`/auth/login`](../../backend/src/auth.rs#L1274) | [`login`](../../backend/src/auth.rs#L509) | `HeaderMap`, `Json<LoginRequest>` |
| POST | [`/auth/mfa/setup`](../../backend/src/auth.rs#L1275) | [`setup_mfa`](../../backend/src/auth.rs#L860) | `Principal`, `Json<Reauthentication>` |
| POST | [`/auth/mfa/confirm`](../../backend/src/auth.rs#L1276) | [`confirm_mfa`](../../backend/src/auth.rs#L893) | `Principal`, `Json<Confirmation>` |
| POST | [`/auth/mfa/disable`](../../backend/src/auth.rs#L1277) | [`disable_mfa`](../../backend/src/auth.rs#L924) | `Principal`, `Json<Reauthentication>` |
| GET | [`/auth/me`](../../backend/src/auth.rs#L1278) | [`me`](../../backend/src/auth.rs#L1024) | `Principal` |
| GET | [`/auth/sessions`](../../backend/src/auth.rs#L1279) | [`sessions`](../../backend/src/auth.rs#L663) | `Principal` |
| POST | [`/auth/reauthenticate`](../../backend/src/auth.rs#L1280) | [`reauthenticate`](../../backend/src/auth.rs#L771) | `Principal`, `Json<Reauthentication>` |
| POST | [`/auth/sessions/revoke-all`](../../backend/src/auth.rs#L1281) | [`revoke_all_sessions`](../../backend/src/auth.rs#L984) | `Principal` |
| POST | [`/auth/logout`](../../backend/src/auth.rs#L1282) | [`logout`](../../backend/src/auth.rs#L973) | `Principal` |
| GET | [`/auth/users`](../../backend/src/auth.rs#L1283) | [`list_users`](../../backend/src/auth.rs#L1032) | `Principal` |
| POST | [`/auth/users`](../../backend/src/auth.rs#L1283) | [`create_user`](../../backend/src/auth.rs#L1048) | `Principal`, `Json<UserCreate>` |
| PUT | [`/auth/users/{username}`](../../backend/src/auth.rs#L1284) | [`update_user`](../../backend/src/auth.rs#L1091) | `Principal`, `Path<String>`, `Json<UserUpdate>` |
| DELETE | [`/auth/users/{username}`](../../backend/src/auth.rs#L1284) | [`delete_user`](../../backend/src/auth.rs#L1151) | `Principal`, `Path<String>` |

## backup

| Method | Path | Handler | Selected extractors |
|---|---|---|---|
| GET | [`/backup`](../../backend/src/backup.rs#L1099) | [`list`](../../backend/src/backup.rs#L857) | `Principal` |
| POST | [`/backup`](../../backend/src/backup.rs#L1099) | [`submit`](../../backend/src/backup.rs#L794) | `Principal`, `HeaderMap`, `Bytes` |
| GET | [`/backup/status`](../../backend/src/backup.rs#L1100) | [`status`](../../backend/src/backup.rs#L904) | `Principal` |
| DELETE | [`/backup/{filename}`](../../backend/src/backup.rs#L1101) | [`remove`](../../backend/src/backup.rs#L945) | `Principal`, `ApiPath<String>` |
| POST | [`/backup/restore/{filename}`](../../backend/src/backup.rs#L1102) | [`restore_http`](../../backend/src/backup.rs#L1069) | `Principal`, `ApiPath<String>` |
| POST | [`/backup/upload`](../../backend/src/backup.rs#L1103) | [`upload`](../../backend/src/backup.rs#L982) | `Principal`, `Request` |

## configuration

| Method | Path | Handler | Selected extractors |
|---|---|---|---|
| GET | [`/config`](../../backend/src/configuration.rs#L1103) | [`read`](../../backend/src/configuration.rs#L689) | `Principal`, `HeaderMap` |
| PATCH | [`/config`](../../backend/src/configuration.rs#L1103) | [`patch`](../../backend/src/configuration.rs#L743) | `Principal`, `HeaderMap`, `Json<Patch>` |
| PUT | [`/config`](../../backend/src/configuration.rs#L1103) | [`legacy`](../../backend/src/configuration.rs#L768) | `Principal`, `HeaderMap`, `Json<Legacy>` |
| GET | [`/config/intervals`](../../backend/src/configuration.rs#L1104) | [`intervals`](../../backend/src/configuration.rs#L699) | `Principal`, `HeaderMap` |
| GET | [`/config/revisions`](../../backend/src/configuration.rs#L1105) | [`audit::configuration_revisions`](../../backend/src/audit.rs#L258) | `Principal`, `Query<RevisionQuery>` |

## delivery_history

| Method | Path | Handler | Selected extractors |
|---|---|---|---|
| GET | [`/alerts/delivery-history`](../../backend/src/delivery_history.rs#L143) | [`list`](../../backend/src/delivery_history.rs#L49) | `Principal`, `Query<HistoryQuery>` |
| GET | [`/alerts/delivery-history/{id}/attempts`](../../backend/src/delivery_history.rs#L144) | [`attempts`](../../backend/src/delivery_history.rs#L91) | `Principal`, `Path<i32>`, `Query<HistoryQuery>` |

## domains

| Method | Path | Handler | Selected extractors |
|---|---|---|---|
| GET | [`/monitor/dashboard-filter`](../../backend/src/domains.rs#L1047) | [`dashboard_filter`](../../backend/src/domains.rs#L986) | `Principal` |
| PUT | [`/monitor/dashboard-filter`](../../backend/src/domains.rs#L1047) | [`save_dashboard_filter`](../../backend/src/domains.rs#L1001) | `Principal`, `Json<DashboardFilter>` |
| GET | [`/monitor/domains`](../../backend/src/domains.rs#L1051) | [`list`](../../backend/src/domains.rs#L113) | `Principal`, `HeaderMap` |
| POST | [`/monitor/domains`](../../backend/src/domains.rs#L1051) | [`add`](../../backend/src/domains.rs#L199) | `Principal`, `Json<Add>` |
| PUT | [`/monitor/domains/{domain}/favorite`](../../backend/src/domains.rs#L1052) | [`set_favorite`](../../backend/src/domains.rs#L946) | `Principal`, `Path<String>`, `Json<FavoriteInput>` |
| GET | [`/monitor/domains/archive/list`](../../backend/src/domains.rs#L1056) | [`archived`](../../backend/src/domains.rs#L166) | `Principal`, `Query<ArchiveQuery>` |
| POST | [`/monitor/domains/bulk/preview`](../../backend/src/domains.rs#L1057) | [`bulk_preview`](../../backend/src/domains.rs#L690) | `Principal`, `Json<BulkPreview>` |
| POST | [`/monitor/domains/bulk/copy-preview`](../../backend/src/domains.rs#L1058) | [`copy_preview`](../../backend/src/domains.rs#L709) | `Principal`, `Json<CopyPreview>` |
| POST | [`/monitor/domains/bulk/apply`](../../backend/src/domains.rs#L1059) | [`bulk_apply`](../../backend/src/domains.rs#L839) | `Principal`, `Json<BulkApply>` |
| GET | [`/monitor/domains/{domain}`](../../backend/src/domains.rs#L1060) | [`detail`](../../backend/src/domains.rs#L137) | `Principal`, `Path<String>`, `HeaderMap` |
| PUT | [`/monitor/domains/{domain}`](../../backend/src/domains.rs#L1060) | [`update`](../../backend/src/domains.rs#L497) | `Principal`, `Path<String>` |
| DELETE | [`/monitor/domains/{domain}`](../../backend/src/domains.rs#L1060) | [`remove`](../../backend/src/domains.rs#L885) | `Principal`, `Path<String>`, `Query<Remove>` |

## history

| Method | Path | Handler | Selected extractors |
|---|---|---|---|
| GET | [`/history`](../../backend/src/history.rs#L1758) | [`history`](../../backend/src/history.rs#L1061) | `Principal`, `Query<Filter>` |
| GET | [`/history/stats`](../../backend/src/history.rs#L1759) | [`stats`](../../backend/src/history.rs#L1119) | `Principal`, `Query<StatsFilter>` |
| GET | [`/history/daily-summary`](../../backend/src/history.rs#L1760) | [`daily`](../../backend/src/history.rs#L1140) | `Principal`, `Query<DailyFilter>` |
| GET | [`/history/latency-trend`](../../backend/src/history.rs#L1761) | [`latency_trend`](../../backend/src/history.rs#L1173) | `Principal`, `Query<LatencyTrendFilter>` |
| GET | [`/history/global-trend`](../../backend/src/history.rs#L1762) | [`global_trend`](../../backend/src/history.rs#L1310) | `Principal`, `Query<GlobalTrendFilter>` |
| GET | [`/monitor/results`](../../backend/src/history.rs#L1763) | [`results`](../../backend/src/history.rs#L1459) | `Principal` |
| GET | [`/monitor/results/summary`](../../backend/src/history.rs#L1764) | [`summary`](../../backend/src/history.rs#L1679) | `Principal`, `Query<SummaryQuery>` |
| GET | [`/monitor/results/events`](../../backend/src/history.rs#L1765) | [`result_events`](../../backend/src/history.rs#L1589) | `Principal`, `HeaderMap` |
| GET | [`/monitor/results/{domain}`](../../backend/src/history.rs#L1766) | [`detail`](../../backend/src/history.rs#L1743) | `Principal`, `Path<String>` |
| GET | [`/monitor/results/{domain}/timeline`](../../backend/src/history.rs#L1767) | [`crate::domain_timeline::timeline`](../../backend/src/domain_timeline.rs#L26) | `Principal`, `Path<String>`, `Query<TimelineQuery>` |

## incidents

| Method | Path | Handler | Selected extractors |
|---|---|---|---|
| GET | [`/incidents`](../../backend/src/incidents.rs#L767) | [`list`](../../backend/src/incidents.rs#L152) | `Principal`, `Query<Filters>` |
| GET | [`/incidents/{incident_id}/evidence`](../../backend/src/incidents.rs#L768) | [`first_failure_evidence`](../../backend/src/incidents.rs#L248) | `Principal`, `Path<uuid::Uuid>` |
| POST | [`/incidents/{incident_id}/acknowledge`](../../backend/src/incidents.rs#L772) | [`acknowledge`](../../backend/src/incidents.rs#L268) | `Principal`, `Path<uuid::Uuid>` |
| GET | [`/incidents/{incident_id}/timeline`](../../backend/src/incidents.rs#L773) | [`timeline`](../../backend/src/incidents.rs#L692) | `Principal`, `Path<uuid::Uuid>`, `Query<TimelineQuery>` |
| GET | [`/incidents/{incident_id}/recurrence`](../../backend/src/incidents.rs#L774) | [`recurrence`](../../backend/src/incidents.rs#L211) | `Principal`, `Path<uuid::Uuid>` |
| POST | [`/incidents/{incident_id}/notes`](../../backend/src/incidents.rs#L775) | [`add_note`](../../backend/src/incidents.rs#L341) | `Principal`, `Path<uuid::Uuid>`, `Json<AddNote>` |
| POST | [`/incidents/{incident_id}/corrective-actions`](../../backend/src/incidents.rs#L776) | [`add_corrective_action`](../../backend/src/incidents.rs#L395) | `Principal`, `Path<uuid::Uuid>`, `Json<CorrectiveActionInput>` |
| POST | [`/incidents/{incident_id}/change-markers`](../../backend/src/incidents.rs#L780) | [`add_change_marker`](../../backend/src/incidents.rs#L455) | `Principal`, `Path<uuid::Uuid>`, `Json<ChangeMarkerInput>` |
| PUT | [`/incidents/{incident_id}/rca`](../../backend/src/incidents.rs#L784) | [`update_rca`](../../backend/src/incidents.rs#L576) | `Principal`, `Path<uuid::Uuid>`, `Json<RcaUpdate>` |
| GET | [`/incidents/{incident_id}/correlations`](../../backend/src/incidents.rs#L785) | [`crate::incident_correlation::list`](../../backend/src/incident_correlation.rs#L130) | `Principal`, `Path<Uuid>` |

## maintenance

| Method | Path | Handler | Selected extractors |
|---|---|---|---|
| GET | [`/maintenance`](../../backend/src/maintenance.rs#L197) | [`list`](../../backend/src/maintenance.rs#L119) | `Principal` |
| POST | [`/maintenance`](../../backend/src/maintenance.rs#L197) | [`create`](../../backend/src/maintenance.rs#L26) | `Principal`, `Json<Schedule>` |

## monitor_status

| Method | Path | Handler | Selected extractors |
|---|---|---|---|
| GET | [`/monitor/status`](../../backend/src/monitor_status.rs#L90) | [`status`](../../backend/src/monitor_status.rs#L85) | `Principal` |

## monitoring

| Method | Path | Handler | Selected extractors |
|---|---|---|---|
| POST | [`/jobs/monitoring`](../../backend/src/monitoring.rs#L898) | [`canonical`](../../backend/src/monitoring.rs#L690) | `Principal`, `HeaderMap`, `Json<Submit>` |
| POST | [`/monitor/diagnostics/{domain}`](../../backend/src/monitoring.rs#L899) | [`quick_diagnostics`](../../backend/src/monitoring.rs#L700) | `Principal`, `Path<String>`, `HeaderMap` |
| GET | [`/jobs/{job_id}`](../../backend/src/monitoring.rs#L900) | [`get_job`](../../backend/src/monitoring.rs#L743) | `Principal`, `Path<Uuid>` |
| POST | [`/check/bulk`](../../backend/src/monitoring.rs#L901) | [`bulk`](../../backend/src/monitoring.rs#L851) | `Principal`, `HeaderMap`, `Json<Bulk>` |
| GET | [`/check/{domain}`](../../backend/src/monitoring.rs#L902) | [`single`](../../backend/src/monitoring.rs#L771) | `Principal`, `Path<String>`, `Query<LegacyQuery>`, `HeaderMap` |
| POST | [`/monitor/trigger`](../../backend/src/monitoring.rs#L903) | [`trigger`](../../backend/src/monitoring.rs#L873) | `Principal`, `HeaderMap` |

## netwatch_restore

| Method | Path | Handler | Selected extractors |
|---|---|---|---|
| POST | [`/backup/netwatch`](../../backend/src/netwatch_restore.rs#L678) | [`upload`](../../backend/src/netwatch_restore.rs#L171) | `Principal`, `HeaderMap`, `Request` |
| GET | [`/backup/netwatch`](../../backend/src/netwatch_restore.rs#L678) | [`current`](../../backend/src/netwatch_restore.rs#L369) | `Principal` |
| GET | [`/backup/netwatch/{id}`](../../backend/src/netwatch_restore.rs#L684) | [`status`](../../backend/src/netwatch_restore.rs#L387) | `Principal`, `ApiPath<Uuid>` |
| POST | [`/backup/netwatch/{id}/activate`](../../backend/src/netwatch_restore.rs#L685) | [`activate`](../../backend/src/netwatch_restore.rs#L394) | `Principal`, `ApiPath<Uuid>`, `Json<Value>` |
| POST | [`/backup/netwatch/{id}/discard`](../../backend/src/netwatch_restore.rs#L686) | [`discard`](../../backend/src/netwatch_restore.rs#L571) | `Principal`, `ApiPath<Uuid>` |

## notifications

| Method | Path | Handler | Selected extractors |
|---|---|---|---|
| GET | [`/notifications`](../../backend/src/notifications.rs#L123) | [`list`](../../backend/src/notifications.rs#L25) | `Principal`, `Query<QueryFilters>` |
| PUT | [`/notifications/{id}/read`](../../backend/src/notifications.rs#L124) | [`update_read`](../../backend/src/notifications.rs#L81) | `Principal`, `Path<i32>`, `Json<ReadUpdate>` |

## reports

| Method | Path | Handler | Selected extractors |
|---|---|---|---|
| GET | [`/report/pdf`](../../backend/src/reports.rs#L1097) | [`monitoring`](../../backend/src/reports.rs#L313) | `Principal`, `Query<Filter>` |
| GET | [`/report/ssl-critical/pdf`](../../backend/src/reports.rs#L1098) | [`ssl`](../../backend/src/reports.rs#L383) | `Principal` |
| GET | [`/report/sla/pdf`](../../backend/src/reports.rs#L1099) | [`sla`](../../backend/src/reports.rs#L435) | `Principal`, `Query<Filter>` |
| GET | [`/report/performance/pdf`](../../backend/src/reports.rs#L1100) | [`performance`](../../backend/src/reports.rs#L713) | `Principal`, `Query<PerformanceFilter>` |
| GET | [`/report/incidents/{incident_id}/pdf`](../../backend/src/reports.rs#L1101) | [`incident_pdf`](../../backend/src/reports.rs#L1001) | `Principal`, `Path<uuid::Uuid>` |

## security_scanning

| Method | Path | Handler | Selected extractors |
|---|---|---|---|
| POST | [`/jobs/security`](../../backend/src/security_scanning.rs#L62) | [`submit`](../../backend/src/security_scanning.rs#L71) | `Principal`, `HeaderMap`, `Json<Submit>` |
| POST | [`/v1/webshield/scan/blackbox`](../../backend/src/security_scanning.rs#L63) | [`blackbox`](../../backend/src/security_scanning.rs#L803) | `Principal`, `HeaderMap`, `Json<BlackboxInput>` |
| POST | [`/security/scan-all`](../../backend/src/security_scanning.rs#L64) | [`scan_all`](../../backend/src/security_scanning.rs#L82) | `Principal`, `HeaderMap` |
| POST | [`/security/bulk-scan`](../../backend/src/security_scanning.rs#L65) | [`submit`](../../backend/src/security_scanning.rs#L71) | `Principal`, `HeaderMap`, `Json<Submit>` |
| GET | [`/security/batch-status`](../../backend/src/security_scanning.rs#L66) | [`batch`](../../backend/src/security_scanning.rs#L231) | `Principal` |
| POST | [`/security/clear-batch`](../../backend/src/security_scanning.rs#L67) | [`clear`](../../backend/src/security_scanning.rs#L250) | `Principal` |
| GET | [`/security/{domain}/latest`](../../backend/src/security_scanning.rs#L68) | [`latest`](../../backend/src/security_scanning.rs#L280) | `Principal`, `Path<String>` |
| GET | [`/security/{domain}`](../../backend/src/security_scanning.rs#L69) | [`legacy`](../../backend/src/security_scanning.rs#L94) | `Principal`, `Path<String>`, `HeaderMap` |

## sla_calendars

| Method | Path | Handler | Selected extractors |
|---|---|---|---|
| GET | [`/sla/{domain}/calendar`](../../backend/src/sla_calendars.rs#L300) | [`get_current`](../../backend/src/sla_calendars.rs#L52) | `Principal`, `Path<String>` |
| PUT | [`/sla/{domain}/calendar`](../../backend/src/sla_calendars.rs#L300) | [`update`](../../backend/src/sla_calendars.rs#L79) | `Principal`, `Path<String>`, `Json<ChangeCalendar>` |

## sla_targets

| Method | Path | Handler | Selected extractors |
|---|---|---|---|
| GET | [`/sla/{domain}/target`](../../backend/src/sla_targets.rs#L176) | [`get_current`](../../backend/src/sla_targets.rs#L52) | `Principal`, `Path<String>` |
| PUT | [`/sla/{domain}/target`](../../backend/src/sla_targets.rs#L176) | [`update`](../../backend/src/sla_targets.rs#L79) | `Principal`, `Path<String>`, `Json<ChangeTarget>` |

## system_health

| Method | Path | Handler | Selected extractors |
|---|---|---|---|
| GET | [`/health`](../../backend/src/system_health.rs#L52) | [`health`](../../backend/src/system_health.rs#L11) | `Principal` |

## webshield

| Method | Path | Handler | Selected extractors |
|---|---|---|---|
| GET | [`/v1/webshield/agents`](../../backend/src/webshield.rs#L876) | [`agents`](../../backend/src/webshield.rs#L136) | `Principal` |
| POST | [`/v1/webshield/agents/register`](../../backend/src/webshield.rs#L877) | [`register`](../../backend/src/webshield.rs#L67) | `Principal`, `Json<Register>` |
| DELETE | [`/v1/webshield/agents/{id}`](../../backend/src/webshield.rs#L878) | [`revoke`](../../backend/src/webshield.rs#L147) | `Principal`, `Path<Uuid>` |
| POST | [`/v1/webshield/agents/{id}/rotate`](../../backend/src/webshield.rs#L879) | [`rotate`](../../backend/src/webshield.rs#L166) | `Principal`, `Path<Uuid>` |
| POST | [`/v1/webshield/agents/heartbeat`](../../backend/src/webshield.rs#L880) | [`heartbeat`](../../backend/src/webshield.rs#L251) | `HeaderMap`, `Json<Heartbeat>` |
| GET | [`/v1/webshield/results`](../../backend/src/webshield.rs#L881) | [`results`](../../backend/src/webshield.rs#L466) | `Principal`, `Query<Filter>` |
| POST | [`/v1/webshield/results`](../../backend/src/webshield.rs#L881) | [`ingest`](../../backend/src/webshield.rs#L427) | `HeaderMap`, `Json<Event>` |
| GET | [`/v1/webshield/results/{id}`](../../backend/src/webshield.rs#L882) | [`result`](../../backend/src/webshield.rs#L473) | `Principal`, `Path<Uuid>` |
| PATCH | [`/v1/webshield/results/{id}/action`](../../backend/src/webshield.rs#L883) | [`action`](../../backend/src/webshield.rs#L491) | `Principal`, `Path<Uuid>`, `Json<Action>` |
| GET | [`/v1/webshield/rules`](../../backend/src/webshield.rs#L887) | [`rules`](../../backend/src/webshield.rs#L542) | `Principal` |
| POST | [`/v1/webshield/rules`](../../backend/src/webshield.rs#L887) | [`create_rule`](../../backend/src/webshield.rs#L764) | `Principal`, `Json<Rule>` |
| PUT | [`/v1/webshield/rules/{id}`](../../backend/src/webshield.rs#L888) | [`update_rule`](../../backend/src/webshield.rs#L774) | `Principal`, `Path<Uuid>`, `Json<Rule>` |
| DELETE | [`/v1/webshield/rules/{id}`](../../backend/src/webshield.rs#L888) | [`delete_rule`](../../backend/src/webshield.rs#L782) | `Principal`, `Path<Uuid>` |
| GET | [`/v1/webshield/dashboard/stats`](../../backend/src/webshield.rs#L892) | [`stats`](../../backend/src/webshield.rs#L530) | `Principal` |
| POST | [`/v1/webshield/reports/generate`](../../backend/src/webshield.rs#L893) | [`report`](../../backend/src/webshield.rs#L822) | `Principal`, `Query<Filter>` |
| POST | [`/webshield/report/generate`](../../backend/src/webshield.rs#L894) | [`report`](../../backend/src/webshield.rs#L822) | `Principal`, `Query<Filter>` |
| POST | [`/v2/webshield/agents`](../../backend/src/webshield.rs#L897) | [`register`](../../backend/src/webshield.rs#L67) | `Principal`, `Json<Register>` |
| POST | [`/v2/webshield/agents/heartbeat`](../../backend/src/webshield.rs#L898) | [`heartbeat_v2`](../../backend/src/webshield.rs#L258) | `HeaderMap`, `Json<Heartbeat>` |
| POST | [`/v2/webshield/results`](../../backend/src/webshield.rs#L899) | [`ingest_v2`](../../backend/src/webshield.rs#L434) | `HeaderMap`, `Json<Event>` |
| GET | [`/v2/webshield/rules/sync`](../../backend/src/webshield.rs#L900) | [`sync`](../../backend/src/webshield.rs#L793) | `HeaderMap`, `Query<SyncQuery>` |
