# AppMon entity relationships

> Document type • Entity relationship diagrams for analysts and developers | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../README.md) · [Glossary](../glossary.md) · [Index](README.md) · [Data dictionary](data-dictionary.md) · [SQL schema](../02-architecture/database-schema.md)

## Database overview

The `public` schema comes from [66 migrations](../../backend/migrations) applied in order to an isolated PostgreSQL 16 instance with TimescaleDB 2.17.2. The catalog covers 55 tables and 8 views, with 620 columns across both. It excludes extension internals, SQLx migration tracking, and manual server changes. The [analytics migration](../../backend/migrations/0008_analytics.sql) turns `check_history` into a time-partitioned hypertable and defines two continuous aggregates, `check_history_hourly` and `check_history_daily`.

## Logical model

Arrows show how records participate in a workflow. The physical model below identifies the relationships enforced by foreign keys.

```mermaid
flowchart LR
  users --> auth_sessions
  users --> monitor_domain_favorites
  monitored_domains --> monitor_domain_favorites
  monitored_domains --> monitor_schedules --> jobs
  jobs --> monitor_job_attempts
  jobs --> check_history --> check_history_hourly
  check_history --> check_history_daily
  monitored_domains --> monitor_latest_results
  monitored_domains --> monitor_incidents --> monitor_incident_notes
  monitor_incidents --> alert_outbox --> alert_delivery_attempts
  agents --> scan_results
```

### Relationship cardinality

Two bars indicate exactly one parent. A circle indicates an optional relationship and a crow’s foot indicates many records. A domain can have many incidents over time. A partial unique index allows only one open incident per domain.

```mermaid
erDiagram
    users ||--o| admin_mfa : user_id
    admin_mfa ||--o{ admin_mfa_recovery_codes : user_id
    users ||--o{ auth_sessions : user_id
    agents |o--o{ file_baselines : agent_id
    monitored_domains ||--o{ monitor_domain_favorites : domain_id
    users ||--o{ monitor_domain_favorites : user_id
    monitor_incidents ||--o{ monitor_incident_corrective_actions : incident_id
    monitor_incidents ||--o{ monitor_incident_notes : incident_id
    monitored_domains ||--o{ monitor_incidents : domain_id
    jobs ||--o{ monitor_job_attempts : job_id
    monitored_domains ||--o| monitor_latest_results : domain_id
    monitored_domains ||--o{ monitor_maintenance_targets : domain_id
    monitor_maintenance_schedules ||--o{ monitor_maintenance_targets : schedule_id
    monitor_maintenance_schedules ||--o{ monitor_maintenance_windows : schedule_id
    monitored_domains ||--o| monitor_schedules : domain_id
    agents |o--o{ scan_results : agent_id
```

## Foreign keys

Each row maps a child column to a unique parent column. A non-null foreign key references exactly one parent. See the SQL schema for deletion rules, uniqueness, and nullability. Matching column names alone do not establish a foreign key.

