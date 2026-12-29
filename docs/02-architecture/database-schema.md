# PostgreSQL schema

> Document type • Physical database reference for developers | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../README.md) · [Glossary](../glossary.md) · [Index](README.md) · [Data dictionary](../01-requirements/data-dictionary.md) · [ERD](../01-requirements/ERD.md)

The `public` schema comes from [66 migrations](../../backend/migrations) applied in order to an isolated PostgreSQL 16 instance with TimescaleDB 2.17.2. The catalog covers 55 tables and 8 views, with 620 columns across both. It excludes extension internals, SQLx migration tracking, and manual server changes. The [analytics migration](../../backend/migrations/0008_analytics.sql) turns `check_history` into a time-partitioned hypertable and defines two continuous aggregates, `check_history_hourly` and `check_history_daily`.

## Physical structure

PostgreSQL reports 197 constraints and 122 indexes. The definitions below use PostgreSQL’s normalized output. Use the migrations to rebuild the database so that dependencies, functions, and TimescaleDB policies are applied in order.

[admin_mfa](#admin_mfa) · [admin_mfa_recovery_codes](#admin_mfa_recovery_codes) · [agents](#agents) · [alert_delivery_attempts](#alert_delivery_attempts) · [alert_delivery_clock](#alert_delivery_clock) · [alert_outbox](#alert_outbox) · [alert_state](#alert_state) · [alerts_webshield](#alerts_webshield) · [analytics_storage_state](#analytics_storage_state) · [app_config](#app_config) · [audit_events](#audit_events) · [auth_sessions](#auth_sessions) · [backup_artifacts](#backup_artifacts) · [backup_clock](#backup_clock) · [backup_log](#backup_log) · [check_commit_ledger](#check_commit_ledger) · [check_history](#check_history) · [config_state](#config_state) · [file_baselines](#file_baselines) · [foundation_metadata](#foundation_metadata) · [incidents](#incidents) · [jobs](#jobs) · [monitor_dashboard_filters](#monitor_dashboard_filters) · [monitor_dns_history](#monitor_dns_history) · [monitor_domain_favorites](#monitor_domain_favorites) · [monitor_domain_state](#monitor_domain_state) · [monitor_incident_change_markers](#monitor_incident_change_markers) · [monitor_incident_corrective_actions](#monitor_incident_corrective_actions) · [monitor_incident_notes](#monitor_incident_notes) · [monitor_incident_severity_changes](#monitor_incident_severity_changes) · [monitor_incidents](#monitor_incidents) · [monitor_job_attempts](#monitor_job_attempts) · [monitor_latest_results](#monitor_latest_results) · [monitor_lifecycle_events](#monitor_lifecycle_events) · [monitor_maintenance_schedules](#monitor_maintenance_schedules) · [monitor_maintenance_targets](#monitor_maintenance_targets) · [monitor_maintenance_windows](#monitor_maintenance_windows) · [monitor_notification_reads](#monitor_notification_reads) · [monitor_result_changes](#monitor_result_changes) · [monitor_result_revision](#monitor_result_revision) · [monitor_schedules](#monitor_schedules) · [monitor_sla_calendar_versions](#monitor_sla_calendar_versions) · [monitor_sla_target_versions](#monitor_sla_target_versions) · [monitor_ssl_renewals](#monitor_ssl_renewals) · [monitored_domains](#monitored_domains) · [scan_jobs](#scan_jobs) · [scan_results](#scan_results) · [security_batch_views](#security_batch_views) · [security_job_items](#security_job_items) · [security_scans](#security_scans) · [storage_capacity_samples](#storage_capacity_samples) · [users](#users) · [webshield_rate_limits](#webshield_rate_limits) · [webshield_rule_manifest](#webshield_rule_manifest) · [yara_rules](#yara_rules) · [alert_jobs](#alert_jobs) · [check_history_daily](#check_history_daily) · [check_history_hourly](#check_history_hourly) · [monitor_domain_criticality](#monitor_domain_criticality) · [monitor_domain_metadata](#monitor_domain_metadata) · [monitor_domain_profile_settings](#monitor_domain_profile_settings) · [monitor_notifications](#monitor_notifications) · [monitoring_profiles](#monitoring_profiles)

## admin_mfa

Table • Administrator second factors.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `user_id` | uuid | NOT NULL | — |
| `seed_envelope` | text | NOT NULL | — |
| `setup_expires_at` | timestamp with time zone | NOT NULL | — |
| `enrolled_at` | timestamp with time zone | NULL | — |
| `last_step` | bigint | NULL | — |

```sql
admin_mfa_pkey PRIMARY KEY (user_id)
admin_mfa_user_id_fkey FOREIGN KEY (user_id) REFERENCES users(user_id) ON DELETE CASCADE
CREATE UNIQUE INDEX admin_mfa_pkey ON public.admin_mfa USING btree (user_id)
```

## admin_mfa_recovery_codes

Table • MFA recovery code digests.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `user_id` | uuid | NOT NULL | — |
| `digest` | bytea | NOT NULL | — |

```sql
admin_mfa_recovery_codes_digest_check CHECK ((octet_length(digest) = 32))
admin_mfa_recovery_codes_pkey PRIMARY KEY (user_id, digest)
admin_mfa_recovery_codes_user_id_fkey FOREIGN KEY (user_id) REFERENCES admin_mfa(user_id) ON DELETE CASCADE
CREATE UNIQUE INDEX admin_mfa_recovery_codes_pkey ON public.admin_mfa_recovery_codes USING btree (user_id, digest)
```

## agents

Table • Agent identities and key revocations.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `id` | uuid | NOT NULL | `gen_random_uuid()` |
| `name` | character varying(255) | NOT NULL | — |
| `server_hostname` | character varying(255) | NULL | — |
| `server_ip` | character varying(45) | NULL | — |
| `api_key_hash` | character varying(64) | NOT NULL | — |
| `watch_dirs` | jsonb | NULL | — |
| `status` | character varying(20) | NULL | `'offline'::character varying` |
| `agent_version` | character varying(20) | NULL | — |
| `last_heartbeat` | timestamp with time zone | NULL | — |
| `config` | jsonb | NULL | — |
| `created_at` | timestamp with time zone | NULL | `CURRENT_TIMESTAMP` |
| `revoked_at` | timestamp with time zone | NULL | — |
| `key_revision` | bigint | NOT NULL | `1` |

```sql
agents_api_key_hash_key UNIQUE (api_key_hash)
agents_pkey PRIMARY KEY (id)
CREATE UNIQUE INDEX agents_api_key_hash_key ON public.agents USING btree (api_key_hash)
CREATE UNIQUE INDEX agents_pkey ON public.agents USING btree (id)
```

## alert_delivery_attempts

Table • Delivery attempts by lease token.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `outbox_id` | integer | NOT NULL | — |
| `lease_token` | bigint | NOT NULL | — |
| `started_at` | timestamp with time zone | NOT NULL | — |
| `finished_at` | timestamp with time zone | NULL | — |
| `status` | text | NOT NULL | `'started'::text` |
| `error_code` | text | NULL | — |

```sql
alert_delivery_attempts_outbox_id_fkey FOREIGN KEY (outbox_id) REFERENCES alert_outbox(id) ON DELETE CASCADE
alert_delivery_attempts_pkey PRIMARY KEY (outbox_id, lease_token)
alert_delivery_attempts_status_check CHECK ((status = ANY (ARRAY['started'::text, 'sent'::text, 'retry_scheduled'::text, 'failed'::text, 'unconfirmed'::text])))
CREATE UNIQUE INDEX alert_delivery_attempts_pkey ON public.alert_delivery_attempts USING btree (outbox_id, lease_token)
```

## alert_delivery_clock

Table • Next permitted delivery time.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `singleton` | boolean | NOT NULL | `true` |
| `next_send_at` | timestamp with time zone | NOT NULL | `clock_timestamp()` |

```sql
alert_delivery_clock_pkey PRIMARY KEY (singleton)
alert_delivery_clock_singleton_check CHECK (singleton)
CREATE UNIQUE INDEX alert_delivery_clock_pkey ON public.alert_delivery_clock USING btree (singleton)
```

## alert_outbox

Table • Queued alerts and delivery status.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `import_hold` | boolean | NOT NULL | `false` |
| `id` | integer | NOT NULL | `nextval('alert_outbox_id_seq'::regclass)` |
| `domain` | character varying(255) | NOT NULL | — |
| `payload` | text | NOT NULL | — |
| `severity` | character varying(20) | NOT NULL | `'info'::character varying` |
| `event_type` | character varying(50) | NULL | — |
| `status` | character varying(20) | NOT NULL | `'pending'::character varying` |
| `attempts` | integer | NOT NULL | `0` |
| `created_at` | timestamp with time zone | NOT NULL | `CURRENT_TIMESTAMP` |
| `sent_at` | timestamp with time zone | NULL | — |
| `event_id` | uuid | NULL | — |
| `event_key` | text | NULL | — |
| `domain_id` | uuid | NULL | — |
| `generation` | bigint | NULL | — |
| `source_job_id` | uuid | NULL | — |
| `source_seq` | bigint | NULL | — |
| `next_attempt_at` | timestamp with time zone | NOT NULL | `clock_timestamp()` |
| `lease_owner` | uuid | NULL | — |
| `lease_token` | bigint | NOT NULL | `0` |
| `lease_until` | timestamp with time zone | NULL | — |
| `last_error_code` | text | NULL | — |
| `terminal_reason` | text | NULL | — |
| `sent_provider_id` | text | NULL | — |
| `alert_job_id` | uuid | NULL | — |
| `destination_chat_id` | text | NULL | — |
| `dispatch_started_at` | timestamp with time zone | NULL | — |
| `source_observed_at` | timestamp with time zone | NULL | — |
| `reminder_incident_id` | uuid | NULL | — |
| `transition_incident_id` | uuid | NULL | — |
| `grouped_into_outbox_id` | integer | NULL | — |
| `channel` | text | NOT NULL | `'telegram'::text` |
| `legacy_attempt_count` | integer | NOT NULL | `0` |
| `report_month` | date | NULL | — |
| `report_pdf` | bytea | NULL | — |
| `report_generation_attempts` | integer | NOT NULL | `0` |

```sql
alert_outbox_alert_job_id_fkey FOREIGN KEY (alert_job_id) REFERENCES jobs(job_id)
alert_outbox_channel_check CHECK ((channel = 'telegram'::text))
alert_outbox_check CHECK (((report_pdf IS NULL) OR (report_month IS NOT NULL)))
alert_outbox_grouped_into_outbox_id_fkey FOREIGN KEY (grouped_into_outbox_id) REFERENCES alert_outbox(id)
alert_outbox_legacy_attempt_count_check CHECK ((legacy_attempt_count >= 0))
alert_outbox_pkey PRIMARY KEY (id)
alert_outbox_reminder_incident_id_fkey FOREIGN KEY (reminder_incident_id) REFERENCES monitor_incidents(incident_id)
alert_outbox_report_generation_attempts_check CHECK (((report_generation_attempts >= 0) AND (report_generation_attempts <= 5)))
alert_outbox_report_month_check CHECK (((report_month IS NULL) OR (EXTRACT(day FROM report_month) = (1)::numeric)))
alert_outbox_report_pdf_check CHECK (((octet_length(report_pdf) >= 1) AND (octet_length(report_pdf) <= 2097152)))
alert_outbox_transition_incident_id_fkey FOREIGN KEY (transition_incident_id) REFERENCES monitor_incidents(incident_id)
CREATE INDEX alert_outbox_channel_history ON public.alert_outbox USING btree (channel, created_at DESC, id DESC) WHERE (NOT import_hold)
CREATE INDEX alert_outbox_downtime_reminders ON public.alert_outbox USING btree (reminder_incident_id, status) WHERE (reminder_incident_id IS NOT NULL)
CREATE UNIQUE INDEX alert_outbox_event_key ON public.alert_outbox USING btree (event_key) WHERE (event_key IS NOT NULL)
CREATE INDEX alert_outbox_group_members ON public.alert_outbox USING btree (grouped_into_outbox_id) WHERE (grouped_into_outbox_id IS NOT NULL)
CREATE INDEX alert_outbox_incident_source ON public.alert_outbox USING btree (domain_id, generation, source_seq) WHERE ((source_seq IS NOT NULL) AND (source_job_id IS NOT NULL))
CREATE INDEX alert_outbox_offline_group_candidates ON public.alert_outbox USING btree (source_observed_at, id) WHERE (((event_type)::text = 'offline'::text) AND ((status)::text = 'pending'::text) AND (transition_incident_id IS NOT NULL))
CREATE UNIQUE INDEX alert_outbox_pkey ON public.alert_outbox USING btree (id)
CREATE INDEX alert_outbox_ready ON public.alert_outbox USING btree (next_attempt_at, id) WHERE (((status)::text = 'pending'::text) AND (import_hold = false))
CREATE INDEX alert_outbox_report_generation ON public.alert_outbox USING btree (next_attempt_at, id) WHERE (((status)::text = 'pending'::text) AND (report_month IS NOT NULL) AND (report_pdf IS NULL) AND (NOT import_hold))
CREATE INDEX alert_outbox_routine_cooldown ON public.alert_outbox USING btree (domain_id, event_type, source_observed_at DESC) WHERE ((source_observed_at IS NOT NULL) AND (NOT import_hold))
CREATE INDEX ix_alert_outbox_domain ON public.alert_outbox USING btree (domain)
CREATE INDEX monitor_notifications_time ON public.alert_outbox USING btree (created_at DESC, id DESC) WHERE ((NOT import_hold) AND (grouped_into_outbox_id IS NULL) AND (alert_job_id IS NULL) AND ((event_type)::text = ANY ((ARRAY['offline'::character varying, 'recovery'::character varying, 'latency'::character varying, 'flapping'::character varying, 'downtime_reminder'::character varying, 'ssl_digest'::character varying])::text[])))
```

## alert_state

Table • Alert state.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `domain` | character varying(255) | NOT NULL | — |
| `last_alert_at` | timestamp with time zone | NULL | — |
| `last_status` | character varying(20) | NULL | — |
| `last_ssl_grade` | character varying(5) | NULL | — |
| `last_days_remain` | integer | NULL | — |
| `alerted_offline` | boolean | NULL | `false` |
| `consecutive_failures` | integer | NULL | `0` |
| `alerted_ssl_warn` | boolean | NULL | `false` |
| `alerted_ssl_crit` | boolean | NULL | `false` |
| `ssl_warn_last_date` | date | NULL | — |
| `ssl_crit_last_date` | date | NULL | — |
| `ssl_exp_last_date` | date | NULL | — |
| `ssl_digest_last_date` | date | NULL | — |
| `offline_since` | timestamp with time zone | NULL | — |
| `last_escalation_at` | timestamp with time zone | NULL | — |
| `last_escalation_step` | integer | NULL | — |
| `latency_spike_last_at` | timestamp with time zone | NULL | — |
| `consecutive_anomalies` | integer | NULL | `0` |
| `recovered_at` | timestamp with time zone | NULL | — |
| `status_change_count` | integer | NULL | `0` |
| `flap_window_start` | timestamp with time zone | NULL | — |
| `flap_last_alert_at` | timestamp with time zone | NULL | — |
| `is_flapping` | boolean | NULL | `false` |
| `muted_until` | timestamp with time zone | NULL | — |
| `muted_until_resolved` | boolean | NULL | `false` |
| `domain_id` | uuid | NULL | — |
| `generation` | bigint | NOT NULL | `1` |
| `last_applied_seq` | bigint | NOT NULL | `0` |
| `alert_revision` | bigint | NOT NULL | `1` |
| `first_failure_evidence` | jsonb | NULL | — |
| `first_failure_evidence_expires_at` | timestamp with time zone | NULL | — |
| `flap_transition_times` | timestamp with time zone[] | NOT NULL | `'{}'::timestamp with time zone[]` |

```sql
alert_state_flap_transition_times_check CHECK ((cardinality(flap_transition_times) <= 10000))
alert_state_pkey PRIMARY KEY (domain)
CREATE INDEX alert_state_evidence_expiry ON public.alert_state USING btree (first_failure_evidence_expires_at) WHERE (first_failure_evidence IS NOT NULL)
CREATE UNIQUE INDEX alert_state_pkey ON public.alert_state USING btree (domain)
```

## alerts_webshield

Table • WebShield alerts.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `id` | uuid | NOT NULL | `gen_random_uuid()` |
| `scan_result_id` | uuid | NULL | — |
| `level` | character varying(10) | NOT NULL | — |
| `message` | text | NULL | — |
| `notified_via` | jsonb | NULL | — |
| `notified_at` | timestamp with time zone | NULL | `CURRENT_TIMESTAMP` |
| `acknowledged` | boolean | NULL | `false` |
| `acknowledged_by` | character varying(100) | NULL | — |
| `acknowledged_at` | timestamp with time zone | NULL | — |

```sql
alerts_webshield_pkey PRIMARY KEY (id)
alerts_webshield_scan_result_id_fkey FOREIGN KEY (scan_result_id) REFERENCES scan_results(id) ON DELETE CASCADE
CREATE UNIQUE INDEX alerts_webshield_pkey ON public.alerts_webshield USING btree (id)
CREATE INDEX ix_alerts_webshield_scan_result_id ON public.alerts_webshield USING btree (scan_result_id)
```

## analytics_storage_state

Table • Analytics storage policy state.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `singleton` | boolean | NOT NULL | `true` |
| `raw_removed_before` | timestamp with time zone | NULL | — |
| `raw_retention_days` | integer | NULL | — |
| `summary_retention_days` | integer | NULL | — |
| `compression_after_days` | integer | NULL | — |
| `retention_enabled` | boolean | NOT NULL | `false` |

```sql
analytics_storage_state_pkey PRIMARY KEY (singleton)
analytics_storage_state_singleton_check CHECK (singleton)
CREATE UNIQUE INDEX analytics_storage_state_pkey ON public.analytics_storage_state USING btree (singleton)
```

## app_config

Table • Application settings.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `key` | character varying(100) | NOT NULL | — |
| `value` | text | NOT NULL | — |

```sql
app_config_pkey PRIMARY KEY (key)
CREATE UNIQUE INDEX app_config_pkey ON public.app_config USING btree (key)
```

## audit_events

Table • Action audit trail.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `id` | bigint | NOT NULL | `nextval('audit_events_id_seq'::regclass)` |
| `actor` | text | NOT NULL | — |
| `action` | text | NOT NULL | — |
| `object_id` | text | NOT NULL | — |
| `details` | jsonb | NOT NULL | `'{}'::jsonb` |
| `created_at` | timestamp with time zone | NOT NULL | `CURRENT_TIMESTAMP` |

```sql
audit_events_pkey PRIMARY KEY (id)
CREATE INDEX audit_config_revision_history ON public.audit_events USING btree (action, object_id, id DESC) WHERE ((details ? 'revision'::text) AND (action = ANY (ARRAY['config.update'::text, 'domain.update'::text])))
CREATE UNIQUE INDEX audit_events_pkey ON public.audit_events USING btree (id)
```

## auth_sessions

Table • User sessions.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `id` | uuid | NOT NULL | — |
| `user_id` | uuid | NOT NULL | — |
| `auth_revision` | bigint | NOT NULL | — |
| `signed_in_at` | timestamp with time zone | NOT NULL | — |
| `expires_at` | timestamp with time zone | NOT NULL | — |
| `revoked_at` | timestamp with time zone | NULL | — |
| `reauthenticated_at` | timestamp with time zone | NULL | — |
| `user_agent` | text | NOT NULL | `''::text` |
| `factor` | text | NOT NULL | — |

```sql
auth_sessions_check CHECK ((expires_at > signed_in_at))
auth_sessions_pkey PRIMARY KEY (id)
auth_sessions_user_id_fkey FOREIGN KEY (user_id) REFERENCES users(user_id) ON DELETE CASCADE
CREATE UNIQUE INDEX auth_sessions_pkey ON public.auth_sessions USING btree (id)
CREATE INDEX auth_sessions_user_active ON public.auth_sessions USING btree (user_id, auth_revision, expires_at) WHERE (revoked_at IS NULL)
CREATE INDEX auth_sessions_user_history ON public.auth_sessions USING btree (user_id, signed_in_at DESC, id)
```

## backup_artifacts

Table • Backup artifacts.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `filename` | text | NOT NULL | — |
| `manifest` | jsonb | NOT NULL | — |
| `created_at` | timestamp with time zone | NOT NULL | `clock_timestamp()` |
| `job_id` | uuid | NULL | — |
| `status` | text | NOT NULL | `'available'::text` |

```sql
backup_artifacts_job_id_fkey FOREIGN KEY (job_id) REFERENCES jobs(job_id)
backup_artifacts_pkey PRIMARY KEY (filename)
backup_artifacts_status_check CHECK ((status = ANY (ARRAY['available'::text, 'deleted'::text])))
CREATE UNIQUE INDEX backup_artifacts_pkey ON public.backup_artifacts USING btree (filename)
```

## backup_clock

Table • Backup schedule state.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `singleton` | boolean | NOT NULL | `true` |
| `last_scheduled_at` | timestamp with time zone | NOT NULL | `clock_timestamp()` |

```sql
backup_clock_pkey PRIMARY KEY (singleton)
backup_clock_singleton_check CHECK (singleton)
CREATE UNIQUE INDEX backup_clock_pkey ON public.backup_clock USING btree (singleton)
```

## backup_log

Table • Backup history.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `id` | integer | NOT NULL | `nextval('backup_log_id_seq'::regclass)` |
| `filename` | text | NOT NULL | — |
| `size_bytes` | integer | NULL | — |
| `status` | character varying(20) | NULL | — |
| `error` | text | NULL | — |
| `created_at` | timestamp with time zone | NOT NULL | `now()` |

```sql
backup_log_filename_key UNIQUE (filename)
backup_log_pkey PRIMARY KEY (id)
CREATE UNIQUE INDEX backup_log_filename_key ON public.backup_log USING btree (filename)
CREATE UNIQUE INDEX backup_log_pkey ON public.backup_log USING btree (id)
```

## check_commit_ledger

Table • Ledger of committed checks.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `job_id` | uuid | NOT NULL | — |
| `history_id` | integer | NOT NULL | — |
| `checked_at` | timestamp with time zone | NOT NULL | — |
| `domain_id` | uuid | NULL | — |
| `generation` | bigint | NULL | — |
| `lease_token` | bigint | NULL | — |
| `observation_seq` | bigint | NULL | — |
| `committed_at` | timestamp with time zone | NOT NULL | `clock_timestamp()` |

```sql
check_commit_ledger_pkey PRIMARY KEY (job_id)
CREATE UNIQUE INDEX check_commit_ledger_pkey ON public.check_commit_ledger USING btree (job_id)
```

## check_history

Table • Time-stamped observations.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `id` | integer | NOT NULL | `nextval('check_history_id_seq'::regclass)` |
| `domain` | character varying(255) | NOT NULL | — |
| `checked_at` | timestamp with time zone | NOT NULL | — |
| `http_online` | boolean | NULL | — |
| `http_status_code` | integer | NULL | — |
| `http_latency_ms` | double precision | NULL | — |
| `http_version` | character varying(20) | NULL | — |
| `http_server` | character varying(255) | NULL | — |
| `http_content_type` | character varying(100) | NULL | — |
| `http_response_size` | integer | NULL | — |
| `http_redirect_count` | integer | NULL | — |
| `http_final_url` | text | NULL | — |
| `http_note` | text | NULL | — |
| `http_error` | text | NULL | — |
| `ssl_valid` | boolean | NULL | — |
| `ssl_subject` | character varying(255) | NULL | — |
| `ssl_issuer` | character varying(255) | NULL | — |
| `ssl_expiry_date` | character varying(20) | NULL | — |
| `ssl_issued_date` | character varying(20) | NULL | — |
| `ssl_days_remaining` | integer | NULL | — |
| `ssl_tls_version` | character varying(20) | NULL | — |
| `ssl_cipher_suite` | character varying(100) | NULL | — |
| `ssl_grade` | character varying(5) | NULL | — |
| `ssl_wildcard` | boolean | NULL | — |
| `ssl_self_signed` | boolean | NULL | — |
| `ssl_verified` | boolean | NULL | — |
| `ssl_note` | text | NULL | — |
| `ssl_error` | text | NULL | — |
| `job_id` | uuid | NULL | — |
| `domain_id` | uuid | NULL | — |
| `generation` | bigint | NULL | — |
| `config_revision` | bigint | NULL | — |
| `completed_at` | timestamp with time zone | NULL | — |
| `total_duration_ms` | double precision | NULL | — |
| `failure_stage` | text | NULL | — |
| `evidence` | jsonb | NULL | — |
| `result_json` | jsonb | NULL | — |
| `observation_seq` | bigint | NULL | — |

```sql
check_history_pkey PRIMARY KEY (id, checked_at)
CREATE INDEX check_history_latency_window ON public.check_history USING btree (domain_id, generation, observation_seq DESC) WHERE ((http_online = true) AND (http_latency_ms IS NOT NULL))
CREATE UNIQUE INDEX check_history_pkey ON public.check_history USING btree (id, checked_at)
CREATE INDEX history_domain_identity_time ON public.check_history USING btree (domain_id, generation, checked_at DESC, id DESC)
CREATE INDEX history_job ON public.check_history USING btree (job_id) WHERE (job_id IS NOT NULL)
CREATE INDEX history_legacy_latest ON public.check_history USING btree (domain, checked_at DESC, id DESC) WHERE (result_json IS NULL)
CREATE INDEX ix_check_history_checked_at ON public.check_history USING btree (checked_at)
CREATE INDEX ix_check_history_domain ON public.check_history USING btree (domain)
CREATE INDEX ix_check_history_domain_checked_at ON public.check_history USING btree (domain, checked_at)
```

## config_state

Table • Configuration revision.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `singleton` | boolean | NOT NULL | `true` |
| `revision` | bigint | NOT NULL | `1` |

```sql
config_state_pkey PRIMARY KEY (singleton)
config_state_revision_check CHECK ((revision > 0))
config_state_singleton_check CHECK (singleton)
CREATE UNIQUE INDEX config_state_pkey ON public.config_state USING btree (singleton)
```

## file_baselines

Table • File baselines by agent.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `id` | uuid | NOT NULL | `gen_random_uuid()` |
| `agent_id` | uuid | NULL | — |
| `file_path` | text | NOT NULL | — |
| `file_hash` | character varying(64) | NOT NULL | — |
| `file_size` | integer | NULL | — |
| `last_seen_clean` | timestamp with time zone | NULL | `CURRENT_TIMESTAMP` |

```sql
file_baselines_agent_id_fkey FOREIGN KEY (agent_id) REFERENCES agents(id) ON DELETE CASCADE
file_baselines_pkey PRIMARY KEY (id)
CREATE UNIQUE INDEX file_baselines_pkey ON public.file_baselines USING btree (id)
CREATE INDEX ix_file_baselines_agent_id ON public.file_baselines USING btree (agent_id)
CREATE UNIQUE INDEX ix_file_baselines_agent_path ON public.file_baselines USING btree (agent_id, file_path)
```

## foundation_metadata

Table • Initial system metadata.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `singleton` | boolean | NOT NULL | `true` |
| `created_at` | timestamp with time zone | NOT NULL | `CURRENT_TIMESTAMP` |

```sql
foundation_metadata_pkey PRIMARY KEY (singleton)
foundation_metadata_singleton_check CHECK (singleton)
CREATE UNIQUE INDEX foundation_metadata_pkey ON public.foundation_metadata USING btree (singleton)
```

## incidents

Table • Historical incidents.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `id` | integer | NOT NULL | `nextval('incidents_id_seq'::regclass)` |
| `domain` | character varying(255) | NOT NULL | — |
| `started_at` | timestamp with time zone | NOT NULL | — |
| `resolved_at` | timestamp with time zone | NULL | — |
| `duration_secs` | integer | NULL | — |
| `trigger_reason` | character varying(500) | NULL | — |
| `resolved` | boolean | NOT NULL | `false` |

```sql
incidents_pkey PRIMARY KEY (id)
CREATE UNIQUE INDEX incidents_pkey ON public.incidents USING btree (id)
CREATE INDEX ix_incidents_domain ON public.incidents USING btree (domain)
CREATE INDEX ix_incidents_domain_started ON public.incidents USING btree (domain, started_at)
```

## jobs

Table • Shared job queue.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `job_id` | uuid | NOT NULL | — |
| `parent_job_id` | uuid | NULL | — |
| `job_role` | text | NOT NULL | — |
| `job_type` | text | NOT NULL | — |
| `source_kind` | text | NOT NULL | — |
| `owner_id` | uuid | NOT NULL | — |
| `owner_name` | text | NOT NULL | — |
| `idempotency_key` | text | NULL | — |
| `payload_hash` | text | NOT NULL | — |
| `domain` | text | NULL | — |
| `domain_id` | uuid | NULL | — |
| `generation` | bigint | NULL | — |
| `config_revision` | bigint | NULL | — |
| `timeout_seconds` | integer | NOT NULL | — |
| `tls_port` | integer | NOT NULL | — |
| `override_pause` | boolean | NOT NULL | `false` |
| `status` | text | NULL | — |
| `submitted_at` | timestamp with time zone | NOT NULL | `clock_timestamp()` |
| `started_at` | timestamp with time zone | NULL | — |
| `network_not_after` | timestamp with time zone | NULL | — |
| `finished_at` | timestamp with time zone | NULL | — |
| `error_code` | text | NULL | — |
| `result` | jsonb | NULL | — |
| `schedule_revision` | bigint | NULL | — |
| `scheduled_for` | timestamp with time zone | NULL | — |
| `lease_owner` | uuid | NULL | — |
| `lease_token` | bigint | NULL | — |
| `lease_until` | timestamp with time zone | NULL | — |
| `observation_seq` | bigint | NULL | — |
| `observed_at` | timestamp with time zone | NULL | — |
| `claim_count` | integer | NOT NULL | `0` |
| `recovery_count` | integer | NOT NULL | `0` |
| `not_before` | timestamp with time zone | NOT NULL | `clock_timestamp()` |
| `alert_payload` | jsonb | NOT NULL | `'{}'::jsonb` |
| `security_auth_revision` | bigint | NULL | — |
| `security_url` | text | NULL | — |
| `submission_request_id` | uuid | NULL | — |
| `diagnostic_only` | boolean | NOT NULL | `false` |

```sql
jobs_check CHECK (((NOT diagnostic_only) OR ((job_type = 'monitoring'::text) AND (source_kind = 'manual'::text) AND (job_role = 'standalone'::text))))
jobs_check1 CHECK (((job_role = 'child'::text) = (parent_job_id IS NOT NULL)))
jobs_job_role_check CHECK ((job_role = ANY (ARRAY['parent'::text, 'standalone'::text, 'child'::text])))
jobs_job_type_check CHECK ((job_type = ANY (ARRAY['monitoring'::text, 'security'::text, 'backup'::text, 'report'::text, 'alert_digest'::text, 'alert_test'::text, 'alert_command'::text])))
jobs_owner_id_job_type_idempotency_key_key UNIQUE (owner_id, job_type, idempotency_key)
jobs_parent_job_id_fkey FOREIGN KEY (parent_job_id) REFERENCES jobs(job_id)
jobs_pkey PRIMARY KEY (job_id)
jobs_shape CHECK ((((job_role = 'parent'::text) AND (status IS NULL) AND (domain_id IS NULL)) OR ((job_role <> 'parent'::text) AND (status IS NOT NULL) AND ((job_type <> 'monitoring'::text) OR (domain_id IS NOT NULL)))))
jobs_source_kind_check CHECK ((source_kind = ANY (ARRAY['manual'::text, 'scheduled'::text])))
jobs_status_check CHECK ((status = ANY (ARRAY['pending'::text, 'running'::text, 'completed'::text, 'failed'::text, 'cancelled'::text])))
jobs_timeout_seconds_check CHECK (((timeout_seconds >= 1) AND (timeout_seconds <= 20)))
jobs_tls_port_check CHECK (((tls_port >= 1) AND (tls_port <= 65535)))
CREATE UNIQUE INDEX jobs_owner_id_job_type_idempotency_key_key ON public.jobs USING btree (owner_id, job_type, idempotency_key)
CREATE INDEX jobs_parent ON public.jobs USING btree (parent_job_id)
CREATE INDEX jobs_pending ON public.jobs USING btree (submitted_at, job_id) WHERE (status = ANY (ARRAY['pending'::text, 'running'::text]))
CREATE UNIQUE INDEX jobs_pkey ON public.jobs USING btree (job_id)
CREATE INDEX jobs_ready ON public.jobs USING btree (not_before, submitted_at) WHERE (status = 'pending'::text)
CREATE INDEX jobs_reclaim ON public.jobs USING btree (lease_until) WHERE (status = 'running'::text)
CREATE UNIQUE INDEX jobs_scheduled_slot ON public.jobs USING btree (domain_id, generation, schedule_revision, scheduled_for) WHERE ((source_kind = 'scheduled'::text) AND (scheduled_for IS NOT NULL))
```

## monitor_dashboard_filters

Table • Saved dashboard filters by user.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `user_id` | uuid | NOT NULL | — |
| `status` | text | NOT NULL | — |
| `tag` | text | NULL | — |
| `domain_id` | uuid | NULL | — |

```sql
monitor_dashboard_filters_domain_id_fkey FOREIGN KEY (domain_id) REFERENCES monitored_domains(domain_id) ON DELETE SET NULL
monitor_dashboard_filters_pkey PRIMARY KEY (user_id)
monitor_dashboard_filters_user_id_fkey FOREIGN KEY (user_id) REFERENCES users(user_id) ON DELETE CASCADE
CREATE UNIQUE INDEX monitor_dashboard_filters_pkey ON public.monitor_dashboard_filters USING btree (user_id)
```

## monitor_dns_history

Table • DNS history.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `domain_id` | uuid | NOT NULL | — |
| `generation` | bigint | NOT NULL | — |
| `observation_seq` | bigint | NOT NULL | — |
| `observed_at` | timestamp with time zone | NOT NULL | — |
| `addresses` | jsonb | NOT NULL | — |
| `previous_addresses` | jsonb | NULL | — |

```sql
monitor_dns_history_domain_id_fkey FOREIGN KEY (domain_id) REFERENCES monitored_domains(domain_id)
monitor_dns_history_pkey PRIMARY KEY (domain_id, generation, observation_seq)
CREATE UNIQUE INDEX monitor_dns_history_pkey ON public.monitor_dns_history USING btree (domain_id, generation, observation_seq)
```

## monitor_domain_favorites

Table • Favorite domains by user.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `user_id` | uuid | NOT NULL | — |
| `domain_id` | uuid | NOT NULL | — |

```sql
monitor_domain_favorites_domain_id_fkey FOREIGN KEY (domain_id) REFERENCES monitored_domains(domain_id) ON DELETE CASCADE
monitor_domain_favorites_pkey PRIMARY KEY (user_id, domain_id)
monitor_domain_favorites_user_id_fkey FOREIGN KEY (user_id) REFERENCES users(user_id) ON DELETE CASCADE
CREATE UNIQUE INDEX monitor_domain_favorites_pkey ON public.monitor_domain_favorites USING btree (user_id, domain_id)
```

## monitor_domain_state

Table • Domain monitoring state.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `domain_id` | uuid | NOT NULL | — |
| `generation` | bigint | NOT NULL | — |
| `last_allocated_seq` | bigint | NOT NULL | `0` |
| `last_allocated_observed_at` | timestamp with time zone | NULL | — |
| `last_applied_seq` | bigint | NOT NULL | `0` |
| `active_job_id` | uuid | NULL | — |
| `lease_fence_counter` | bigint | NOT NULL | `0` |
| `active_lease_token` | bigint | NULL | — |
| `active_lease_owner` | uuid | NULL | — |
| `active_lease_until` | timestamp with time zone | NULL | — |
| `latest_result` | jsonb | NULL | — |
| `updated_at` | timestamp with time zone | NOT NULL | `clock_timestamp()` |
| `dns_comparison_state` | jsonb | NULL | — |
| `ssl_certificate_state` | jsonb | NULL | — |
| `redirect_destination_state` | jsonb | NULL | — |
| `title_comparison_state` | jsonb | NULL | — |
| `response_size_baseline` | jsonb | NULL | — |
| `html_element_state` | jsonb | NULL | — |
| `http_header_state` | jsonb | NULL | — |

```sql
monitor_domain_state_active_job_id_fkey FOREIGN KEY (active_job_id) REFERENCES jobs(job_id)
monitor_domain_state_domain_id_fkey FOREIGN KEY (domain_id) REFERENCES monitored_domains(domain_id)
monitor_domain_state_generation_check CHECK ((generation > 0))
monitor_domain_state_pkey PRIMARY KEY (domain_id)
CREATE UNIQUE INDEX monitor_domain_state_pkey ON public.monitor_domain_state USING btree (domain_id)
```

## monitor_incident_change_markers

Table • Incident change markers.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `id` | bigint | NOT NULL | GENERATED ALWAYS AS IDENTITY |
| `incident_id` | uuid | NOT NULL | — |
| `change_kind` | text | NOT NULL | — |
| `version` | text | NOT NULL | — |
| `note` | text | NOT NULL | — |
| `author_user_id` | uuid | NOT NULL | — |
| `author` | text | NOT NULL | — |
| `occurred_at` | timestamp with time zone | NOT NULL | — |
| `recorded_at` | timestamp with time zone | NOT NULL | — |

```sql
monitor_incident_change_markers_change_kind_check CHECK ((change_kind = ANY (ARRAY['deployment'::text, 'rollback'::text, 'configuration'::text])))
monitor_incident_change_markers_check CHECK ((occurred_at <= recorded_at))
monitor_incident_change_markers_incident_id_fkey FOREIGN KEY (incident_id) REFERENCES monitor_incidents(incident_id)
monitor_incident_change_markers_note_check CHECK (((octet_length(note) >= 1) AND (octet_length(note) <= 4000)))
monitor_incident_change_markers_pkey PRIMARY KEY (id)
monitor_incident_change_markers_version_check CHECK (((octet_length(version) >= 1) AND (octet_length(version) <= 128)))
CREATE UNIQUE INDEX monitor_incident_change_markers_pkey ON public.monitor_incident_change_markers USING btree (id)
CREATE INDEX monitor_incident_change_markers_timeline ON public.monitor_incident_change_markers USING btree (incident_id, occurred_at, id)
```

## monitor_incident_corrective_actions

Table • Corrective actions.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `id` | bigint | NOT NULL | GENERATED ALWAYS AS IDENTITY |
| `incident_id` | uuid | NOT NULL | — |
| `author_user_id` | uuid | NOT NULL | — |
| `author` | text | NOT NULL | — |
| `created_at` | timestamp with time zone | NOT NULL | `clock_timestamp()` |
| `action` | text | NOT NULL | — |
| `outcome` | text | NOT NULL | — |

```sql
monitor_incident_corrective_actions_action_check CHECK (((octet_length(action) >= 1) AND (octet_length(action) <= 4000)))
monitor_incident_corrective_actions_incident_id_fkey FOREIGN KEY (incident_id) REFERENCES monitor_incidents(incident_id)
monitor_incident_corrective_actions_outcome_check CHECK (((octet_length(outcome) >= 1) AND (octet_length(outcome) <= 4000)))
monitor_incident_corrective_actions_pkey PRIMARY KEY (id)
CREATE UNIQUE INDEX monitor_incident_corrective_actions_pkey ON public.monitor_incident_corrective_actions USING btree (id)
CREATE INDEX monitor_incident_corrective_actions_timeline ON public.monitor_incident_corrective_actions USING btree (incident_id, created_at, id)
```

## monitor_incident_notes

Table • Investigation notes.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `id` | bigint | NOT NULL | GENERATED ALWAYS AS IDENTITY |
| `incident_id` | uuid | NOT NULL | — |
| `author_user_id` | uuid | NOT NULL | — |
| `author` | text | NOT NULL | — |
| `created_at` | timestamp with time zone | NOT NULL | `clock_timestamp()` |
| `body` | text | NOT NULL | — |

```sql
monitor_incident_notes_body_check CHECK (((octet_length(body) >= 1) AND (octet_length(body) <= 4000)))
monitor_incident_notes_incident_id_fkey FOREIGN KEY (incident_id) REFERENCES monitor_incidents(incident_id)
monitor_incident_notes_pkey PRIMARY KEY (id)
CREATE UNIQUE INDEX monitor_incident_notes_pkey ON public.monitor_incident_notes USING btree (id)
CREATE INDEX monitor_incident_notes_timeline ON public.monitor_incident_notes USING btree (incident_id, created_at, id)
```

## monitor_incident_severity_changes

Table • Incident severity changes.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `id` | bigint | NOT NULL | GENERATED ALWAYS AS IDENTITY |
| `incident_id` | uuid | NOT NULL | — |
| `observed_at` | timestamp with time zone | NOT NULL | — |
| `generation` | bigint | NOT NULL | — |
| `observation_seq` | bigint | NOT NULL | — |
| `previous_severity` | text | NOT NULL | — |
| `severity` | text | NOT NULL | — |
| `failure_kind` | text | NOT NULL | — |
| `domain_criticality` | text | NULL | — |

```sql
monitor_incident_severity_cha_incident_id_generation_observ_key UNIQUE (incident_id, generation, observation_seq)
monitor_incident_severity_changes_check CHECK ((previous_severity <> severity))
monitor_incident_severity_changes_domain_criticality_check CHECK ((domain_criticality = ANY (ARRAY['critical'::text, 'high'::text, 'normal'::text, 'low'::text])))
monitor_incident_severity_changes_incident_id_fkey FOREIGN KEY (incident_id) REFERENCES monitor_incidents(incident_id)
monitor_incident_severity_changes_pkey PRIMARY KEY (id)
monitor_incident_severity_changes_previous_severity_check CHECK ((previous_severity = ANY (ARRAY['critical'::text, 'high'::text, 'medium'::text, 'low'::text])))
monitor_incident_severity_changes_severity_check CHECK ((severity = ANY (ARRAY['critical'::text, 'high'::text, 'medium'::text, 'low'::text])))
CREATE UNIQUE INDEX monitor_incident_severity_cha_incident_id_generation_observ_key ON public.monitor_incident_severity_changes USING btree (incident_id, generation, observation_seq)
CREATE UNIQUE INDEX monitor_incident_severity_changes_pkey ON public.monitor_incident_severity_changes USING btree (id)
CREATE INDEX monitor_incident_severity_changes_timeline ON public.monitor_incident_severity_changes USING btree (incident_id, observed_at, id)
```

## monitor_incidents

Table • Open and resolved monitoring incidents.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `incident_id` | uuid | NOT NULL | — |
| `domain_id` | uuid | NOT NULL | — |
| `domain` | text | NOT NULL | — |
| `opening_generation` | bigint | NOT NULL | — |
| `opening_seq` | bigint | NOT NULL | — |
| `opened_at` | timestamp with time zone | NOT NULL | — |
| `trigger_reason` | text | NOT NULL | — |
| `resolved_at` | timestamp with time zone | NULL | — |
| `closing_generation` | bigint | NULL | — |
| `closing_seq` | bigint | NULL | — |
| `resolved` | boolean | NOT NULL | `false` |
| `created_at` | timestamp with time zone | NOT NULL | `clock_timestamp()` |
| `severity` | text | NOT NULL | `'critical'::text` |
| `first_failed_at` | timestamp with time zone | NULL | — |
| `first_failure_evidence` | jsonb | NULL | — |
| `first_failure_evidence_expires_at` | timestamp with time zone | NULL | — |
| `recovery_successes` | integer | NOT NULL | `0` |
| `recovery_generation` | bigint | NULL | — |
| `acknowledged_by_user_id` | uuid | NULL | — |
| `acknowledged_by` | text | NULL | — |
| `acknowledged_at` | timestamp with time zone | NULL | — |
| `rca_revision` | bigint | NOT NULL | `0` |
| `rca_status` | text | NULL | — |
| `rca_body` | text | NULL | — |
| `rca_updated_by_user_id` | uuid | NULL | — |
| `rca_updated_by` | text | NULL | — |
| `rca_updated_at` | timestamp with time zone | NULL | — |
| `failure_kind` | text | NULL | — |
| `last_reminder_at` | timestamp with time zone | NULL | — |
| `reminder_sequence` | bigint | NOT NULL | `0` |
| `opening_service_type` | text | NULL | — |
| `opening_failure_kind` | text | NULL | — |

```sql
monitor_incident_acknowledgement_complete CHECK ((num_nonnulls(acknowledged_by_user_id, acknowledged_by, acknowledged_at) = ANY (ARRAY[0, 3])))
monitor_incident_rca_complete CHECK ((num_nonnulls(rca_status, rca_body, rca_updated_by_user_id, rca_updated_by, rca_updated_at) = ANY (ARRAY[0, 5])))
monitor_incidents_domain_id_fkey FOREIGN KEY (domain_id) REFERENCES monitored_domains(domain_id)
monitor_incidents_pkey PRIMARY KEY (incident_id)
monitor_incidents_rca_body_check CHECK (((octet_length(rca_body) >= 1) AND (octet_length(rca_body) <= 4000)))
monitor_incidents_rca_revision_check CHECK ((rca_revision >= 0))
monitor_incidents_rca_status_check CHECK ((rca_status = ANY (ARRAY['suspected'::text, 'verified'::text])))
monitor_incidents_recovery_successes_check CHECK ((recovery_successes >= 0))
monitor_incidents_reminder_sequence_check CHECK ((reminder_sequence >= 0))
monitor_incidents_severity_check CHECK ((severity = ANY (ARRAY['critical'::text, 'high'::text, 'medium'::text, 'low'::text])))
CREATE INDEX monitor_incidents_domain_history_order ON public.monitor_incidents USING btree (domain, opened_at DESC, incident_id DESC)
CREATE INDEX monitor_incidents_domain_time ON public.monitor_incidents USING btree (domain_id, opened_at DESC)
CREATE INDEX monitor_incidents_evidence_expiry ON public.monitor_incidents USING btree (first_failure_evidence_expires_at) WHERE (first_failure_evidence IS NOT NULL)
CREATE INDEX monitor_incidents_failure_time ON public.monitor_incidents USING btree (COALESCE(first_failed_at, opened_at), incident_id)
CREATE INDEX monitor_incidents_history_order ON public.monitor_incidents USING btree (opened_at DESC, incident_id DESC)
CREATE UNIQUE INDEX monitor_incidents_pkey ON public.monitor_incidents USING btree (incident_id)
CREATE INDEX monitor_incidents_recovery_time ON public.monitor_incidents USING btree (resolved_at) WHERE resolved
CREATE INDEX monitor_incidents_recurrence ON public.monitor_incidents USING btree (domain_id, opening_failure_kind, opened_at DESC, incident_id DESC) WHERE (resolved AND (opening_failure_kind IS NOT NULL))
CREATE UNIQUE INDEX monitor_one_open_incident ON public.monitor_incidents USING btree (domain_id) WHERE (NOT resolved)
```

## monitor_job_attempts

Table • Execution attempts by lease.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `job_id` | uuid | NOT NULL | — |
| `lease_token` | bigint | NOT NULL | — |
| `observation_seq` | bigint | NOT NULL | — |
| `claimed_at` | timestamp with time zone | NOT NULL | `clock_timestamp()` |
| `network_not_after` | timestamp with time zone | NOT NULL | — |
| `ended_at` | timestamp with time zone | NULL | — |
| `outcome` | text | NULL | — |
| `failure_code` | text | NULL | — |

```sql
monitor_job_attempts_job_id_fkey FOREIGN KEY (job_id) REFERENCES jobs(job_id)
monitor_job_attempts_pkey PRIMARY KEY (job_id, lease_token)
CREATE UNIQUE INDEX monitor_job_attempts_pkey ON public.monitor_job_attempts USING btree (job_id, lease_token)
```

## monitor_latest_results

Table • Latest results by domain.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `domain_id` | uuid | NOT NULL | — |
| `generation` | bigint | NOT NULL | — |
| `history_id` | integer | NOT NULL | — |
| `checked_at` | timestamp with time zone | NOT NULL | — |
| `result_json` | jsonb | NOT NULL | — |
| `observation_seq` | bigint | NOT NULL | `0` |

```sql
monitor_latest_results_domain_id_fkey FOREIGN KEY (domain_id) REFERENCES monitored_domains(domain_id)
monitor_latest_results_pkey PRIMARY KEY (domain_id)
track_monitor_latest_result_change TRIGGER DEFERRABLE INITIALLY DEFERRED
CREATE UNIQUE INDEX monitor_latest_results_pkey ON public.monitor_latest_results USING btree (domain_id)
```

## monitor_lifecycle_events

Table • Monitoring lifecycle transitions.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `id` | bigint | NOT NULL | `nextval('monitor_lifecycle_events_id_seq'::regclass)` |
| `domain_id` | uuid | NOT NULL | — |
| `generation` | bigint | NOT NULL | — |
| `effective_at` | timestamp with time zone | NOT NULL | `CURRENT_TIMESTAMP` |
| `schedule_revision` | bigint | NOT NULL | `1` |
| `config_revision` | bigint | NOT NULL | `1` |
| `action` | text | NOT NULL | `'legacy-import'::text` |
| `is_active` | boolean | NOT NULL | — |
| `in_use` | boolean | NOT NULL | — |
| `retired` | boolean | NOT NULL | — |
| `interval_seconds` | integer | NULL | — |
| `actor` | text | NOT NULL | — |

```sql
monitor_lifecycle_events_pkey PRIMARY KEY (id)
CREATE INDEX lifecycle_domain_time ON public.monitor_lifecycle_events USING btree (domain_id, effective_at)
CREATE UNIQUE INDEX monitor_lifecycle_events_pkey ON public.monitor_lifecycle_events USING btree (id)
```

## monitor_maintenance_schedules

Table • Maintenance schedules.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `id` | uuid | NOT NULL | — |
| `scope` | text | NOT NULL | — |
| `target` | text | NOT NULL | — |
| `reason` | text | NOT NULL | — |
| `mute` | boolean | NOT NULL | — |
| `exclude_sla` | boolean | NOT NULL | — |
| `recurrence` | text | NOT NULL | — |
| `created_at` | timestamp with time zone | NOT NULL | `clock_timestamp()` |
| `created_by` | text | NOT NULL | — |

```sql
monitor_maintenance_schedules_pkey PRIMARY KEY (id)
monitor_maintenance_schedules_reason_check CHECK (((octet_length(reason) >= 1) AND (octet_length(reason) <= 1000)))
monitor_maintenance_schedules_recurrence_check CHECK ((recurrence = ANY (ARRAY['once'::text, 'daily'::text, 'weekly'::text])))
monitor_maintenance_schedules_scope_check CHECK ((scope = ANY (ARRAY['domain'::text, 'environment'::text, 'service_type'::text])))
CREATE UNIQUE INDEX monitor_maintenance_schedules_pkey ON public.monitor_maintenance_schedules USING btree (id)
```

## monitor_maintenance_targets

Table • Scheduled maintenance targets.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `schedule_id` | uuid | NOT NULL | — |
| `domain_id` | uuid | NOT NULL | — |

```sql
monitor_maintenance_targets_domain_id_fkey FOREIGN KEY (domain_id) REFERENCES monitored_domains(domain_id)
monitor_maintenance_targets_pkey PRIMARY KEY (schedule_id, domain_id)
monitor_maintenance_targets_schedule_id_fkey FOREIGN KEY (schedule_id) REFERENCES monitor_maintenance_schedules(id)
CREATE INDEX monitor_maintenance_domain ON public.monitor_maintenance_targets USING btree (domain_id, schedule_id)
CREATE UNIQUE INDEX monitor_maintenance_targets_pkey ON public.monitor_maintenance_targets USING btree (schedule_id, domain_id)
```

## monitor_maintenance_windows

Table • Actual maintenance windows.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `id` | bigint | NOT NULL | GENERATED ALWAYS AS IDENTITY |
| `schedule_id` | uuid | NOT NULL | — |
| `starts_at` | timestamp with time zone | NOT NULL | — |
| `ends_at` | timestamp with time zone | NOT NULL | — |
| `summary` | jsonb | NULL | — |
| `summarized_at` | timestamp with time zone | NULL | — |

```sql
monitor_maintenance_windows_check CHECK ((starts_at < ends_at))
monitor_maintenance_windows_pkey PRIMARY KEY (id)
monitor_maintenance_windows_schedule_id_fkey FOREIGN KEY (schedule_id) REFERENCES monitor_maintenance_schedules(id)
monitor_maintenance_windows_schedule_id_starts_at_key UNIQUE (schedule_id, starts_at)
CREATE INDEX monitor_maintenance_summary_due ON public.monitor_maintenance_windows USING btree (ends_at, id) WHERE (summary IS NULL)
CREATE UNIQUE INDEX monitor_maintenance_windows_pkey ON public.monitor_maintenance_windows USING btree (id)
CREATE UNIQUE INDEX monitor_maintenance_windows_schedule_id_starts_at_key ON public.monitor_maintenance_windows USING btree (schedule_id, starts_at)
```

## monitor_notification_reads

Table • Notification read receipts by user.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `user_id` | uuid | NOT NULL | — |
| `notification_id` | integer | NOT NULL | — |
| `read_at` | timestamp with time zone | NOT NULL | `clock_timestamp()` |

```sql
monitor_notification_reads_notification_id_fkey FOREIGN KEY (notification_id) REFERENCES alert_outbox(id) ON DELETE CASCADE
monitor_notification_reads_pkey PRIMARY KEY (user_id, notification_id)
monitor_notification_reads_user_id_fkey FOREIGN KEY (user_id) REFERENCES users(user_id) ON DELETE CASCADE
CREATE UNIQUE INDEX monitor_notification_reads_pkey ON public.monitor_notification_reads USING btree (user_id, notification_id)
```

## monitor_result_changes

Table • Result revisions by domain.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `domain` | character varying(255) | NOT NULL | — |
| `revision` | bigint | NOT NULL | — |

```sql
monitor_result_changes_pkey PRIMARY KEY (domain)
CREATE UNIQUE INDEX monitor_result_changes_pkey ON public.monitor_result_changes USING btree (domain)
CREATE INDEX monitor_result_changes_revision ON public.monitor_result_changes USING btree (revision)
```

## monitor_result_revision

Table • Global result revision.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `singleton` | boolean | NOT NULL | `true` |
| `revision` | bigint | NOT NULL | `0` |
| `reset_revision` | bigint | NOT NULL | `0` |
| `min_revision` | bigint | NULL | — |

```sql
monitor_result_revision_pkey PRIMARY KEY (singleton)
monitor_result_revision_singleton_check CHECK (singleton)
CREATE UNIQUE INDEX monitor_result_revision_pkey ON public.monitor_result_revision USING btree (singleton)
```

## monitor_schedules

Table • Next scheduled check by domain.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `domain_id` | uuid | NOT NULL | — |
| `generation` | bigint | NOT NULL | — |
| `schedule_revision` | bigint | NOT NULL | — |
| `enabled` | boolean | NOT NULL | — |
| `anchor_at` | timestamp with time zone | NOT NULL | — |
| `interval_seconds` | integer | NOT NULL | — |
| `next_due_at` | timestamp with time zone | NOT NULL | — |
| `coalesced_slots_count` | bigint | NOT NULL | `0` |
| `last_completed_job_id` | uuid | NULL | — |
| `updated_at` | timestamp with time zone | NOT NULL | `clock_timestamp()` |

```sql
monitor_schedules_domain_id_fkey FOREIGN KEY (domain_id) REFERENCES monitored_domains(domain_id)
monitor_schedules_interval_seconds_check CHECK (((interval_seconds >= 60) AND (interval_seconds <= 86400)))
monitor_schedules_pkey PRIMARY KEY (domain_id)
CREATE INDEX monitor_schedules_due ON public.monitor_schedules USING btree (next_due_at, domain_id) WHERE enabled
CREATE UNIQUE INDEX monitor_schedules_pkey ON public.monitor_schedules USING btree (domain_id)
```

## monitor_sla_calendar_versions

Table • SLA calendar versions.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `revision` | uuid | NOT NULL | `gen_random_uuid()` |
| `domain_id` | uuid | NOT NULL | — |
| `calendar` | jsonb | NOT NULL | — |
| `effective_from` | timestamp with time zone | NOT NULL | — |
| `author_user_id` | uuid | NOT NULL | — |

```sql
monitor_sla_calendar_versions_calendar_check CHECK ((jsonb_typeof(calendar) = ANY (ARRAY['object'::text, 'null'::text])))
monitor_sla_calendar_versions_domain_id_effective_from_key UNIQUE (domain_id, effective_from)
monitor_sla_calendar_versions_domain_id_fkey FOREIGN KEY (domain_id) REFERENCES monitored_domains(domain_id)
monitor_sla_calendar_versions_pkey PRIMARY KEY (revision)
CREATE UNIQUE INDEX monitor_sla_calendar_versions_domain_id_effective_from_key ON public.monitor_sla_calendar_versions USING btree (domain_id, effective_from)
CREATE UNIQUE INDEX monitor_sla_calendar_versions_pkey ON public.monitor_sla_calendar_versions USING btree (revision)
```

## monitor_sla_target_versions

Table • SLA target versions.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `revision` | uuid | NOT NULL | `gen_random_uuid()` |
| `domain_id` | uuid | NOT NULL | — |
| `target_ppm` | integer | NOT NULL | — |
| `effective_from` | timestamp with time zone | NOT NULL | — |
| `author_user_id` | uuid | NOT NULL | — |

```sql
monitor_sla_target_versions_domain_id_effective_from_key UNIQUE (domain_id, effective_from)
monitor_sla_target_versions_domain_id_fkey FOREIGN KEY (domain_id) REFERENCES monitored_domains(domain_id)
monitor_sla_target_versions_pkey PRIMARY KEY (revision)
monitor_sla_target_versions_target_ppm_check CHECK (((target_ppm >= 1) AND (target_ppm <= 1000000)))
CREATE UNIQUE INDEX monitor_sla_target_versions_domain_id_effective_from_key ON public.monitor_sla_target_versions USING btree (domain_id, effective_from)
CREATE UNIQUE INDEX monitor_sla_target_versions_pkey ON public.monitor_sla_target_versions USING btree (revision)
```

## monitor_ssl_renewals

Table • Certificate renewal history.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `domain_id` | uuid | NOT NULL | — |
| `generation` | bigint | NOT NULL | — |
| `observation_seq` | bigint | NOT NULL | — |
| `observed_at` | timestamp with time zone | NOT NULL | — |
| `previous_fingerprint` | text | NOT NULL | — |
| `fingerprint` | text | NOT NULL | — |
| `previous_not_before` | timestamp with time zone | NOT NULL | — |
| `previous_not_after` | timestamp with time zone | NOT NULL | — |
| `not_before` | timestamp with time zone | NOT NULL | — |
| `not_after` | timestamp with time zone | NOT NULL | — |

```sql
monitor_ssl_renewals_domain_id_fkey FOREIGN KEY (domain_id) REFERENCES monitored_domains(domain_id)
monitor_ssl_renewals_domain_id_generation_fingerprint_key UNIQUE (domain_id, generation, fingerprint)
monitor_ssl_renewals_pkey PRIMARY KEY (domain_id, generation, observation_seq)
CREATE UNIQUE INDEX monitor_ssl_renewals_domain_id_generation_fingerprint_key ON public.monitor_ssl_renewals USING btree (domain_id, generation, fingerprint)
CREATE UNIQUE INDEX monitor_ssl_renewals_pkey ON public.monitor_ssl_renewals USING btree (domain_id, generation, observation_seq)
```

## monitored_domains

Table • Domain inventory.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `domain` | character varying(255) | NOT NULL | — |
| `added_at` | timestamp with time zone | NOT NULL | — |
| `tags` | character varying(500) | NULL | `''::character varying` |
| `unit_owner` | character varying(255) | NULL | — |
| `pic_name` | character varying(255) | NULL | — |
| `pic_contact` | character varying(255) | NULL | — |
| `description` | text | NULL | — |
| `environment` | character varying(50) | NULL | — |
| `is_public` | boolean | NOT NULL | `true` |
| `is_active` | boolean | NOT NULL | `true` |
| `in_use` | boolean | NOT NULL | `true` |
| `service_type` | character varying(100) | NULL | — |
| `scan_interval_override` | integer | NULL | — |
| `public_label` | character varying(100) | NULL | — |
| `domain_id` | uuid | NOT NULL | `gen_random_uuid()` |
| `generation` | bigint | NOT NULL | `1` |
| `schedule_revision` | bigint | NOT NULL | `1` |
| `retired_at` | timestamp with time zone | NULL | — |
| `managed` | boolean | NOT NULL | `true` |
| `allow_http_fallback` | boolean | NOT NULL | `false` |
| `health_policy` | text | NOT NULL | `'legacy_lt500'::text` |
| `accepted_http_status_codes` | smallint[] | NULL | — |
| `required_http_keyword` | text | NULL | — |
| `forbidden_http_keyword` | text | NULL | — |
| `expected_http_title` | text | NULL | — |
| `expected_http_final_url` | text | NULL | — |
| `check_timeout_override` | integer | NULL | — |
| `latency_threshold_ms` | integer | NULL | — |
| `ssl_warn_days_override` | integer | NULL | — |
| `ssl_critical_days_override` | integer | NULL | — |
| `failure_confirmations_override` | integer | NULL | — |
| `monitoring_profile` | text | NOT NULL | `'standard'::text` |
| `criticality` | text | NULL | — |
| `metadata_revision` | bigint | NOT NULL | `0` |
| `monitoring_endpoints` | jsonb | NOT NULL | `'[]'::jsonb` |
| `min_response_size_bytes` | integer | NULL | — |
| `max_response_size_bytes` | integer | NULL | — |
| `operational_note` | text | NULL | — |
| `operational_note_updated_at` | timestamp with time zone | NULL | — |
| `operational_note_updated_by` | text | NULL | — |
| `http_title_tracking` | jsonb | NULL | — |
| `stable_html_selectors` | jsonb | NOT NULL | `'[]'::jsonb` |

```sql
domain_interval CHECK (((scan_interval_override IS NULL) OR ((scan_interval_override >= 60) AND (scan_interval_override <= 86400))))
monitored_domains_accepted_http_status_codes_check CHECK ((((cardinality(accepted_http_status_codes) >= 1) AND (cardinality(accepted_http_status_codes) <= 500)) AND (array_position(accepted_http_status_codes, NULL::smallint) IS NULL) AND (100 <= ALL (accepted_http_status_codes)) AND (599 >= ALL (accepted_http_status_codes))))
monitored_domains_check CHECK ((ssl_critical_days_override <= ssl_warn_days_override))
monitored_domains_check1 CHECK ((min_response_size_bytes <= max_response_size_bytes))
monitored_domains_check2 CHECK (((operational_note_updated_at IS NULL) = (operational_note_updated_by IS NULL)))
monitored_domains_check3 CHECK (((operational_note IS NULL) OR (operational_note_updated_at IS NOT NULL)))
monitored_domains_check_timeout_override_check CHECK (((check_timeout_override >= 1) AND (check_timeout_override <= 20)))
monitored_domains_criticality_check CHECK ((criticality = ANY (ARRAY['critical'::text, 'high'::text, 'normal'::text, 'low'::text])))
monitored_domains_domain_id_key UNIQUE (domain_id)
monitored_domains_expected_http_final_url_check CHECK (((octet_length(expected_http_final_url) >= 1) AND (octet_length(expected_http_final_url) <= 2048)))
monitored_domains_expected_http_title_check CHECK (((octet_length(expected_http_title) >= 1) AND (octet_length(expected_http_title) <= 512)))
monitored_domains_failure_confirmations_override_check CHECK (((failure_confirmations_override >= 1) AND (failure_confirmations_override <= 10000)))
monitored_domains_forbidden_http_keyword_check CHECK (((octet_length(forbidden_http_keyword) >= 1) AND (octet_length(forbidden_http_keyword) <= 256)))
monitored_domains_generation_check CHECK ((generation > 0))
monitored_domains_health_policy_check CHECK ((health_policy = ANY (ARRAY['legacy_lt500'::text, 'healthy_2xx3xx'::text])))
monitored_domains_http_title_tracking_check CHECK (((http_title_tracking IS NULL) OR
CASE
    WHEN (jsonb_typeof(http_title_tracking) = 'array'::text) THEN (jsonb_array_length(http_title_tracking) <= 3)
    ELSE false
END))
monitored_domains_latency_threshold_ms_check CHECK (((latency_threshold_ms >= 1) AND (latency_threshold_ms <= 20000)))
monitored_domains_max_response_size_bytes_check CHECK (((max_response_size_bytes >= 0) AND (max_response_size_bytes <= 1048576)))
monitored_domains_metadata_revision_check CHECK ((metadata_revision >= 0))
monitored_domains_min_response_size_bytes_check CHECK (((min_response_size_bytes >= 0) AND (min_response_size_bytes <= 1048576)))
monitored_domains_monitoring_endpoints_check CHECK (
CASE
    WHEN (jsonb_typeof(monitoring_endpoints) = 'array'::text) THEN (jsonb_array_length(monitoring_endpoints) <= 3)
    ELSE false
END)
monitored_domains_monitoring_profile_check CHECK ((monitoring_profile = ANY (ARRAY['standard'::text, 'critical'::text, 'api'::text, 'slow_response'::text, 'low_priority'::text, 'custom'::text])))
monitored_domains_operational_note_check CHECK ((octet_length(operational_note) <= 4000))
monitored_domains_pkey PRIMARY KEY (domain)
monitored_domains_required_http_keyword_check CHECK (((octet_length(required_http_keyword) >= 1) AND (octet_length(required_http_keyword) <= 256)))
monitored_domains_schedule_revision_check CHECK ((schedule_revision > 0))
monitored_domains_ssl_critical_days_override_check CHECK (((ssl_critical_days_override >= 0) AND (ssl_critical_days_override <= 36500)))
monitored_domains_ssl_warn_days_override_check CHECK (((ssl_warn_days_override >= 0) AND (ssl_warn_days_override <= 36500)))
monitored_domains_stable_html_selectors_check CHECK (
CASE
    WHEN (jsonb_typeof(stable_html_selectors) = 'array'::text) THEN (jsonb_array_length(stable_html_selectors) <= 3)
    ELSE false
END)
track_monitor_domain_result_membership TRIGGER DEFERRABLE INITIALLY DEFERRED
track_monitor_domain_result_update TRIGGER DEFERRABLE INITIALLY DEFERRED
CREATE UNIQUE INDEX monitored_domains_domain_id_key ON public.monitored_domains USING btree (domain_id)
CREATE UNIQUE INDEX monitored_domains_pkey ON public.monitored_domains USING btree (domain)
```

## scan_jobs

Table • Agent scan jobs.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `id` | uuid | NOT NULL | `gen_random_uuid()` |
| `agent_id` | uuid | NULL | — |
| `job_type` | character varying(20) | NULL | — |
| `status` | character varying(20) | NULL | `'pending'::character varying` |
| `started_at` | timestamp with time zone | NULL | — |
| `finished_at` | timestamp with time zone | NULL | — |
| `summary` | jsonb | NULL | — |
| `created_at` | timestamp with time zone | NULL | `CURRENT_TIMESTAMP` |

```sql
scan_jobs_agent_id_fkey FOREIGN KEY (agent_id) REFERENCES agents(id) ON DELETE CASCADE
scan_jobs_pkey PRIMARY KEY (id)
CREATE INDEX ix_scan_jobs_agent_id ON public.scan_jobs USING btree (agent_id)
CREATE UNIQUE INDEX scan_jobs_pkey ON public.scan_jobs USING btree (id)
```

## scan_results

Table • Agent scan findings.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `id` | uuid | NOT NULL | `gen_random_uuid()` |
| `agent_id` | uuid | NULL | — |
| `file_path` | text | NOT NULL | — |
| `file_hash` | character varying(64) | NULL | — |
| `file_size` | integer | NULL | — |
| `risk_score` | integer | NULL | — |
| `risk_level` | character varying(10) | NULL | — |
| `threat_type` | character varying(50) | NULL | — |
| `yara_matches` | jsonb | NULL | — |
| `ast_findings` | jsonb | NULL | — |
| `entropy_score` | double precision | NULL | — |
| `ml_confidence` | double precision | NULL | — |
| `metadata_json` | jsonb | NULL | — |
| `status` | character varying(20) | NULL | `'pending'::character varying` |
| `scanned_at` | timestamp with time zone | NULL | `CURRENT_TIMESTAMP` |
| `event_id` | uuid | NULL | — |
| `event_type` | text | NOT NULL | `'file_content'::text` |
| `observed_at` | timestamp with time zone | NULL | — |
| `payload_sha256` | text | NULL | — |
| `evidence_detail` | text | NOT NULL | `'legacy_import'::text` |
| `rule_version` | bigint | NULL | — |

```sql
scan_results_agent_id_fkey FOREIGN KEY (agent_id) REFERENCES agents(id) ON DELETE CASCADE
scan_results_pkey PRIMARY KEY (id)
CREATE INDEX ix_scan_results_agent_id ON public.scan_results USING btree (agent_id)
CREATE UNIQUE INDEX scan_results_pkey ON public.scan_results USING btree (id)
CREATE UNIQUE INDEX webshield_event_identity ON public.scan_results USING btree (agent_id, event_id) WHERE (event_id IS NOT NULL)
CREATE INDEX webshield_results_recent ON public.scan_results USING btree (scanned_at DESC, id)
```

## security_batch_views

Table • Security batch state by owner.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `owner_id` | uuid | NOT NULL | — |
| `job_id` | uuid | NULL | — |

```sql
security_batch_views_job_id_fkey FOREIGN KEY (job_id) REFERENCES jobs(job_id)
security_batch_views_pkey PRIMARY KEY (owner_id)
CREATE UNIQUE INDEX security_batch_views_pkey ON public.security_batch_views USING btree (owner_id)
```

## security_job_items

Table • Targets in security jobs.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `job_id` | uuid | NOT NULL | — |
| `domain` | text | NOT NULL | — |
| `domain_id` | uuid | NOT NULL | — |
| `generation` | bigint | NOT NULL | — |
| `status` | text | NOT NULL | `'pending'::text` |
| `result` | jsonb | NULL | — |

```sql
security_job_items_job_id_fkey FOREIGN KEY (job_id) REFERENCES jobs(job_id)
security_job_items_pkey PRIMARY KEY (job_id, domain)
security_job_items_status_check CHECK ((status = ANY (ARRAY['pending'::text, 'completed'::text, 'failed'::text])))
CREATE UNIQUE INDEX security_job_items_pkey ON public.security_job_items USING btree (job_id, domain)
```

## security_scans

Table • Domain security scan results.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `id` | integer | NOT NULL | `nextval('security_scans_id_seq'::regclass)` |
| `domain` | character varying(255) | NOT NULL | — |
| `scanned_at` | timestamp with time zone | NOT NULL | `CURRENT_TIMESTAMP` |
| `overall_score` | integer | NULL | — |
| `overall_grade` | character varying(2) | NULL | — |
| `result_json` | jsonb | NOT NULL | — |
| `source_job_id` | uuid | NULL | — |

```sql
security_scans_pkey PRIMARY KEY (id)
security_scans_source_job_id_fkey FOREIGN KEY (source_job_id) REFERENCES jobs(job_id)
CREATE INDEX ix_security_scans_domain ON public.security_scans USING btree (domain)
CREATE INDEX ix_security_scans_domain_scanned_at ON public.security_scans USING btree (domain, scanned_at)
CREATE UNIQUE INDEX security_scans_job_domain ON public.security_scans USING btree (source_job_id, domain) WHERE (source_job_id IS NOT NULL)
CREATE UNIQUE INDEX security_scans_pkey ON public.security_scans USING btree (id)
```

## storage_capacity_samples

Table • Daily storage capacity samples.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `scope` | text | NOT NULL | — |
| `source_key` | text | NOT NULL | — |
| `sample_day` | date | NOT NULL | — |
| `sampled_at` | timestamp with time zone | NOT NULL | — |
| `sample_bytes` | bigint | NOT NULL | — |

```sql
storage_capacity_samples_pkey PRIMARY KEY (scope, source_key, sample_day)
storage_capacity_samples_sample_bytes_check CHECK ((sample_bytes >= 0))
storage_capacity_samples_scope_check CHECK ((scope = ANY (ARRAY['database'::text, 'native_backup'::text, 'backend_root_filesystem'::text, 'backup_filesystem'::text])))
CREATE UNIQUE INDEX storage_capacity_samples_pkey ON public.storage_capacity_samples USING btree (scope, source_key, sample_day)
```

## users

Table • Accounts and roles.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `username` | character varying(100) | NOT NULL | — |
| `password_hash` | character varying(255) | NOT NULL | — |
| `role` | character varying(20) | NOT NULL | `'user'::character varying` |
| `is_active` | boolean | NOT NULL | `true` |
| `created_at` | timestamp with time zone | NULL | — |
| `last_login_at` | timestamp with time zone | NULL | — |
| `user_id` | uuid | NOT NULL | `gen_random_uuid()` |
| `auth_revision` | bigint | NOT NULL | `1` |

```sql
users_auth_revision_check CHECK ((auth_revision > 0))
users_pkey PRIMARY KEY (username)
users_role CHECK (((role)::text = ANY ((ARRAY['admin'::character varying, 'user'::character varying])::text[])))
users_user_id_key UNIQUE (user_id)
CREATE UNIQUE INDEX users_pkey ON public.users USING btree (username)
CREATE UNIQUE INDEX users_user_id_key ON public.users USING btree (user_id)
```

## webshield_rate_limits

Table • Agent request limits.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `agent_id` | uuid | NOT NULL | — |
| `window_at` | timestamp with time zone | NOT NULL | `now()` |
| `requests` | integer | NOT NULL | `0` |

```sql
webshield_rate_limits_agent_id_fkey FOREIGN KEY (agent_id) REFERENCES agents(id)
webshield_rate_limits_pkey PRIMARY KEY (agent_id)
CREATE UNIQUE INDEX webshield_rate_limits_pkey ON public.webshield_rate_limits USING btree (agent_id)
```

## webshield_rule_manifest

Table • Rule set version.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `singleton` | boolean | NOT NULL | `true` |
| `version` | bigint | NOT NULL | `0` |
| `sha256` | text | NOT NULL | — |
| `rules` | jsonb | NOT NULL | `'[]'::jsonb` |

```sql
webshield_rule_manifest_pkey PRIMARY KEY (singleton)
webshield_rule_manifest_singleton_check CHECK (singleton)
CREATE UNIQUE INDEX webshield_rule_manifest_pkey ON public.webshield_rule_manifest USING btree (singleton)
```

## yara_rules

Table • YARA detection rules.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `id` | uuid | NOT NULL | `gen_random_uuid()` |
| `name` | character varying(255) | NOT NULL | — |
| `content` | text | NOT NULL | — |
| `category` | character varying(50) | NULL | — |
| `is_active` | boolean | NULL | `true` |
| `version` | integer | NULL | `1` |
| `created_by` | character varying(100) | NULL | — |
| `created_at` | timestamp with time zone | NULL | `CURRENT_TIMESTAMP` |
| `updated_at` | timestamp with time zone | NULL | `CURRENT_TIMESTAMP` |
| `validation_status` | text | NOT NULL | `'unverified'::text` |

```sql
yara_rules_name_key UNIQUE (name)
yara_rules_pkey PRIMARY KEY (id)
CREATE UNIQUE INDEX yara_rules_name_key ON public.yara_rules USING btree (name)
CREATE UNIQUE INDEX yara_rules_pkey ON public.yara_rules USING btree (id)
```

## alert_jobs

View • Alert job projection.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `id` | uuid | NULL | — |
| `owner_id` | uuid | NULL | — |
| `kind` | text | NULL | — |
| `status` | text | NULL | — |
| `payload` | jsonb | NULL | — |
| `idempotency_key` | text | NULL | — |
| `submitted_at` | timestamp with time zone | NULL | — |
| `finished_at` | timestamp with time zone | NULL | — |
| `error_code` | text | NULL | — |
| `lease_owner` | uuid | NULL | — |
| `lease_token` | bigint | NULL | — |
| `lease_until` | timestamp with time zone | NULL | — |

## check_history_daily

View • Daily aggregates.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `domain` | character varying(255) | NULL | — |
| `bucket` | timestamp with time zone | NULL | — |
| `total` | bigint | NULL | — |
| `online` | bigint | NULL | — |
| `offline` | bigint | NULL | — |
| `latency_count` | bigint | NULL | — |
| `latency_sum` | double precision | NULL | — |
| `min_ms` | double precision | NULL | — |
| `max_ms` | double precision | NULL | — |

## check_history_hourly

View • Hourly aggregates.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `domain` | character varying(255) | NULL | — |
| `bucket` | timestamp with time zone | NULL | — |
| `total` | bigint | NULL | — |
| `online` | bigint | NULL | — |
| `offline` | bigint | NULL | — |
| `latency_count` | bigint | NULL | — |
| `latency_sum` | double precision | NULL | — |
| `min_ms` | double precision | NULL | — |
| `max_ms` | double precision | NULL | — |

## monitor_domain_criticality

View • Domain criticality.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `domain_id` | uuid | NULL | — |
| `criticality` | text | NULL | — |
| `priority_boost_seconds` | integer | NULL | — |
| `default_incident_severity` | text | NULL | — |

## monitor_domain_metadata

View • Domain metadata.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `domain` | character varying(255) | NULL | — |
| `added_at` | timestamp with time zone | NULL | — |
| `tags` | character varying(500) | NULL | — |
| `unit_owner` | character varying(255) | NULL | — |
| `pic_name` | character varying(255) | NULL | — |
| `pic_contact` | character varying(255) | NULL | — |
| `description` | text | NULL | — |
| `environment` | character varying(50) | NULL | — |
| `is_public` | boolean | NULL | — |
| `is_active` | boolean | NULL | — |
| `in_use` | boolean | NULL | — |
| `service_type` | character varying(100) | NULL | — |
| `scan_interval_override` | integer | NULL | — |
| `public_label` | character varying(100) | NULL | — |
| `domain_id` | uuid | NULL | — |
| `generation` | bigint | NULL | — |
| `schedule_revision` | bigint | NULL | — |
| `retired_at` | timestamp with time zone | NULL | — |
| `managed` | boolean | NULL | — |
| `allow_http_fallback` | boolean | NULL | — |
| `health_policy` | text | NULL | — |
| `accepted_http_status_codes` | smallint[] | NULL | — |
| `required_http_keyword` | text | NULL | — |
| `forbidden_http_keyword` | text | NULL | — |
| `expected_http_title` | text | NULL | — |
| `expected_http_final_url` | text | NULL | — |
| `check_timeout_override` | integer | NULL | — |
| `latency_threshold_ms` | integer | NULL | — |
| `ssl_warn_days_override` | integer | NULL | — |
| `ssl_critical_days_override` | integer | NULL | — |
| `failure_confirmations_override` | integer | NULL | — |
| `monitoring_profile` | text | NULL | — |
| `effective_monitoring` | jsonb | NULL | — |

## monitor_domain_profile_settings

View • Domain profile settings.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `domain_id` | uuid | NULL | — |
| `scan_interval_override` | integer | NULL | — |
| `check_timeout_override` | integer | NULL | — |
| `latency_threshold_ms` | integer | NULL | — |
| `ssl_warn_days_override` | integer | NULL | — |
| `ssl_critical_days_override` | integer | NULL | — |
| `failure_confirmations_override` | integer | NULL | — |

## monitor_notifications

View • Combined notifications.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `id` | integer | NULL | — |
| `domain` | character varying(255) | NULL | — |
| `severity` | character varying(20) | NULL | — |
| `event_type` | character varying(50) | NULL | — |
| `created_at` | timestamp with time zone | NULL | — |
| `incident_id` | uuid | NULL | — |

## monitoring_profiles

View • Monitoring profiles.

| Column | Type | Nullability | Default |
|---|---|---|---|
| `name` | text | NULL | — |
| `interval_seconds` | integer | NULL | — |
| `timeout_seconds` | integer | NULL | — |
| `latency_ms` | integer | NULL | — |
| `ssl_warn_days` | integer | NULL | — |
| `ssl_critical_days` | integer | NULL | — |
| `failure_confirmations` | integer | NULL | — |
