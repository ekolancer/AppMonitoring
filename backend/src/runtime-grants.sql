GRANT USAGE ON SCHEMA public TO appmon_runtime;
GRANT SELECT ON ALL TABLES IN SCHEMA public TO appmon_runtime;
GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA public TO appmon_runtime;
GRANT INSERT ON audit_events, alert_delivery_attempts, alert_jobs, alert_outbox, alert_state, alerts_webshield, agents,
    admin_mfa, admin_mfa_recovery_codes, app_config, auth_sessions, backup_artifacts,
    check_commit_ledger, check_history, incidents, jobs, monitor_dns_history, monitor_domain_state, monitor_incidents, monitor_incident_notes, monitor_incident_corrective_actions, monitor_incident_change_markers, monitor_sla_target_versions, monitor_sla_calendar_versions, monitor_maintenance_schedules, monitor_maintenance_targets, monitor_maintenance_windows, monitor_incident_severity_changes, monitor_domain_favorites, monitor_notification_reads,
    monitor_job_attempts, monitor_latest_results, monitor_lifecycle_events, monitor_result_changes, monitor_schedules, monitor_ssl_renewals,
    monitored_domains, scan_results, security_batch_views, security_job_items, security_scans,
    storage_capacity_samples, users, webshield_rate_limits, yara_rules TO appmon_runtime;
GRANT UPDATE (summary,summarized_at) ON monitor_maintenance_windows TO appmon_runtime;
GRANT INSERT, UPDATE (status, tag, domain_id) ON monitor_dashboard_filters TO appmon_runtime;
GRANT UPDATE (read_at) ON monitor_notification_reads TO appmon_runtime;
GRANT UPDATE ON admin_mfa, agents, alert_delivery_attempts, alert_delivery_clock, alert_jobs, alert_outbox, alert_state,
    app_config, auth_sessions, backup_artifacts, backup_clock, check_history, config_state, jobs,
    monitor_domain_state, monitor_incidents, monitor_job_attempts, monitor_latest_results,
    monitor_result_changes, monitor_result_revision, monitor_schedules, monitored_domains, scan_results, security_batch_views, security_job_items,
    security_scans, storage_capacity_samples, users, webshield_rate_limits, webshield_rule_manifest, yara_rules TO appmon_runtime;
GRANT UPDATE (acknowledged, acknowledged_by, acknowledged_at) ON alerts_webshield TO appmon_runtime;
GRANT DELETE ON monitor_domain_favorites, monitor_notification_reads, admin_mfa, admin_mfa_recovery_codes, app_config, auth_sessions, backup_artifacts,
    check_history, jobs, monitor_result_changes, security_batch_views, storage_capacity_samples, users, yara_rules TO appmon_runtime;
-- The two Timescale views require an owner for CALL refresh_continuous_aggregate.
-- CREATE is transactional and is removed before the runtime login can use it.
GRANT CREATE ON SCHEMA public, _timescaledb_internal TO appmon_runtime;
ALTER MATERIALIZED VIEW public.check_history_hourly OWNER TO appmon_runtime;
ALTER MATERIALIZED VIEW public.check_history_daily OWNER TO appmon_runtime;
REVOKE CREATE ON SCHEMA public, _timescaledb_internal FROM appmon_runtime;