| Child | Parent |
|---|---|
| `admin_mfa.user_id` | `users.user_id` |
| `admin_mfa_recovery_codes.user_id` | `admin_mfa.user_id` |
| `alert_delivery_attempts.outbox_id` | `alert_outbox.id` |
| `alert_outbox.alert_job_id` | `jobs.job_id` |
| `alert_outbox.grouped_into_outbox_id` | `alert_outbox.id` |
| `alert_outbox.reminder_incident_id` | `monitor_incidents.incident_id` |
| `alert_outbox.transition_incident_id` | `monitor_incidents.incident_id` |
| `alerts_webshield.scan_result_id` | `scan_results.id` |
| `auth_sessions.user_id` | `users.user_id` |
| `backup_artifacts.job_id` | `jobs.job_id` |
| `file_baselines.agent_id` | `agents.id` |
| `jobs.parent_job_id` | `jobs.job_id` |
| `monitor_dashboard_filters.domain_id` | `monitored_domains.domain_id` |
| `monitor_dashboard_filters.user_id` | `users.user_id` |
| `monitor_dns_history.domain_id` | `monitored_domains.domain_id` |
| `monitor_domain_favorites.domain_id` | `monitored_domains.domain_id` |
| `monitor_domain_favorites.user_id` | `users.user_id` |
| `monitor_domain_state.active_job_id` | `jobs.job_id` |
| `monitor_domain_state.domain_id` | `monitored_domains.domain_id` |
| `monitor_incident_change_markers.incident_id` | `monitor_incidents.incident_id` |
| `monitor_incident_corrective_actions.incident_id` | `monitor_incidents.incident_id` |
| `monitor_incident_notes.incident_id` | `monitor_incidents.incident_id` |
| `monitor_incident_severity_changes.incident_id` | `monitor_incidents.incident_id` |
| `monitor_incidents.domain_id` | `monitored_domains.domain_id` |
| `monitor_job_attempts.job_id` | `jobs.job_id` |
| `monitor_latest_results.domain_id` | `monitored_domains.domain_id` |
| `monitor_maintenance_targets.domain_id` | `monitored_domains.domain_id` |
| `monitor_maintenance_targets.schedule_id` | `monitor_maintenance_schedules.id` |
| `monitor_maintenance_windows.schedule_id` | `monitor_maintenance_schedules.id` |
| `monitor_notification_reads.notification_id` | `alert_outbox.id` |
| `monitor_notification_reads.user_id` | `users.user_id` |
| `monitor_schedules.domain_id` | `monitored_domains.domain_id` |
| `monitor_sla_calendar_versions.domain_id` | `monitored_domains.domain_id` |
| `monitor_sla_target_versions.domain_id` | `monitored_domains.domain_id` |
| `monitor_ssl_renewals.domain_id` | `monitored_domains.domain_id` |
| `scan_jobs.agent_id` | `agents.id` |
| `scan_results.agent_id` | `agents.id` |
| `security_batch_views.job_id` | `jobs.job_id` |
| `security_job_items.job_id` | `jobs.job_id` |
| `security_scans.source_job_id` | `jobs.job_id` |
| `webshield_rate_limits.agent_id` | `agents.id` |

## Physical model

Each diagram covers one object. Type names use PostgreSQL internals. Array types use an Array suffix in the diagrams. Views follow the tables.

