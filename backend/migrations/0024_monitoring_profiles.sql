ALTER TABLE monitored_domains ADD COLUMN monitoring_profile TEXT NOT NULL DEFAULT 'standard'
    CHECK (monitoring_profile IN ('standard', 'critical', 'api', 'slow_response', 'low_priority', 'custom'));

-- NULL inherits the existing defaults (including adaptive latency detection).
CREATE VIEW monitoring_profiles AS
SELECT * FROM (VALUES
    ('standard', NULL::integer, NULL::integer, NULL::integer, NULL::integer, NULL::integer, NULL::integer),
    ('critical', 60, 5, 500, 45, 14, 1),
    ('api', 60, 5, 800, 30, 7, 2),
    ('slow_response', 120, 20, 3000, 30, 7, 3),
    ('low_priority', 300, 10, 2000, 14, 3, 3),
    ('custom', NULL, NULL, NULL, NULL, NULL, NULL)
) AS p(name, interval_seconds, timeout_seconds, latency_ms, ssl_warn_days, ssl_critical_days, failure_confirmations);

CREATE VIEW monitor_domain_profile_settings AS
SELECT d.domain_id,
       COALESCE(d.scan_interval_override,p.interval_seconds) AS scan_interval_override,
       COALESCE(d.check_timeout_override,p.timeout_seconds) AS check_timeout_override,
       COALESCE(d.latency_threshold_ms,p.latency_ms) AS latency_threshold_ms,
       COALESCE(d.ssl_warn_days_override,CASE WHEN p.ssl_warn_days IS NOT NULL
           THEN GREATEST(p.ssl_warn_days,d.ssl_critical_days_override) END) AS ssl_warn_days_override,
       COALESCE(d.ssl_critical_days_override,p.ssl_critical_days) AS ssl_critical_days_override,
       COALESCE(d.failure_confirmations_override,p.failure_confirmations) AS failure_confirmations_override
FROM monitored_domains d JOIN monitoring_profiles p ON p.name=d.monitoring_profile;

CREATE VIEW monitor_domain_metadata AS
SELECT d.*, jsonb_build_object(
    'interval_seconds', COALESCE(p.scan_interval_override,g.interval_seconds,60),
    'timeout_seconds', COALESCE(p.check_timeout_override,20),
    'latency_threshold_ms',p.latency_threshold_ms,
    'ssl_warn_days',ssl.warning,
    'ssl_critical_days',LEAST(ssl.warning,COALESCE(p.ssl_critical_days_override,g.critical,7)),
    'failure_confirmations',COALESCE(p.failure_confirmations_override,g.confirmations,1)
) AS effective_monitoring
FROM monitored_domains d JOIN monitor_domain_profile_settings p USING(domain_id)
CROSS JOIN (
    SELECT max((value::jsonb)::integer) FILTER (WHERE key='scheduler_interval') AS interval_seconds,
           max((value::jsonb)::integer) FILTER (WHERE key='ssl_warn_days') AS warning,
           max((value::jsonb)::integer) FILTER (WHERE key='ssl_critical_days') AS critical,
           max((value::jsonb)::integer) FILTER (WHERE key='alert_failure_threshold') AS confirmations
    FROM app_config WHERE key IN ('scheduler_interval','ssl_warn_days','ssl_critical_days','alert_failure_threshold')
) g
CROSS JOIN LATERAL (
    SELECT COALESCE(p.ssl_warn_days_override,GREATEST(COALESCE(g.warning,30),p.ssl_critical_days_override)) AS warning
) ssl;
