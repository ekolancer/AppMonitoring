# AppMon data dictionary

> Document type • Data reference for analysts | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../README.md) · [Glossary](../glossary.md) · [Index](README.md) · [ERD](ERD.md) · [SQL schema](../02-architecture/database-schema.md)

The `public` schema comes from [66 migrations](../../backend/migrations) applied in order to an isolated PostgreSQL 16 instance with TimescaleDB 2.17.2. The catalog covers 55 tables and 8 views, with 620 columns across both. It excludes extension internals, SQLx migration tracking, and manual server changes. The [analytics migration](../../backend/migrations/0008_analytics.sql) turns `check_history` into a time-partitioned hypertable and defines two continuous aggregates, `check_history_hourly` and `check_history_daily`.

## Entity directory

Select a name to see its columns. PK denotes a primary key and FK a foreign key. The SQL schema gives the order of composite key columns. Nullable describes the catalog setting. A nullable view column may always return a value in practice.

| Entity | Purpose | Columns |
|---|---|---:|
| [admin_mfa](#admin_mfa) | Administrator second factors | 5 |
| [admin_mfa_recovery_codes](#admin_mfa_recovery_codes) | MFA recovery code digests | 2 |
| [agents](#agents) | Agent identities and key revocations | 13 |
| [alert_delivery_attempts](#alert_delivery_attempts) | Delivery attempts by lease token | 6 |
| [alert_delivery_clock](#alert_delivery_clock) | Next permitted delivery time | 2 |
| [alert_outbox](#alert_outbox) | Queued alerts and delivery status | 35 |
| [alert_state](#alert_state) | Alert state | 32 |
| [alerts_webshield](#alerts_webshield) | WebShield alerts | 9 |
| [analytics_storage_state](#analytics_storage_state) | Analytics storage policy state | 6 |
| [app_config](#app_config) | Application settings | 2 |
| [audit_events](#audit_events) | Action audit trail | 6 |
| [auth_sessions](#auth_sessions) | User sessions | 9 |
| [backup_artifacts](#backup_artifacts) | Backup artifacts | 5 |
| [backup_clock](#backup_clock) | Backup schedule state | 2 |
| [backup_log](#backup_log) | Backup history | 6 |
| [check_commit_ledger](#check_commit_ledger) | Ledger of committed checks | 8 |
| [check_history](#check_history) | Time-stamped observations | 38 |
| [config_state](#config_state) | Configuration revision | 2 |
| [file_baselines](#file_baselines) | File baselines by agent | 6 |
| [foundation_metadata](#foundation_metadata) | Initial system metadata | 2 |
| [incidents](#incidents) | Historical incidents | 7 |
| [jobs](#jobs) | Shared job queue | 38 |
| [monitor_dashboard_filters](#monitor_dashboard_filters) | Saved dashboard filters by user | 4 |
| [monitor_dns_history](#monitor_dns_history) | DNS history | 6 |
| [monitor_domain_favorites](#monitor_domain_favorites) | Favorite domains by user | 2 |
| [monitor_domain_state](#monitor_domain_state) | Domain monitoring state | 19 |
| [monitor_incident_change_markers](#monitor_incident_change_markers) | Incident change markers | 9 |
| [monitor_incident_corrective_actions](#monitor_incident_corrective_actions) | Corrective actions | 7 |
| [monitor_incident_notes](#monitor_incident_notes) | Investigation notes | 6 |
| [monitor_incident_severity_changes](#monitor_incident_severity_changes) | Incident severity changes | 9 |
| [monitor_incidents](#monitor_incidents) | Open and resolved monitoring incidents | 32 |
| [monitor_job_attempts](#monitor_job_attempts) | Execution attempts by lease | 8 |
| [monitor_latest_results](#monitor_latest_results) | Latest results by domain | 6 |
| [monitor_lifecycle_events](#monitor_lifecycle_events) | Monitoring lifecycle transitions | 12 |
| [monitor_maintenance_schedules](#monitor_maintenance_schedules) | Maintenance schedules | 9 |
| [monitor_maintenance_targets](#monitor_maintenance_targets) | Scheduled maintenance targets | 2 |
| [monitor_maintenance_windows](#monitor_maintenance_windows) | Actual maintenance windows | 6 |
| [monitor_notification_reads](#monitor_notification_reads) | Notification read receipts by user | 3 |
| [monitor_result_changes](#monitor_result_changes) | Result revisions by domain | 2 |
| [monitor_result_revision](#monitor_result_revision) | Global result revision | 4 |
| [monitor_schedules](#monitor_schedules) | Next scheduled check by domain | 10 |
| [monitor_sla_calendar_versions](#monitor_sla_calendar_versions) | SLA calendar versions | 5 |
| [monitor_sla_target_versions](#monitor_sla_target_versions) | SLA target versions | 5 |
| [monitor_ssl_renewals](#monitor_ssl_renewals) | Certificate renewal history | 10 |
| [monitored_domains](#monitored_domains) | Domain inventory | 42 |
| [scan_jobs](#scan_jobs) | Agent scan jobs | 8 |
| [scan_results](#scan_results) | Agent scan findings | 21 |
| [security_batch_views](#security_batch_views) | Security batch state by owner | 2 |
| [security_job_items](#security_job_items) | Targets in security jobs | 6 |
| [security_scans](#security_scans) | Domain security scan results | 7 |
| [storage_capacity_samples](#storage_capacity_samples) | Daily storage capacity samples | 5 |
| [users](#users) | Accounts and roles | 8 |
| [webshield_rate_limits](#webshield_rate_limits) | Agent request limits | 3 |
| [webshield_rule_manifest](#webshield_rule_manifest) | Rule set version | 4 |
| [yara_rules](#yara_rules) | YARA detection rules | 10 |
| [alert_jobs](#alert_jobs) | Alert job projection | 12 |
| [check_history_daily](#check_history_daily) | Daily aggregates | 9 |
| [check_history_hourly](#check_history_hourly) | Hourly aggregates | 9 |
| [monitor_domain_criticality](#monitor_domain_criticality) | Domain criticality | 4 |
| [monitor_domain_metadata](#monitor_domain_metadata) | Domain metadata | 33 |
| [monitor_domain_profile_settings](#monitor_domain_profile_settings) | Domain profile settings | 7 |
| [monitor_notifications](#monitor_notifications) | Combined notifications | 6 |
| [monitoring_profiles](#monitoring_profiles) | Monitoring profiles | 7 |

## Attributes

## admin_mfa

Table • Administrator second factors.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `user_id` | User ID | uuid | No | — | PK, FK users.user_id |
| `seed_envelope` | Protected second-factor seed | text | No | — |  — |
| `setup_expires_at` | Setup expiration | timestamp with time zone | No | — |  — |
| `enrolled_at` | Enrollment time | timestamp with time zone | Yes | — |  — |
| `last_step` | Last recorded step | bigint | Yes | — |  — |

## admin_mfa_recovery_codes

Table • MFA recovery code digests.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `user_id` | User ID | uuid | No | — | PK, FK admin_mfa.user_id |
| `digest` | Digest | bytea | No | — | PK  |

## agents

Table • Agent identities and key revocations.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `id` | Record ID | uuid | No | `gen_random_uuid()` | PK  |
| `name` | Entity name | character varying(255) | No | — |  — |
| `server_hostname` | Server host name | character varying(255) | Yes | — |  — |
| `server_ip` | Server IP address | character varying(45) | Yes | — |  — |
| `api_key_hash` | API key hash | character varying(64) | No | — |  — |
| `watch_dirs` | Watched directories | jsonb | Yes | — |  — |
| `status` | Record status | character varying(20) | Yes | `'offline'::character varying` |  — |
| `agent_version` | Agent software version | character varying(20) | Yes | — |  — |
| `last_heartbeat` | Last heartbeat | timestamp with time zone | Yes | — |  — |
| `config` | Stored settings | jsonb | Yes | — |  — |
| `created_at` | Creation time | timestamp with time zone | Yes | `CURRENT_TIMESTAMP` |  — |
| `revoked_at` | Revocation time | timestamp with time zone | Yes | — |  — |
| `key_revision` | Key revision | bigint | No | `1` |  — |

## alert_delivery_attempts

Table • Delivery attempts by lease token.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `outbox_id` | Outbox entry ID | integer | No | — | PK, FK alert_outbox.id |
| `lease_token` | Lease token | bigint | No | — | PK  |
| `started_at` | Actual start time | timestamp with time zone | No | — |  — |
| `finished_at` | Finish time | timestamp with time zone | Yes | — |  — |
| `status` | Record status | text | No | `'started'::text` |  — |
| `error_code` | Error code | text | Yes | — |  — |

## alert_delivery_clock

Table • Next permitted delivery time.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `singleton` | Single-row marker | boolean | No | `true` | PK  |
| `next_send_at` | Next delivery time | timestamp with time zone | No | `clock_timestamp()` |  — |

## alert_outbox

Table • Queued alerts and delivery status.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `import_hold` | Imported delivery hold | boolean | No | `false` |  — |
| `id` | Record ID | integer | No | `nextval('alert_outbox_id_seq'::regclass)` | PK  |
| `domain` | Domain name | character varying(255) | No | — |  — |
| `payload` | Stored payload | text | No | — |  — |
| `severity` | Severity | character varying(20) | No | `'info'::character varying` |  — |
| `event_type` | Event type | character varying(50) | Yes | — |  — |
| `status` | Record status | character varying(20) | No | `'pending'::character varying` |  — |
| `attempts` | Attempt count | integer | No | `0` |  — |
| `created_at` | Creation time | timestamp with time zone | No | `CURRENT_TIMESTAMP` |  — |
| `sent_at` | Time sent | timestamp with time zone | Yes | — |  — |
| `event_id` | Event ID | uuid | Yes | — |  — |
| `event_key` | Event key | text | Yes | — |  — |
| `domain_id` | Domain ID | uuid | Yes | — |  — |
| `generation` | Domain monitoring generation | bigint | Yes | — |  — |
| `source_job_id` | Source job ID | uuid | Yes | — |  — |
| `source_seq` | Source sequence | bigint | Yes | — |  — |
| `next_attempt_at` | Next attempt time | timestamp with time zone | No | `clock_timestamp()` |  — |
| `lease_owner` | Lease holder | uuid | Yes | — |  — |
| `lease_token` | Lease token | bigint | No | `0` |  — |
| `lease_until` | Lease expiration | timestamp with time zone | Yes | — |  — |
| `last_error_code` | Last error code | text | Yes | — |  — |
| `terminal_reason` | Reason the job ended | text | Yes | — |  — |
| `sent_provider_id` | Provider message ID | text | Yes | — |  — |
| `alert_job_id` | Associated alert job ID | uuid | Yes | — | FK jobs.job_id |
| `destination_chat_id` | Destination chat ID | text | Yes | — |  — |
| `dispatch_started_at` | Dispatch start time | timestamp with time zone | Yes | — |  — |
| `source_observed_at` | Source observation time | timestamp with time zone | Yes | — |  — |
| `reminder_incident_id` | Incident associated with reminder | uuid | Yes | — | FK monitor_incidents.incident_id |
| `transition_incident_id` | Incident associated with transition | uuid | Yes | — | FK monitor_incidents.incident_id |
| `grouped_into_outbox_id` | Parent outbox entry for grouped delivery | integer | Yes | — | FK alert_outbox.id |
| `channel` | Delivery channel | text | No | `'telegram'::text` |  — |
| `legacy_attempt_count` | Legacy attempt count | integer | No | `0` |  — |
| `report_month` | Reporting month | date | Yes | — |  — |
| `report_pdf` | PDF report content | bytea | Yes | — |  — |
| `report_generation_attempts` | Report generation attempts | integer | No | `0` |  — |

## alert_state

Table • Alert state.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `domain` | Domain name | character varying(255) | No | — | PK  |
| `last_alert_at` | Last alert time | timestamp with time zone | Yes | — |  — |
| `last_status` | Previous status | character varying(20) | Yes | — |  — |
| `last_ssl_grade` | Last certificate grade | character varying(5) | Yes | — |  — |
| `last_days_remain` | Last recorded days remaining | integer | Yes | — |  — |
| `alerted_offline` | Offline alert flag | boolean | Yes | `false` |  — |
| `consecutive_failures` | Consecutive failures | integer | Yes | `0` |  — |
| `alerted_ssl_warn` | Certificate warning flag | boolean | Yes | `false` |  — |
| `alerted_ssl_crit` | Critical certificate alert flag | boolean | Yes | `false` |  — |
| `ssl_warn_last_date` | Last warning date | date | Yes | — |  — |
| `ssl_crit_last_date` | Last critical alert date | date | Yes | — |  — |
| `ssl_exp_last_date` | Last expiration alert date | date | Yes | — |  — |
| `ssl_digest_last_date` | Last digest date | date | Yes | — |  — |
| `offline_since` | Start of offline period | timestamp with time zone | Yes | — |  — |
| `last_escalation_at` | Last escalation time | timestamp with time zone | Yes | — |  — |
| `last_escalation_step` | Last escalation step | integer | Yes | — |  — |
| `latency_spike_last_at` | Last latency spike | timestamp with time zone | Yes | — |  — |
| `consecutive_anomalies` | Consecutive anomalies | integer | Yes | `0` |  — |
| `recovered_at` | Recovery time | timestamp with time zone | Yes | — |  — |
| `status_change_count` | Status change count | integer | Yes | `0` |  — |
| `flap_window_start` | Start of flapping window | timestamp with time zone | Yes | — |  — |
| `flap_last_alert_at` | Last flapping alert time | timestamp with time zone | Yes | — |  — |
| `is_flapping` | Frequent status transition flag | boolean | Yes | `false` |  — |
| `muted_until` | Mute expiration | timestamp with time zone | Yes | — |  — |
| `muted_until_resolved` | Mute until recovery | boolean | Yes | `false` |  — |
| `domain_id` | Domain ID | uuid | Yes | — |  — |
| `generation` | Domain monitoring generation | bigint | No | `1` |  — |
| `last_applied_seq` | Last applied sequence | bigint | No | `0` |  — |
| `alert_revision` | Alert revision | bigint | No | `1` |  — |
| `first_failure_evidence` | First failure evidence | jsonb | Yes | — |  — |
| `first_failure_evidence_expires_at` | First failure evidence expiration | timestamp with time zone | Yes | — |  — |
| `flap_transition_times` | Status transition times | timestamp with time zone[] | No | `'{}'::timestamp with time zone[]` |  — |

## alerts_webshield

Table • WebShield alerts.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `id` | Record ID | uuid | No | `gen_random_uuid()` | PK  |
| `scan_result_id` | Scan result ID | uuid | Yes | — | FK scan_results.id |
| `level` | Level | character varying(10) | No | — |  — |
| `message` | Message text | text | Yes | — |  — |
| `notified_via` | Notification channel | jsonb | Yes | — |  — |
| `notified_at` | Notification time | timestamp with time zone | Yes | `CURRENT_TIMESTAMP` |  — |
| `acknowledged` | Acknowledgement flag | boolean | Yes | `false` |  — |
| `acknowledged_by` | Acknowledging user name | character varying(100) | Yes | — |  — |
| `acknowledged_at` | Acknowledgement time | timestamp with time zone | Yes | — |  — |

## analytics_storage_state

Table • Analytics storage policy state.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `singleton` | Single-row marker | boolean | No | `true` | PK  |
| `raw_removed_before` | Raw data removal boundary | timestamp with time zone | Yes | — |  — |
| `raw_retention_days` | Raw data retention in days | integer | Yes | — |  — |
| `summary_retention_days` | Summary retention in days | integer | Yes | — |  — |
| `compression_after_days` | Days before compression | integer | Yes | — |  — |
| `retention_enabled` | Retention enabled flag | boolean | No | `false` |  — |

## app_config

Table • Application settings.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `key` | Lookup key | character varying(100) | No | — | PK  |
| `value` | Stored value | text | No | — |  — |

## audit_events

Table • Action audit trail.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `id` | Record ID | bigint | No | `nextval('audit_events_id_seq'::regclass)` | PK  |
| `actor` | Actor performing the action | text | No | — |  — |
| `action` | Recorded action | text | No | — |  — |
| `object_id` | Object ID | text | No | — |  — |
| `details` | Additional details | jsonb | No | `'{}'::jsonb` |  — |
| `created_at` | Creation time | timestamp with time zone | No | `CURRENT_TIMESTAMP` |  — |

## auth_sessions

Table • User sessions.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `id` | Record ID | uuid | No | — | PK  |
| `user_id` | User ID | uuid | No | — | FK users.user_id |
| `auth_revision` | Account authorization revision | bigint | No | — |  — |
| `signed_in_at` | Sign-in time | timestamp with time zone | No | — |  — |
| `expires_at` | Expiration time | timestamp with time zone | No | — |  — |
| `revoked_at` | Revocation time | timestamp with time zone | Yes | — |  — |
| `reauthenticated_at` | Last reauthentication time | timestamp with time zone | Yes | — |  — |
| `user_agent` | Client software identifier | text | No | `''::text` |  — |
| `factor` | Authentication factor | text | No | — |  — |

## backup_artifacts

Table • Backup artifacts.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `filename` | File name | text | No | — | PK  |
| `manifest` | Archive metadata | jsonb | No | — |  — |
| `created_at` | Creation time | timestamp with time zone | No | `clock_timestamp()` |  — |
| `job_id` | Job ID | uuid | Yes | — | FK jobs.job_id |
| `status` | Record status | text | No | `'available'::text` |  — |

## backup_clock

Table • Backup schedule state.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `singleton` | Single-row marker | boolean | No | `true` | PK  |
| `last_scheduled_at` | Last scheduled time | timestamp with time zone | No | `clock_timestamp()` |  — |

## backup_log

Table • Backup history.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `id` | Record ID | integer | No | `nextval('backup_log_id_seq'::regclass)` | PK  |
| `filename` | File name | text | No | — |  — |
| `size_bytes` | Size in bytes | integer | Yes | — |  — |
| `status` | Record status | character varying(20) | Yes | — |  — |
| `error` | Error details | text | Yes | — |  — |
| `created_at` | Creation time | timestamp with time zone | No | `now()` |  — |

## check_commit_ledger

Table • Ledger of committed checks.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `job_id` | Job ID | uuid | No | — | PK  |
| `history_id` | History record ID | integer | No | — |  — |
| `checked_at` | Check time | timestamp with time zone | No | — |  — |
| `domain_id` | Domain ID | uuid | Yes | — |  — |
| `generation` | Domain monitoring generation | bigint | Yes | — |  — |
| `lease_token` | Lease token | bigint | Yes | — |  — |
| `observation_seq` | Observation sequence | bigint | Yes | — |  — |
| `committed_at` | Commit time | timestamp with time zone | No | `clock_timestamp()` |  — |

## check_history

Table • Time-stamped observations.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `id` | Record ID | integer | No | `nextval('check_history_id_seq'::regclass)` | PK  |
| `domain` | Domain name | character varying(255) | No | — |  — |
| `checked_at` | Check time | timestamp with time zone | No | — | PK  |
| `http_online` | HTTP reachability | boolean | Yes | — |  — |
| `http_status_code` | HTTP response code | integer | Yes | — |  — |
| `http_latency_ms` | HTTP latency in milliseconds | double precision | Yes | — |  — |
| `http_version` | HTTP version | character varying(20) | Yes | — |  — |
| `http_server` | HTTP server identity | character varying(255) | Yes | — |  — |
| `http_content_type` | HTTP content type | character varying(100) | Yes | — |  — |
| `http_response_size` | Response size | integer | Yes | — |  — |
| `http_redirect_count` | Redirect count | integer | Yes | — |  — |
| `http_final_url` | Final URL after redirects | text | Yes | — |  — |
| `http_note` | HTTP note | text | Yes | — |  — |
| `http_error` | HTTP error | text | Yes | — |  — |
| `ssl_valid` | Certificate validity | boolean | Yes | — |  — |
| `ssl_subject` | Certificate subject | character varying(255) | Yes | — |  — |
| `ssl_issuer` | Certificate issuer | character varying(255) | Yes | — |  — |
| `ssl_expiry_date` | Certificate expiration date | character varying(20) | Yes | — |  — |
| `ssl_issued_date` | Certificate issue date | character varying(20) | Yes | — |  — |
| `ssl_days_remaining` | Days until expiration | integer | Yes | — |  — |
| `ssl_tls_version` | TLS version | character varying(20) | Yes | — |  — |
| `ssl_cipher_suite` | TLS cipher suite | character varying(100) | Yes | — |  — |
| `ssl_grade` | Certificate grade | character varying(5) | Yes | — |  — |
| `ssl_wildcard` | Wildcard certificate flag | boolean | Yes | — |  — |
| `ssl_self_signed` | Self-signed certificate flag | boolean | Yes | — |  — |
| `ssl_verified` | Certificate verification status | boolean | Yes | — |  — |
| `ssl_note` | Certificate notes | text | Yes | — |  — |
| `ssl_error` | Certificate error | text | Yes | — |  — |
| `job_id` | Job ID | uuid | Yes | — |  — |
| `domain_id` | Domain ID | uuid | Yes | — |  — |
| `generation` | Domain monitoring generation | bigint | Yes | — |  — |
| `config_revision` | Configuration revision | bigint | Yes | — |  — |
| `completed_at` | Completion time | timestamp with time zone | Yes | — |  — |
| `total_duration_ms` | Total duration in milliseconds | double precision | Yes | — |  — |
| `failure_stage` | Failure stage | text | Yes | — |  — |
| `evidence` | Recorded evidence | jsonb | Yes | — |  — |
| `result_json` | Structured result | jsonb | Yes | — |  — |
| `observation_seq` | Observation sequence | bigint | Yes | — |  — |

## config_state

Table • Configuration revision.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `singleton` | Single-row marker | boolean | No | `true` | PK  |
| `revision` | Revision | bigint | No | `1` |  — |

## file_baselines

Table • File baselines by agent.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `id` | Record ID | uuid | No | `gen_random_uuid()` | PK  |
| `agent_id` | Agent ID | uuid | Yes | — | FK agents.id |
| `file_path` | File path | text | No | — |  — |
| `file_hash` | File content hash | character varying(64) | No | — |  — |
| `file_size` | File size | integer | Yes | — |  — |
| `last_seen_clean` | Last clean observation | timestamp with time zone | Yes | `CURRENT_TIMESTAMP` |  — |

## foundation_metadata

Table • Initial system metadata.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `singleton` | Single-row marker | boolean | No | `true` | PK  |
| `created_at` | Creation time | timestamp with time zone | No | `CURRENT_TIMESTAMP` |  — |

## incidents

Table • Historical incidents.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `id` | Record ID | integer | No | `nextval('incidents_id_seq'::regclass)` | PK  |
| `domain` | Domain name | character varying(255) | No | — |  — |
| `started_at` | Actual start time | timestamp with time zone | No | — |  — |
| `resolved_at` | Resolution time | timestamp with time zone | Yes | — |  — |
| `duration_secs` | Duration in seconds | integer | Yes | — |  — |
| `trigger_reason` | Trigger reason | character varying(500) | Yes | — |  — |
| `resolved` | Resolution flag | boolean | No | `false` |  — |

## jobs

Table • Shared job queue.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `job_id` | Job ID | uuid | No | — | PK  |
| `parent_job_id` | Parent job ID | uuid | Yes | — | FK jobs.job_id |
| `job_role` | Job role within a group | text | No | — |  — |
| `job_type` | Job type | text | No | — |  — |
| `source_kind` | Origin type | text | No | — |  — |
| `owner_id` | Owner ID | uuid | No | — |  — |
| `owner_name` | Owner name | text | No | — |  — |
| `idempotency_key` | Request replay key | text | Yes | — |  — |
| `payload_hash` | Payload hash | text | No | — |  — |
| `domain` | Domain name | text | Yes | — |  — |
| `domain_id` | Domain ID | uuid | Yes | — |  — |
| `generation` | Domain monitoring generation | bigint | Yes | — |  — |
| `config_revision` | Configuration revision | bigint | Yes | — |  — |
| `timeout_seconds` | Timeout in seconds | integer | No | — |  — |
| `tls_port` | TLS port | integer | No | — |  — |
| `override_pause` | Override paused status | boolean | No | `false` |  — |
| `status` | Record status | text | Yes | — |  — |
| `submitted_at` | Submission time | timestamp with time zone | No | `clock_timestamp()` |  — |
| `started_at` | Actual start time | timestamp with time zone | Yes | — |  — |
| `network_not_after` | Network deadline | timestamp with time zone | Yes | — |  — |
| `finished_at` | Finish time | timestamp with time zone | Yes | — |  — |
| `error_code` | Error code | text | Yes | — |  — |
| `result` | Stored result | jsonb | Yes | — |  — |
| `schedule_revision` | Schedule revision | bigint | Yes | — |  — |
| `scheduled_for` | Planned execution time | timestamp with time zone | Yes | — |  — |
| `lease_owner` | Lease holder | uuid | Yes | — |  — |
| `lease_token` | Lease token | bigint | Yes | — |  — |
| `lease_until` | Lease expiration | timestamp with time zone | Yes | — |  — |
| `observation_seq` | Observation sequence | bigint | Yes | — |  — |
| `observed_at` | Observation time | timestamp with time zone | Yes | — |  — |
| `claim_count` | Number of claims | integer | No | `0` |  — |
| `recovery_count` | Recovery count | integer | No | `0` |  — |
| `not_before` | Earliest eligible time | timestamp with time zone | No | `clock_timestamp()` |  — |
| `alert_payload` | Alert payload | jsonb | No | `'{}'::jsonb` |  — |
| `security_auth_revision` | Scan authorization revision | bigint | Yes | — |  — |
| `security_url` | Security check URL | text | Yes | — |  — |
| `submission_request_id` | Original request ID | uuid | Yes | — |  — |
| `diagnostic_only` | Diagnostic-only flag | boolean | No | `false` |  — |

## monitor_dashboard_filters

Table • Saved dashboard filters by user.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `user_id` | User ID | uuid | No | — | PK, FK users.user_id |
| `status` | Record status | text | No | — |  — |
| `tag` | Label | text | Yes | — |  — |
| `domain_id` | Domain ID | uuid | Yes | — | FK monitored_domains.domain_id |

## monitor_dns_history

Table • DNS history.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `domain_id` | Domain ID | uuid | No | — | PK, FK monitored_domains.domain_id |
| `generation` | Domain monitoring generation | bigint | No | — | PK  |
| `observation_seq` | Observation sequence | bigint | No | — | PK  |
| `observed_at` | Observation time | timestamp with time zone | No | — |  — |
| `addresses` | Resolved addresses | jsonb | No | — |  — |
| `previous_addresses` | Previous addresses | jsonb | Yes | — |  — |

## monitor_domain_favorites

Table • Favorite domains by user.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `user_id` | User ID | uuid | No | — | PK, FK users.user_id |
| `domain_id` | Domain ID | uuid | No | — | PK, FK monitored_domains.domain_id |

## monitor_domain_state

Table • Domain monitoring state.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `domain_id` | Domain ID | uuid | No | — | PK, FK monitored_domains.domain_id |
| `generation` | Domain monitoring generation | bigint | No | — |  — |
| `last_allocated_seq` | Last allocated sequence | bigint | No | `0` |  — |
| `last_allocated_observed_at` | Last allocated observation time | timestamp with time zone | Yes | — |  — |
| `last_applied_seq` | Last applied sequence | bigint | No | `0` |  — |
| `active_job_id` | Current job ID | uuid | Yes | — | FK jobs.job_id |
| `lease_fence_counter` | Lease fencing counter | bigint | No | `0` |  — |
| `active_lease_token` | Current lease token | bigint | Yes | — |  — |
| `active_lease_owner` | Current lease owner | uuid | Yes | — |  — |
| `active_lease_until` | Current lease expiration | timestamp with time zone | Yes | — |  — |
| `latest_result` | Most recent result | jsonb | Yes | — |  — |
| `updated_at` | Last update time | timestamp with time zone | No | `clock_timestamp()` |  — |
| `dns_comparison_state` | DNS comparison state | jsonb | Yes | — |  — |
| `ssl_certificate_state` | Certificate state | jsonb | Yes | — |  — |
| `redirect_destination_state` | Redirect destination state | jsonb | Yes | — |  — |
| `title_comparison_state` | Title comparison state | jsonb | Yes | — |  — |
| `response_size_baseline` | Reference response size | jsonb | Yes | — |  — |
| `html_element_state` | HTML element state | jsonb | Yes | — |  — |
| `http_header_state` | HTTP header state | jsonb | Yes | — |  — |

## monitor_incident_change_markers

Table • Incident change markers.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `id` | Record ID | bigint | No | GENERATED ALWAYS AS IDENTITY | PK  |
| `incident_id` | Incident ID | uuid | No | — | FK monitor_incidents.incident_id |
| `change_kind` | Type of change | text | No | — |  — |
| `version` | Version | text | No | — |  — |
| `note` | Note | text | No | — |  — |
| `author_user_id` | Author ID | uuid | No | — |  — |
| `author` | Author name | text | No | — |  — |
| `occurred_at` | Event time | timestamp with time zone | No | — |  — |
| `recorded_at` | Recording time | timestamp with time zone | No | — |  — |

## monitor_incident_corrective_actions

Table • Corrective actions.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `id` | Record ID | bigint | No | GENERATED ALWAYS AS IDENTITY | PK  |
| `incident_id` | Incident ID | uuid | No | — | FK monitor_incidents.incident_id |
| `author_user_id` | Author ID | uuid | No | — |  — |
| `author` | Author name | text | No | — |  — |
| `created_at` | Creation time | timestamp with time zone | No | `clock_timestamp()` |  — |
| `action` | Recorded action | text | No | — |  — |
| `outcome` | Final outcome | text | No | — |  — |

## monitor_incident_notes

Table • Investigation notes.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `id` | Record ID | bigint | No | GENERATED ALWAYS AS IDENTITY | PK  |
| `incident_id` | Incident ID | uuid | No | — | FK monitor_incidents.incident_id |
| `author_user_id` | Author ID | uuid | No | — |  — |
| `author` | Author name | text | No | — |  — |
| `created_at` | Creation time | timestamp with time zone | No | `clock_timestamp()` |  — |
| `body` | Text content | text | No | — |  — |

## monitor_incident_severity_changes

Table • Incident severity changes.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `id` | Record ID | bigint | No | GENERATED ALWAYS AS IDENTITY | PK  |
| `incident_id` | Incident ID | uuid | No | — | FK monitor_incidents.incident_id |
| `observed_at` | Observation time | timestamp with time zone | No | — |  — |
| `generation` | Domain monitoring generation | bigint | No | — |  — |
| `observation_seq` | Observation sequence | bigint | No | — |  — |
| `previous_severity` | Previous severity | text | No | — |  — |
| `severity` | Severity | text | No | — |  — |
| `failure_kind` | Failure type | text | No | — |  — |
| `domain_criticality` | Domain criticality | text | Yes | — |  — |

## monitor_incidents

Table • Open and resolved monitoring incidents.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `incident_id` | Incident ID | uuid | No | — | PK  |
| `domain_id` | Domain ID | uuid | No | — | FK monitored_domains.domain_id |
| `domain` | Domain name | text | No | — |  — |
| `opening_generation` | Opening generation | bigint | No | — |  — |
| `opening_seq` | Opening sequence | bigint | No | — |  — |
| `opened_at` | Opening time | timestamp with time zone | No | — |  — |
| `trigger_reason` | Trigger reason | text | No | — |  — |
| `resolved_at` | Resolution time | timestamp with time zone | Yes | — |  — |
| `closing_generation` | Generation at close | bigint | Yes | — |  — |
| `closing_seq` | Sequence at close | bigint | Yes | — |  — |
| `resolved` | Resolution flag | boolean | No | `false` |  — |
| `created_at` | Creation time | timestamp with time zone | No | `clock_timestamp()` |  — |
| `severity` | Severity | text | No | `'critical'::text` |  — |
| `first_failed_at` | First failure time | timestamp with time zone | Yes | — |  — |
| `first_failure_evidence` | First failure evidence | jsonb | Yes | — |  — |
| `first_failure_evidence_expires_at` | First failure evidence expiration | timestamp with time zone | Yes | — |  — |
| `recovery_successes` | Successful recovery checks | integer | No | `0` |  — |
| `recovery_generation` | Recovery generation | bigint | Yes | — |  — |
| `acknowledged_by_user_id` | Acknowledging user ID | uuid | Yes | — |  — |
| `acknowledged_by` | Acknowledging user name | text | Yes | — |  — |
| `acknowledged_at` | Acknowledgement time | timestamp with time zone | Yes | — |  — |
| `rca_revision` | Analysis revision | bigint | No | `0` |  — |
| `rca_status` | Analysis status | text | Yes | — |  — |
| `rca_body` | Root cause analysis | text | Yes | — |  — |
| `rca_updated_by_user_id` | Analysis editor ID | uuid | Yes | — |  — |
| `rca_updated_by` | Analysis editor | text | Yes | — |  — |
| `rca_updated_at` | Analysis update time | timestamp with time zone | Yes | — |  — |
| `failure_kind` | Failure type | text | Yes | — |  — |
| `last_reminder_at` | Last reminder time | timestamp with time zone | Yes | — |  — |
| `reminder_sequence` | Reminder sequence | bigint | No | `0` |  — |
| `opening_service_type` | Affected service at incident opening | text | Yes | — |  — |
| `opening_failure_kind` | Initial failure type | text | Yes | — |  — |

## monitor_job_attempts

Table • Execution attempts by lease.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `job_id` | Job ID | uuid | No | — | PK, FK jobs.job_id |
| `lease_token` | Lease token | bigint | No | — | PK  |
| `observation_seq` | Observation sequence | bigint | No | — |  — |
| `claimed_at` | Claim time | timestamp with time zone | No | `clock_timestamp()` |  — |
| `network_not_after` | Network deadline | timestamp with time zone | No | — |  — |
| `ended_at` | Actual end time | timestamp with time zone | Yes | — |  — |
| `outcome` | Final outcome | text | Yes | — |  — |
| `failure_code` | Failure code | text | Yes | — |  — |

## monitor_latest_results

Table • Latest results by domain.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `domain_id` | Domain ID | uuid | No | — | PK, FK monitored_domains.domain_id |
| `generation` | Domain monitoring generation | bigint | No | — |  — |
| `history_id` | History record ID | integer | No | — |  — |
| `checked_at` | Check time | timestamp with time zone | No | — |  — |
| `result_json` | Structured result | jsonb | No | — |  — |
| `observation_seq` | Observation sequence | bigint | No | `0` |  — |

## monitor_lifecycle_events

Table • Monitoring lifecycle transitions.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `id` | Record ID | bigint | No | `nextval('monitor_lifecycle_events_id_seq'::regclass)` | PK  |
| `domain_id` | Domain ID | uuid | No | — |  — |
| `generation` | Domain monitoring generation | bigint | No | — |  — |
| `effective_at` | Time of effect | timestamp with time zone | No | `CURRENT_TIMESTAMP` |  — |
| `schedule_revision` | Schedule revision | bigint | No | `1` |  — |
| `config_revision` | Configuration revision | bigint | No | `1` |  — |
| `action` | Recorded action | text | No | `'legacy-import'::text` |  — |
| `is_active` | Active flag | boolean | No | — |  — |
| `in_use` | Schedule participation flag | boolean | No | — |  — |
| `retired` | Retirement flag | boolean | No | — |  — |
| `interval_seconds` | Interval in seconds | integer | Yes | — |  — |
| `actor` | Actor performing the action | text | No | — |  — |

## monitor_maintenance_schedules

Table • Maintenance schedules.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `id` | Record ID | uuid | No | — | PK  |
| `scope` | Scope | text | No | — |  — |
| `target` | Target | text | No | — |  — |
| `reason` | Reason for action | text | No | — |  — |
| `mute` | Mute flag | boolean | No | — |  — |
| `exclude_sla` | Exclude from SLA calculations | boolean | No | — |  — |
| `recurrence` | Recurrence pattern | text | No | — |  — |
| `created_at` | Creation time | timestamp with time zone | No | `clock_timestamp()` |  — |
| `created_by` | Creator | text | No | — |  — |

## monitor_maintenance_targets

Table • Scheduled maintenance targets.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `schedule_id` | Schedule ID | uuid | No | — | PK, FK monitor_maintenance_schedules.id |
| `domain_id` | Domain ID | uuid | No | — | PK, FK monitored_domains.domain_id |

## monitor_maintenance_windows

Table • Actual maintenance windows.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `id` | Record ID | bigint | No | GENERATED ALWAYS AS IDENTITY | PK  |
| `schedule_id` | Schedule ID | uuid | No | — | FK monitor_maintenance_schedules.id |
| `starts_at` | Period start | timestamp with time zone | No | — |  — |
| `ends_at` | Period end | timestamp with time zone | No | — |  — |
| `summary` | Summary | jsonb | Yes | — |  — |
| `summarized_at` | Summary creation time | timestamp with time zone | Yes | — |  — |

## monitor_notification_reads

Table • Notification read receipts by user.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `user_id` | User ID | uuid | No | — | PK, FK users.user_id |
| `notification_id` | Notification ID | integer | No | — | PK, FK alert_outbox.id |
| `read_at` | Read time | timestamp with time zone | No | `clock_timestamp()` |  — |

## monitor_result_changes

Table • Result revisions by domain.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `domain` | Domain name | character varying(255) | No | — | PK  |
| `revision` | Revision | bigint | No | — |  — |

## monitor_result_revision

Table • Global result revision.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `singleton` | Single-row marker | boolean | No | `true` | PK  |
| `revision` | Revision | bigint | No | `0` |  — |
| `reset_revision` | Reset revision | bigint | No | `0` |  — |
| `min_revision` | Minimum revision | bigint | Yes | — |  — |

## monitor_schedules

Table • Next scheduled check by domain.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `domain_id` | Domain ID | uuid | No | — | PK, FK monitored_domains.domain_id |
| `generation` | Domain monitoring generation | bigint | No | — |  — |
| `schedule_revision` | Schedule revision | bigint | No | — |  — |
| `enabled` | Enabled flag | boolean | No | — |  — |
| `anchor_at` | Reference time | timestamp with time zone | No | — |  — |
| `interval_seconds` | Interval in seconds | integer | No | — |  — |
| `next_due_at` | Next scheduled check | timestamp with time zone | No | — |  — |
| `coalesced_slots_count` | Number of merged time slots | bigint | No | `0` |  — |
| `last_completed_job_id` | Last completed job ID | uuid | Yes | — |  — |
| `updated_at` | Last update time | timestamp with time zone | No | `clock_timestamp()` |  — |

## monitor_sla_calendar_versions

Table • SLA calendar versions.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `revision` | Revision | uuid | No | `gen_random_uuid()` | PK  |
| `domain_id` | Domain ID | uuid | No | — | FK monitored_domains.domain_id |
| `calendar` | Service calendar | jsonb | No | — |  — |
| `effective_from` | Start of validity | timestamp with time zone | No | — |  — |
| `author_user_id` | Author ID | uuid | No | — |  — |

## monitor_sla_target_versions

Table • SLA target versions.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `revision` | Revision | uuid | No | `gen_random_uuid()` | PK  |
| `domain_id` | Domain ID | uuid | No | — | FK monitored_domains.domain_id |
| `target_ppm` | Target in parts per million | integer | No | — |  — |
| `effective_from` | Start of validity | timestamp with time zone | No | — |  — |
| `author_user_id` | Author ID | uuid | No | — |  — |

## monitor_ssl_renewals

Table • Certificate renewal history.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `domain_id` | Domain ID | uuid | No | — | PK, FK monitored_domains.domain_id |
| `generation` | Domain monitoring generation | bigint | No | — | PK  |
| `observation_seq` | Observation sequence | bigint | No | — | PK  |
| `observed_at` | Observation time | timestamp with time zone | No | — |  — |
| `previous_fingerprint` | Previous fingerprint | text | No | — |  — |
| `fingerprint` | Fingerprint | text | No | — |  — |
| `previous_not_before` | Previous validity start | timestamp with time zone | No | — |  — |
| `previous_not_after` | Previous expiration | timestamp with time zone | No | — |  — |
| `not_before` | Earliest eligible time | timestamp with time zone | No | — |  — |
| `not_after` | End of validity | timestamp with time zone | No | — |  — |

## monitored_domains

Table • Domain inventory.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `domain` | Domain name | character varying(255) | No | — | PK  |
| `added_at` | Time added | timestamp with time zone | No | — |  — |
| `tags` | Labels | character varying(500) | Yes | `''::character varying` |  — |
| `unit_owner` | Responsible unit | character varying(255) | Yes | — |  — |
| `pic_name` | Responsible contact name | character varying(255) | Yes | — |  — |
| `pic_contact` | Responsible contact details | character varying(255) | Yes | — |  — |
| `description` | Description | text | Yes | — |  — |
| `environment` | Service environment | character varying(50) | Yes | — |  — |
| `is_public` | Public visibility flag | boolean | No | `true` |  — |
| `is_active` | Active flag | boolean | No | `true` |  — |
| `in_use` | Schedule participation flag | boolean | No | `true` |  — |
| `service_type` | Service type | character varying(100) | Yes | — |  — |
| `scan_interval_override` | Custom scan interval | integer | Yes | — |  — |
| `public_label` | Public label | character varying(100) | Yes | — |  — |
| `domain_id` | Domain ID | uuid | No | `gen_random_uuid()` |  — |
| `generation` | Domain monitoring generation | bigint | No | `1` |  — |
| `schedule_revision` | Schedule revision | bigint | No | `1` |  — |
| `retired_at` | Retirement time | timestamp with time zone | Yes | — |  — |
| `managed` | Managed inventory flag | boolean | No | `true` |  — |
| `allow_http_fallback` | Allow fallback to HTTP | boolean | No | `false` |  — |
| `health_policy` | Health policy | text | No | `'legacy_lt500'::text` |  — |
| `accepted_http_status_codes` | Accepted HTTP status codes | smallint[] | Yes | — |  — |
| `required_http_keyword` | Required response keyword | text | Yes | — |  — |
| `forbidden_http_keyword` | Disallowed response keyword | text | Yes | — |  — |
| `expected_http_title` | Expected page title | text | Yes | — |  — |
| `expected_http_final_url` | Expected final HTTP URL | text | Yes | — |  — |
| `check_timeout_override` | Custom check timeout | integer | Yes | — |  — |
| `latency_threshold_ms` | Latency threshold in milliseconds | integer | Yes | — |  — |
| `ssl_warn_days_override` | Custom warning threshold | integer | Yes | — |  — |
| `ssl_critical_days_override` | Custom critical threshold | integer | Yes | — |  — |
| `failure_confirmations_override` | Domain-specific confirmation count | integer | Yes | — |  — |
| `monitoring_profile` | Monitoring profile | text | No | `'standard'::text` |  — |
| `criticality` | Criticality | text | Yes | — |  — |
| `metadata_revision` | Metadata revision | bigint | No | `0` |  — |
| `monitoring_endpoints` | Monitored endpoints | jsonb | No | `'[]'::jsonb` |  — |
| `min_response_size_bytes` | Lower response size bound in bytes | integer | Yes | — |  — |
| `max_response_size_bytes` | Upper response size bound in bytes | integer | Yes | — |  — |
| `operational_note` | Operations note | text | Yes | — |  — |
| `operational_note_updated_at` | Last note update | timestamp with time zone | Yes | — |  — |
| `operational_note_updated_by` | Last note editor | text | Yes | — |  — |
| `http_title_tracking` | Page title tracking | jsonb | Yes | — |  — |
| `stable_html_selectors` | Stable HTML selectors | jsonb | No | `'[]'::jsonb` |  — |

## scan_jobs

Table • Agent scan jobs.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `id` | Record ID | uuid | No | `gen_random_uuid()` | PK  |
| `agent_id` | Agent ID | uuid | Yes | — | FK agents.id |
| `job_type` | Job type | character varying(20) | Yes | — |  — |
| `status` | Record status | character varying(20) | Yes | `'pending'::character varying` |  — |
| `started_at` | Actual start time | timestamp with time zone | Yes | — |  — |
| `finished_at` | Finish time | timestamp with time zone | Yes | — |  — |
| `summary` | Summary | jsonb | Yes | — |  — |
| `created_at` | Creation time | timestamp with time zone | Yes | `CURRENT_TIMESTAMP` |  — |

## scan_results

Table • Agent scan findings.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `id` | Record ID | uuid | No | `gen_random_uuid()` | PK  |
| `agent_id` | Agent ID | uuid | Yes | — | FK agents.id |
| `file_path` | File path | text | No | — |  — |
| `file_hash` | File content hash | character varying(64) | Yes | — |  — |
| `file_size` | File size | integer | Yes | — |  — |
| `risk_score` | Risk score | integer | Yes | — |  — |
| `risk_level` | Risk category | character varying(10) | Yes | — |  — |
| `threat_type` | Threat type | character varying(50) | Yes | — |  — |
| `yara_matches` | YARA rule matches | jsonb | Yes | — |  — |
| `ast_findings` | Syntax tree findings | jsonb | Yes | — |  — |
| `entropy_score` | Entropy score | double precision | Yes | — |  — |
| `ml_confidence` | Model confidence | double precision | Yes | — |  — |
| `metadata_json` | Structured metadata | jsonb | Yes | — |  — |
| `status` | Record status | character varying(20) | Yes | `'pending'::character varying` |  — |
| `scanned_at` | Scan time | timestamp with time zone | Yes | `CURRENT_TIMESTAMP` |  — |
| `event_id` | Event ID | uuid | Yes | — |  — |
| `event_type` | Event type | text | No | `'file_content'::text` |  — |
| `observed_at` | Observation time | timestamp with time zone | Yes | — |  — |
| `payload_sha256` | SHA-256 digest of payload | text | Yes | — |  — |
| `evidence_detail` | Evidence details | text | No | `'legacy_import'::text` |  — |
| `rule_version` | Rule version | bigint | Yes | — |  — |

## security_batch_views

Table • Security batch state by owner.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `owner_id` | Owner ID | uuid | No | — | PK  |
| `job_id` | Job ID | uuid | Yes | — | FK jobs.job_id |

## security_job_items

Table • Targets in security jobs.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `job_id` | Job ID | uuid | No | — | PK, FK jobs.job_id |
| `domain` | Domain name | text | No | — | PK  |
| `domain_id` | Domain ID | uuid | No | — |  — |
| `generation` | Domain monitoring generation | bigint | No | — |  — |
| `status` | Record status | text | No | `'pending'::text` |  — |
| `result` | Stored result | jsonb | Yes | — |  — |

## security_scans

Table • Domain security scan results.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `id` | Record ID | integer | No | `nextval('security_scans_id_seq'::regclass)` | PK  |
| `domain` | Domain name | character varying(255) | No | — |  — |
| `scanned_at` | Scan time | timestamp with time zone | No | `CURRENT_TIMESTAMP` |  — |
| `overall_score` | Overall score | integer | Yes | — |  — |
| `overall_grade` | Overall grade | character varying(2) | Yes | — |  — |
| `result_json` | Structured result | jsonb | No | — |  — |
| `source_job_id` | Source job ID | uuid | Yes | — | FK jobs.job_id |

## storage_capacity_samples

Table • Daily storage capacity samples.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `scope` | Scope | text | No | — | PK  |
| `source_key` | Source key | text | No | — | PK  |
| `sample_day` | Sample date | date | No | — | PK  |
| `sampled_at` | Sampling time | timestamp with time zone | No | — |  — |
| `sample_bytes` | Sample size in bytes | bigint | No | — |  — |

## users

Table • Accounts and roles.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `username` | Account name | character varying(100) | No | — | PK  |
| `password_hash` | Password hash | character varying(255) | No | — |  — |
| `role` | Account role | character varying(20) | No | `'user'::character varying` |  — |
| `is_active` | Active flag | boolean | No | `true` |  — |
| `created_at` | Creation time | timestamp with time zone | Yes | — |  — |
| `last_login_at` | Last sign-in time | timestamp with time zone | Yes | — |  — |
| `user_id` | User ID | uuid | No | `gen_random_uuid()` |  — |
| `auth_revision` | Account authorization revision | bigint | No | `1` |  — |

## webshield_rate_limits

Table • Agent request limits.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `agent_id` | Agent ID | uuid | No | — | PK, FK agents.id |
| `window_at` | Time window reference | timestamp with time zone | No | `now()` |  — |
| `requests` | Request count | integer | No | `0` |  — |

## webshield_rule_manifest

Table • Rule set version.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `singleton` | Single-row marker | boolean | No | `true` | PK  |
| `version` | Version | bigint | No | `0` |  — |
| `sha256` | SHA-256 digest | text | No | — |  — |
| `rules` | Rule set | jsonb | No | `'[]'::jsonb` |  — |

## yara_rules

Table • YARA detection rules.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `id` | Record ID | uuid | No | `gen_random_uuid()` | PK  |
| `name` | Entity name | character varying(255) | No | — |  — |
| `content` | Stored content | text | No | — |  — |
| `category` | Record category | character varying(50) | Yes | — |  — |
| `is_active` | Active flag | boolean | Yes | `true` |  — |
| `version` | Version | integer | Yes | `1` |  — |
| `created_by` | Creator | character varying(100) | Yes | — |  — |
| `created_at` | Creation time | timestamp with time zone | Yes | `CURRENT_TIMESTAMP` |  — |
| `updated_at` | Last update time | timestamp with time zone | Yes | `CURRENT_TIMESTAMP` |  — |
| `validation_status` | Validation outcome | text | No | `'unverified'::text` |  — |

## alert_jobs

View • Alert job projection.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `id` | Record ID | uuid | Yes | — |  — |
| `owner_id` | Owner ID | uuid | Yes | — |  — |
| `kind` | Record kind | text | Yes | — |  — |
| `status` | Record status | text | Yes | — |  — |
| `payload` | Stored payload | jsonb | Yes | — |  — |
| `idempotency_key` | Request replay key | text | Yes | — |  — |
| `submitted_at` | Submission time | timestamp with time zone | Yes | — |  — |
| `finished_at` | Finish time | timestamp with time zone | Yes | — |  — |
| `error_code` | Error code | text | Yes | — |  — |
| `lease_owner` | Lease holder | uuid | Yes | — |  — |
| `lease_token` | Lease token | bigint | Yes | — |  — |
| `lease_until` | Lease expiration | timestamp with time zone | Yes | — |  — |

## check_history_daily

View • Daily aggregates.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `domain` | Domain name | character varying(255) | Yes | — |  — |
| `bucket` | Start of aggregation interval | timestamp with time zone | Yes | — |  — |
| `total` | Total count | bigint | Yes | — |  — |
| `online` | Online sample count | bigint | Yes | — |  — |
| `offline` | Offline sample count | bigint | Yes | — |  — |
| `latency_count` | Latency sample count | bigint | Yes | — |  — |
| `latency_sum` | Sum of latency samples | double precision | Yes | — |  — |
| `min_ms` | Minimum in milliseconds | double precision | Yes | — |  — |
| `max_ms` | Maximum in milliseconds | double precision | Yes | — |  — |

## check_history_hourly

View • Hourly aggregates.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `domain` | Domain name | character varying(255) | Yes | — |  — |
| `bucket` | Start of aggregation interval | timestamp with time zone | Yes | — |  — |
| `total` | Total count | bigint | Yes | — |  — |
| `online` | Online sample count | bigint | Yes | — |  — |
| `offline` | Offline sample count | bigint | Yes | — |  — |
| `latency_count` | Latency sample count | bigint | Yes | — |  — |
| `latency_sum` | Sum of latency samples | double precision | Yes | — |  — |
| `min_ms` | Minimum in milliseconds | double precision | Yes | — |  — |
| `max_ms` | Maximum in milliseconds | double precision | Yes | — |  — |

## monitor_domain_criticality

View • Domain criticality.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `domain_id` | Domain ID | uuid | Yes | — |  — |
| `criticality` | Criticality | text | Yes | — |  — |
| `priority_boost_seconds` | Priority adjustment in seconds | integer | Yes | — |  — |
| `default_incident_severity` | Initial incident severity | text | Yes | — |  — |

## monitor_domain_metadata

View • Domain metadata.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `domain` | Domain name | character varying(255) | Yes | — |  — |
| `added_at` | Time added | timestamp with time zone | Yes | — |  — |
| `tags` | Labels | character varying(500) | Yes | — |  — |
| `unit_owner` | Responsible unit | character varying(255) | Yes | — |  — |
| `pic_name` | Responsible contact name | character varying(255) | Yes | — |  — |
| `pic_contact` | Responsible contact details | character varying(255) | Yes | — |  — |
| `description` | Description | text | Yes | — |  — |
| `environment` | Service environment | character varying(50) | Yes | — |  — |
| `is_public` | Public visibility flag | boolean | Yes | — |  — |
| `is_active` | Active flag | boolean | Yes | — |  — |
| `in_use` | Schedule participation flag | boolean | Yes | — |  — |
| `service_type` | Service type | character varying(100) | Yes | — |  — |
| `scan_interval_override` | Custom scan interval | integer | Yes | — |  — |
| `public_label` | Public label | character varying(100) | Yes | — |  — |
| `domain_id` | Domain ID | uuid | Yes | — |  — |
| `generation` | Domain monitoring generation | bigint | Yes | — |  — |
| `schedule_revision` | Schedule revision | bigint | Yes | — |  — |
| `retired_at` | Retirement time | timestamp with time zone | Yes | — |  — |
| `managed` | Managed inventory flag | boolean | Yes | — |  — |
| `allow_http_fallback` | Allow fallback to HTTP | boolean | Yes | — |  — |
| `health_policy` | Health policy | text | Yes | — |  — |
| `accepted_http_status_codes` | Accepted HTTP status codes | smallint[] | Yes | — |  — |
| `required_http_keyword` | Required response keyword | text | Yes | — |  — |
| `forbidden_http_keyword` | Disallowed response keyword | text | Yes | — |  — |
| `expected_http_title` | Expected page title | text | Yes | — |  — |
| `expected_http_final_url` | Expected final HTTP URL | text | Yes | — |  — |
| `check_timeout_override` | Custom check timeout | integer | Yes | — |  — |
| `latency_threshold_ms` | Latency threshold in milliseconds | integer | Yes | — |  — |
| `ssl_warn_days_override` | Custom warning threshold | integer | Yes | — |  — |
| `ssl_critical_days_override` | Custom critical threshold | integer | Yes | — |  — |
| `failure_confirmations_override` | Domain-specific confirmation count | integer | Yes | — |  — |
| `monitoring_profile` | Monitoring profile | text | Yes | — |  — |
| `effective_monitoring` | Effective monitoring settings | jsonb | Yes | — |  — |

## monitor_domain_profile_settings

View • Domain profile settings.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `domain_id` | Domain ID | uuid | Yes | — |  — |
| `scan_interval_override` | Custom scan interval | integer | Yes | — |  — |
| `check_timeout_override` | Custom check timeout | integer | Yes | — |  — |
| `latency_threshold_ms` | Latency threshold in milliseconds | integer | Yes | — |  — |
| `ssl_warn_days_override` | Custom warning threshold | integer | Yes | — |  — |
| `ssl_critical_days_override` | Custom critical threshold | integer | Yes | — |  — |
| `failure_confirmations_override` | Domain-specific confirmation count | integer | Yes | — |  — |

## monitor_notifications

View • Combined notifications.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `id` | Record ID | integer | Yes | — |  — |
| `domain` | Domain name | character varying(255) | Yes | — |  — |
| `severity` | Severity | character varying(20) | Yes | — |  — |
| `event_type` | Event type | character varying(50) | Yes | — |  — |
| `created_at` | Creation time | timestamp with time zone | Yes | — |  — |
| `incident_id` | Incident ID | uuid | Yes | — |  — |

## monitoring_profiles

View • Monitoring profiles.

| Column | Meaning | SQL type | Nullable | Default | Key or reference |
|---|---|---|---|---|---|
| `name` | Entity name | text | Yes | — |  — |
| `interval_seconds` | Interval in seconds | integer | Yes | — |  — |
| `timeout_seconds` | Timeout in seconds | integer | Yes | — |  — |
| `latency_ms` | Latency in milliseconds | integer | Yes | — |  — |
| `ssl_warn_days` | Warning threshold in days | integer | Yes | — |  — |
| `ssl_critical_days` | Critical threshold in days | integer | Yes | — |  — |
| `failure_confirmations` | Failure confirmation count | integer | Yes | — |  — |
