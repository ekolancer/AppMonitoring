CREATE FUNCTION monitor_profile_overrides(
    profile_name TEXT,
    domain_interval INTEGER,
    domain_timeout INTEGER,
    domain_latency INTEGER,
    domain_ssl_warn INTEGER,
    domain_ssl_critical INTEGER,
    domain_confirmations INTEGER
) RETURNS TABLE(
    scan_interval_override INTEGER,
    check_timeout_override INTEGER,
    latency_threshold_ms INTEGER,
    ssl_warn_days_override INTEGER,
    ssl_critical_days_override INTEGER,
    failure_confirmations_override INTEGER
)
LANGUAGE sql STABLE AS $$
    SELECT COALESCE(domain_interval,p.interval_seconds),
           COALESCE(domain_timeout,p.timeout_seconds),
           COALESCE(domain_latency,p.latency_ms),
           COALESCE(domain_ssl_warn,CASE WHEN p.ssl_warn_days IS NOT NULL
               THEN GREATEST(p.ssl_warn_days,domain_ssl_critical) END),
           COALESCE(domain_ssl_critical,p.ssl_critical_days),
           COALESCE(domain_confirmations,p.failure_confirmations)
    FROM monitoring_profiles p WHERE p.name=profile_name
$$;

CREATE OR REPLACE VIEW monitor_domain_profile_settings AS
SELECT d.domain_id,p.*
FROM monitored_domains d
CROSS JOIN LATERAL monitor_profile_overrides(
    d.monitoring_profile,d.scan_interval_override,d.check_timeout_override,d.latency_threshold_ms,
    d.ssl_warn_days_override,d.ssl_critical_days_override,d.failure_confirmations_override
) p;