[admin_mfa](#admin_mfa) · [admin_mfa_recovery_codes](#admin_mfa_recovery_codes) · [agents](#agents) · [alert_delivery_attempts](#alert_delivery_attempts) · [alert_delivery_clock](#alert_delivery_clock) · [alert_outbox](#alert_outbox) · [alert_state](#alert_state) · [alerts_webshield](#alerts_webshield) · [analytics_storage_state](#analytics_storage_state) · [app_config](#app_config) · [audit_events](#audit_events) · [auth_sessions](#auth_sessions) · [backup_artifacts](#backup_artifacts) · [backup_clock](#backup_clock) · [backup_log](#backup_log) · [check_commit_ledger](#check_commit_ledger) · [check_history](#check_history) · [config_state](#config_state) · [file_baselines](#file_baselines) · [foundation_metadata](#foundation_metadata) · [incidents](#incidents) · [jobs](#jobs) · [monitor_dashboard_filters](#monitor_dashboard_filters) · [monitor_dns_history](#monitor_dns_history) · [monitor_domain_favorites](#monitor_domain_favorites) · [monitor_domain_state](#monitor_domain_state) · [monitor_incident_change_markers](#monitor_incident_change_markers) · [monitor_incident_corrective_actions](#monitor_incident_corrective_actions) · [monitor_incident_notes](#monitor_incident_notes) · [monitor_incident_severity_changes](#monitor_incident_severity_changes) · [monitor_incidents](#monitor_incidents) · [monitor_job_attempts](#monitor_job_attempts) · [monitor_latest_results](#monitor_latest_results) · [monitor_lifecycle_events](#monitor_lifecycle_events) · [monitor_maintenance_schedules](#monitor_maintenance_schedules) · [monitor_maintenance_targets](#monitor_maintenance_targets) · [monitor_maintenance_windows](#monitor_maintenance_windows) · [monitor_notification_reads](#monitor_notification_reads) · [monitor_result_changes](#monitor_result_changes) · [monitor_result_revision](#monitor_result_revision) · [monitor_schedules](#monitor_schedules) · [monitor_sla_calendar_versions](#monitor_sla_calendar_versions) · [monitor_sla_target_versions](#monitor_sla_target_versions) · [monitor_ssl_renewals](#monitor_ssl_renewals) · [monitored_domains](#monitored_domains) · [scan_jobs](#scan_jobs) · [scan_results](#scan_results) · [security_batch_views](#security_batch_views) · [security_job_items](#security_job_items) · [security_scans](#security_scans) · [storage_capacity_samples](#storage_capacity_samples) · [users](#users) · [webshield_rate_limits](#webshield_rate_limits) · [webshield_rule_manifest](#webshield_rule_manifest) · [yara_rules](#yara_rules) · [alert_jobs](#alert_jobs) · [check_history_daily](#check_history_daily) · [check_history_hourly](#check_history_hourly) · [monitor_domain_criticality](#monitor_domain_criticality) · [monitor_domain_metadata](#monitor_domain_metadata) · [monitor_domain_profile_settings](#monitor_domain_profile_settings) · [monitor_notifications](#monitor_notifications) · [monitoring_profiles](#monitoring_profiles)

## admin_mfa

Table • Administrator second factors.

```mermaid
erDiagram
    admin_mfa {
        uuid user_id PK, FK
        text seed_envelope
        timestamptz setup_expires_at
        timestamptz enrolled_at
        int8 last_step
    }
```

## admin_mfa_recovery_codes

Table • MFA recovery code digests.

```mermaid
erDiagram
    admin_mfa_recovery_codes {
        uuid user_id PK, FK
        bytea digest PK
    }
```

## agents

Table • Agent identities and key revocations.

```mermaid
erDiagram
    agents {
        uuid id PK
        varchar name
        varchar server_hostname
        varchar server_ip
        varchar api_key_hash
        jsonb watch_dirs
        varchar status
        varchar agent_version
        timestamptz last_heartbeat
        jsonb config
        timestamptz created_at
        timestamptz revoked_at
        int8 key_revision
    }
```

## alert_delivery_attempts

Table • Delivery attempts by lease token.

```mermaid
erDiagram
    alert_delivery_attempts {
        int4 outbox_id PK, FK
        int8 lease_token PK
        timestamptz started_at
        timestamptz finished_at
        text status
        text error_code
    }
```

## alert_delivery_clock

Table • Next permitted delivery time.

```mermaid
erDiagram
    alert_delivery_clock {
        bool singleton PK
        timestamptz next_send_at
    }
```

## alert_outbox

Table • Queued alerts and delivery status.

```mermaid
erDiagram
    alert_outbox {
        bool import_hold
        int4 id PK
        varchar domain
        text payload
        varchar severity
        varchar event_type
        varchar status
        int4 attempts
        timestamptz created_at
        timestamptz sent_at
        uuid event_id
        text event_key
        uuid domain_id
        int8 generation
        uuid source_job_id
        int8 source_seq
        timestamptz next_attempt_at
        uuid lease_owner
        int8 lease_token
        timestamptz lease_until
        text last_error_code
        text terminal_reason
        text sent_provider_id
        uuid alert_job_id FK
        text destination_chat_id
        timestamptz dispatch_started_at
        timestamptz source_observed_at
        uuid reminder_incident_id FK
        uuid transition_incident_id FK
        int4 grouped_into_outbox_id FK
        text channel
        int4 legacy_attempt_count
        date report_month
        bytea report_pdf
        int4 report_generation_attempts
    }
```

## alert_state

Table • Alert state.

```mermaid
erDiagram
    alert_state {
        varchar domain PK
        timestamptz last_alert_at
        varchar last_status
        varchar last_ssl_grade
        int4 last_days_remain
        bool alerted_offline
        int4 consecutive_failures
        bool alerted_ssl_warn
        bool alerted_ssl_crit
        date ssl_warn_last_date
        date ssl_crit_last_date
        date ssl_exp_last_date
        date ssl_digest_last_date
        timestamptz offline_since
        timestamptz last_escalation_at
        int4 last_escalation_step
        timestamptz latency_spike_last_at
        int4 consecutive_anomalies
        timestamptz recovered_at
        int4 status_change_count
        timestamptz flap_window_start
        timestamptz flap_last_alert_at
        bool is_flapping
        timestamptz muted_until
        bool muted_until_resolved
        uuid domain_id
        int8 generation
        int8 last_applied_seq
        int8 alert_revision
        jsonb first_failure_evidence
        timestamptz first_failure_evidence_expires_at
        timestamptzArray flap_transition_times
    }
```

## alerts_webshield

Table • WebShield alerts.

```mermaid
erDiagram
    alerts_webshield {
        uuid id PK
        uuid scan_result_id FK
        varchar level
        text message
        jsonb notified_via
        timestamptz notified_at
        bool acknowledged
        varchar acknowledged_by
        timestamptz acknowledged_at
    }
```

## analytics_storage_state

Table • Analytics storage policy state.

```mermaid
erDiagram
    analytics_storage_state {
        bool singleton PK
        timestamptz raw_removed_before
        int4 raw_retention_days
        int4 summary_retention_days
        int4 compression_after_days
        bool retention_enabled
    }
```

## app_config

Table • Application settings.

```mermaid
erDiagram
    app_config {
        varchar key PK
        text value
    }
```

## audit_events

Table • Action audit trail.

```mermaid
erDiagram
    audit_events {
        int8 id PK
        text actor
        text action
        text object_id
        jsonb details
        timestamptz created_at
    }
```

## auth_sessions

Table • User sessions.

```mermaid
erDiagram
    auth_sessions {
        uuid id PK
        uuid user_id FK
        int8 auth_revision
        timestamptz signed_in_at
        timestamptz expires_at
        timestamptz revoked_at
        timestamptz reauthenticated_at
        text user_agent
        text factor
    }
```

## backup_artifacts

Table • Backup artifacts.

```mermaid
erDiagram
    backup_artifacts {
        text filename PK
        jsonb manifest
        timestamptz created_at
        uuid job_id FK
        text status
    }
```

## backup_clock

Table • Backup schedule state.

```mermaid
erDiagram
    backup_clock {
        bool singleton PK
        timestamptz last_scheduled_at
    }
```

## backup_log

Table • Backup history.

```mermaid
erDiagram
    backup_log {
        int4 id PK
        text filename
        int4 size_bytes
        varchar status
        text error
        timestamptz created_at
    }
```

## check_commit_ledger

Table • Ledger of committed checks.

```mermaid
erDiagram
    check_commit_ledger {
        uuid job_id PK
        int4 history_id
        timestamptz checked_at
        uuid domain_id
        int8 generation
        int8 lease_token
        int8 observation_seq
        timestamptz committed_at
    }
```

## check_history

Table • Time-stamped observations.

```mermaid
erDiagram
    check_history {
        int4 id PK
        varchar domain
        timestamptz checked_at PK
        bool http_online
        int4 http_status_code
        float8 http_latency_ms
        varchar http_version
        varchar http_server
        varchar http_content_type
        int4 http_response_size
        int4 http_redirect_count
        text http_final_url
        text http_note
        text http_error
        bool ssl_valid
        varchar ssl_subject
        varchar ssl_issuer
        varchar ssl_expiry_date
        varchar ssl_issued_date
        int4 ssl_days_remaining
        varchar ssl_tls_version
        varchar ssl_cipher_suite
        varchar ssl_grade
        bool ssl_wildcard
        bool ssl_self_signed
        bool ssl_verified
        text ssl_note
        text ssl_error
        uuid job_id
        uuid domain_id
        int8 generation
        int8 config_revision
        timestamptz completed_at
        float8 total_duration_ms
        text failure_stage
        jsonb evidence
        jsonb result_json
        int8 observation_seq
    }
```

## config_state

Table • Configuration revision.

```mermaid
erDiagram
    config_state {
        bool singleton PK
        int8 revision
    }
```

## file_baselines

Table • File baselines by agent.

```mermaid
erDiagram
    file_baselines {
        uuid id PK
        uuid agent_id FK
        text file_path
        varchar file_hash
        int4 file_size
        timestamptz last_seen_clean
    }
```

## foundation_metadata

Table • Initial system metadata.

```mermaid
erDiagram
    foundation_metadata {
        bool singleton PK
        timestamptz created_at
    }
```

## incidents

Table • Historical incidents.

```mermaid
erDiagram
    incidents {
        int4 id PK
        varchar domain
        timestamptz started_at
        timestamptz resolved_at
        int4 duration_secs
        varchar trigger_reason
        bool resolved
    }
```

## jobs

Table • Shared job queue.

```mermaid
erDiagram
    jobs {
        uuid job_id PK
        uuid parent_job_id FK
        text job_role
        text job_type
        text source_kind
        uuid owner_id
        text owner_name
        text idempotency_key
        text payload_hash
        text domain
        uuid domain_id
        int8 generation
        int8 config_revision
        int4 timeout_seconds
        int4 tls_port
        bool override_pause
        text status
        timestamptz submitted_at
        timestamptz started_at
        timestamptz network_not_after
        timestamptz finished_at
        text error_code
        jsonb result
        int8 schedule_revision
        timestamptz scheduled_for
        uuid lease_owner
        int8 lease_token
        timestamptz lease_until
        int8 observation_seq
        timestamptz observed_at
        int4 claim_count
        int4 recovery_count
        timestamptz not_before
        jsonb alert_payload
        int8 security_auth_revision
        text security_url
        uuid submission_request_id
        bool diagnostic_only
    }
```

## monitor_dashboard_filters

Table • Saved dashboard filters by user.

```mermaid
erDiagram
    monitor_dashboard_filters {
        uuid user_id PK, FK
        text status
        text tag
        uuid domain_id FK
    }
```

## monitor_dns_history

Table • DNS history.

```mermaid
erDiagram
    monitor_dns_history {
        uuid domain_id PK, FK
        int8 generation PK
        int8 observation_seq PK
        timestamptz observed_at
        jsonb addresses
        jsonb previous_addresses
    }
```

## monitor_domain_favorites

Table • Favorite domains by user.

```mermaid
erDiagram
    monitor_domain_favorites {
        uuid user_id PK, FK
        uuid domain_id PK, FK
    }
```

## monitor_domain_state

Table • Domain monitoring state.

```mermaid
erDiagram
    monitor_domain_state {
        uuid domain_id PK, FK
        int8 generation
        int8 last_allocated_seq
        timestamptz last_allocated_observed_at
        int8 last_applied_seq
        uuid active_job_id FK
        int8 lease_fence_counter
        int8 active_lease_token
        uuid active_lease_owner
        timestamptz active_lease_until
        jsonb latest_result
        timestamptz updated_at
        jsonb dns_comparison_state
        jsonb ssl_certificate_state
        jsonb redirect_destination_state
        jsonb title_comparison_state
        jsonb response_size_baseline
        jsonb html_element_state
        jsonb http_header_state
    }
```

## monitor_incident_change_markers

Table • Incident change markers.

```mermaid
erDiagram
    monitor_incident_change_markers {
        int8 id PK
        uuid incident_id FK
        text change_kind
        text version
        text note
        uuid author_user_id
        text author
        timestamptz occurred_at
        timestamptz recorded_at
    }
```

## monitor_incident_corrective_actions

Table • Corrective actions.

```mermaid
erDiagram
    monitor_incident_corrective_actions {
        int8 id PK
        uuid incident_id FK
        uuid author_user_id
        text author
        timestamptz created_at
        text action
        text outcome
    }
```

## monitor_incident_notes

Table • Investigation notes.

```mermaid
erDiagram
    monitor_incident_notes {
        int8 id PK
        uuid incident_id FK
        uuid author_user_id
        text author
        timestamptz created_at
        text body
    }
```

## monitor_incident_severity_changes

Table • Incident severity changes.

```mermaid
erDiagram
    monitor_incident_severity_changes {
        int8 id PK
        uuid incident_id FK
        timestamptz observed_at
        int8 generation
        int8 observation_seq
        text previous_severity
        text severity
        text failure_kind
        text domain_criticality
    }
```

## monitor_incidents

Table • Open and resolved monitoring incidents.

```mermaid
erDiagram
    monitor_incidents {
        uuid incident_id PK
        uuid domain_id FK
        text domain
        int8 opening_generation
        int8 opening_seq
        timestamptz opened_at
        text trigger_reason
        timestamptz resolved_at
        int8 closing_generation
        int8 closing_seq
        bool resolved
        timestamptz created_at
        text severity
        timestamptz first_failed_at
        jsonb first_failure_evidence
        timestamptz first_failure_evidence_expires_at
        int4 recovery_successes
        int8 recovery_generation
        uuid acknowledged_by_user_id
        text acknowledged_by
        timestamptz acknowledged_at
        int8 rca_revision
        text rca_status
        text rca_body
        uuid rca_updated_by_user_id
        text rca_updated_by
        timestamptz rca_updated_at
        text failure_kind
        timestamptz last_reminder_at
        int8 reminder_sequence
        text opening_service_type
        text opening_failure_kind
    }
```

## monitor_job_attempts

Table • Execution attempts by lease.

```mermaid
erDiagram
    monitor_job_attempts {
        uuid job_id PK, FK
        int8 lease_token PK
        int8 observation_seq
        timestamptz claimed_at
        timestamptz network_not_after
        timestamptz ended_at
        text outcome
        text failure_code
    }
```

## monitor_latest_results

Table • Latest results by domain.

```mermaid
erDiagram
    monitor_latest_results {
        uuid domain_id PK, FK
        int8 generation
        int4 history_id
        timestamptz checked_at
        jsonb result_json
        int8 observation_seq
    }
```

## monitor_lifecycle_events

Table • Monitoring lifecycle transitions.

```mermaid
erDiagram
    monitor_lifecycle_events {
        int8 id PK
        uuid domain_id
        int8 generation
        timestamptz effective_at
        int8 schedule_revision
        int8 config_revision
        text action
        bool is_active
        bool in_use
        bool retired
        int4 interval_seconds
        text actor
    }
```

## monitor_maintenance_schedules

Table • Maintenance schedules.

```mermaid
erDiagram
    monitor_maintenance_schedules {
        uuid id PK
        text scope
        text target
        text reason
        bool mute
        bool exclude_sla
        text recurrence
        timestamptz created_at
        text created_by
    }
```

## monitor_maintenance_targets

Table • Scheduled maintenance targets.

```mermaid
erDiagram
    monitor_maintenance_targets {
        uuid schedule_id PK, FK
        uuid domain_id PK, FK
    }
```

## monitor_maintenance_windows

Table • Actual maintenance windows.

```mermaid
erDiagram
    monitor_maintenance_windows {
        int8 id PK
        uuid schedule_id FK
        timestamptz starts_at
        timestamptz ends_at
        jsonb summary
        timestamptz summarized_at
    }
```

## monitor_notification_reads

Table • Notification read receipts by user.

```mermaid
erDiagram
    monitor_notification_reads {
        uuid user_id PK, FK
        int4 notification_id PK, FK
        timestamptz read_at
    }
```

## monitor_result_changes

Table • Result revisions by domain.

```mermaid
erDiagram
    monitor_result_changes {
        varchar domain PK
        int8 revision
    }
```

## monitor_result_revision

Table • Global result revision.

```mermaid
erDiagram
    monitor_result_revision {
        bool singleton PK
        int8 revision
        int8 reset_revision
        int8 min_revision
    }
```

## monitor_schedules

Table • Next scheduled check by domain.

```mermaid
erDiagram
    monitor_schedules {
        uuid domain_id PK, FK
        int8 generation
        int8 schedule_revision
        bool enabled
        timestamptz anchor_at
        int4 interval_seconds
        timestamptz next_due_at
        int8 coalesced_slots_count
        uuid last_completed_job_id
        timestamptz updated_at
    }
```

## monitor_sla_calendar_versions

Table • SLA calendar versions.

```mermaid
erDiagram
    monitor_sla_calendar_versions {
        uuid revision PK
        uuid domain_id FK
        jsonb calendar
        timestamptz effective_from
        uuid author_user_id
    }
```

## monitor_sla_target_versions

Table • SLA target versions.

```mermaid
erDiagram
    monitor_sla_target_versions {
        uuid revision PK
        uuid domain_id FK
        int4 target_ppm
        timestamptz effective_from
        uuid author_user_id
    }
```

## monitor_ssl_renewals

Table • Certificate renewal history.

```mermaid
erDiagram
    monitor_ssl_renewals {
        uuid domain_id PK, FK
        int8 generation PK
        int8 observation_seq PK
        timestamptz observed_at
        text previous_fingerprint
        text fingerprint
        timestamptz previous_not_before
        timestamptz previous_not_after
        timestamptz not_before
        timestamptz not_after
    }
```

## monitored_domains

Table • Domain inventory.

```mermaid
erDiagram
    monitored_domains {
        varchar domain PK
        timestamptz added_at
        varchar tags
        varchar unit_owner
        varchar pic_name
        varchar pic_contact
        text description
        varchar environment
        bool is_public
        bool is_active
        bool in_use
        varchar service_type
        int4 scan_interval_override
        varchar public_label
        uuid domain_id
        int8 generation
        int8 schedule_revision
        timestamptz retired_at
        bool managed
        bool allow_http_fallback
        text health_policy
        int2Array accepted_http_status_codes
        text required_http_keyword
        text forbidden_http_keyword
        text expected_http_title
        text expected_http_final_url
        int4 check_timeout_override
        int4 latency_threshold_ms
        int4 ssl_warn_days_override
        int4 ssl_critical_days_override
        int4 failure_confirmations_override
        text monitoring_profile
        text criticality
        int8 metadata_revision
        jsonb monitoring_endpoints
        int4 min_response_size_bytes
        int4 max_response_size_bytes
        text operational_note
        timestamptz operational_note_updated_at
        text operational_note_updated_by
        jsonb http_title_tracking
        jsonb stable_html_selectors
    }
```

## scan_jobs

Table • Agent scan jobs.

```mermaid
erDiagram
    scan_jobs {
        uuid id PK
        uuid agent_id FK
        varchar job_type
        varchar status
        timestamptz started_at
        timestamptz finished_at
        jsonb summary
        timestamptz created_at
    }
```

## scan_results

Table • Agent scan findings.

```mermaid
erDiagram
    scan_results {
        uuid id PK
        uuid agent_id FK
        text file_path
        varchar file_hash
        int4 file_size
        int4 risk_score
        varchar risk_level
        varchar threat_type
        jsonb yara_matches
        jsonb ast_findings
        float8 entropy_score
        float8 ml_confidence
        jsonb metadata_json
        varchar status
        timestamptz scanned_at
        uuid event_id
        text event_type
        timestamptz observed_at
        text payload_sha256
        text evidence_detail
        int8 rule_version
    }
```

## security_batch_views

Table • Security batch state by owner.

```mermaid
erDiagram
    security_batch_views {
        uuid owner_id PK
        uuid job_id FK
    }
```

## security_job_items

Table • Targets in security jobs.

```mermaid
erDiagram
    security_job_items {
        uuid job_id PK, FK
        text domain PK
        uuid domain_id
        int8 generation
        text status
        jsonb result
    }
```

## security_scans

Table • Domain security scan results.

```mermaid
erDiagram
    security_scans {
        int4 id PK
        varchar domain
        timestamptz scanned_at
        int4 overall_score
        varchar overall_grade
        jsonb result_json
        uuid source_job_id FK
    }
```

## storage_capacity_samples

Table • Daily storage capacity samples.

```mermaid
erDiagram
    storage_capacity_samples {
        text scope PK
        text source_key PK
        date sample_day PK
        timestamptz sampled_at
        int8 sample_bytes
    }
```

## users

Table • Accounts and roles.

```mermaid
erDiagram
    users {
        varchar username PK
        varchar password_hash
        varchar role
        bool is_active
        timestamptz created_at
        timestamptz last_login_at
        uuid user_id
        int8 auth_revision
    }
```

## webshield_rate_limits

Table • Agent request limits.

```mermaid
erDiagram
    webshield_rate_limits {
        uuid agent_id PK, FK
        timestamptz window_at
        int4 requests
    }
```

## webshield_rule_manifest

Table • Rule set version.

```mermaid
erDiagram
    webshield_rule_manifest {
        bool singleton PK
        int8 version
        text sha256
        jsonb rules
    }
```

## yara_rules

Table • YARA detection rules.

```mermaid
erDiagram
    yara_rules {
        uuid id PK
        varchar name
        text content
        varchar category
        bool is_active
        int4 version
        varchar created_by
        timestamptz created_at
        timestamptz updated_at
        text validation_status
    }
```

## alert_jobs

View • Alert job projection.

```mermaid
erDiagram
    alert_jobs {
        uuid id
        uuid owner_id
        text kind
        text status
        jsonb payload
        text idempotency_key
        timestamptz submitted_at
        timestamptz finished_at
        text error_code
        uuid lease_owner
        int8 lease_token
        timestamptz lease_until
    }
```

## check_history_daily

View • Daily aggregates.

```mermaid
erDiagram
    check_history_daily {
        varchar domain
        timestamptz bucket
        int8 total
        int8 online
        int8 offline
        int8 latency_count
        float8 latency_sum
        float8 min_ms
        float8 max_ms
    }
```

## check_history_hourly

View • Hourly aggregates.

```mermaid
erDiagram
    check_history_hourly {
        varchar domain
        timestamptz bucket
        int8 total
        int8 online
        int8 offline
        int8 latency_count
        float8 latency_sum
        float8 min_ms
        float8 max_ms
    }
```

## monitor_domain_criticality

View • Domain criticality.

```mermaid
erDiagram
    monitor_domain_criticality {
        uuid domain_id
        text criticality
        int4 priority_boost_seconds
        text default_incident_severity
    }
```

## monitor_domain_metadata

View • Domain metadata.

```mermaid
erDiagram
    monitor_domain_metadata {
        varchar domain
        timestamptz added_at
        varchar tags
        varchar unit_owner
        varchar pic_name
        varchar pic_contact
        text description
        varchar environment
        bool is_public
        bool is_active
        bool in_use
        varchar service_type
        int4 scan_interval_override
        varchar public_label
        uuid domain_id
        int8 generation
        int8 schedule_revision
        timestamptz retired_at
        bool managed
        bool allow_http_fallback
        text health_policy
        int2Array accepted_http_status_codes
        text required_http_keyword
        text forbidden_http_keyword
        text expected_http_title
        text expected_http_final_url
        int4 check_timeout_override
        int4 latency_threshold_ms
        int4 ssl_warn_days_override
        int4 ssl_critical_days_override
        int4 failure_confirmations_override
        text monitoring_profile
        jsonb effective_monitoring
    }
```

## monitor_domain_profile_settings

View • Domain profile settings.

```mermaid
erDiagram
    monitor_domain_profile_settings {
        uuid domain_id
        int4 scan_interval_override
        int4 check_timeout_override
        int4 latency_threshold_ms
        int4 ssl_warn_days_override
        int4 ssl_critical_days_override
        int4 failure_confirmations_override
    }
```

## monitor_notifications

View • Combined notifications.

```mermaid
erDiagram
    monitor_notifications {
        int4 id
        varchar domain
        varchar severity
        varchar event_type
        timestamptz created_at
        uuid incident_id
    }
```

## monitoring_profiles

View • Monitoring profiles.

```mermaid
erDiagram
    monitoring_profiles {
        text name
        int4 interval_seconds
        int4 timeout_seconds
        int4 latency_ms
        int4 ssl_warn_days
        int4 ssl_critical_days
        int4 failure_confirmations
    }
```
