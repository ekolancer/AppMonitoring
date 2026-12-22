ALTER TABLE monitored_domains ADD COLUMN criticality TEXT
    CHECK (criticality IN ('critical', 'high', 'normal', 'low'));

ALTER TABLE monitor_incidents ADD COLUMN severity TEXT NOT NULL DEFAULT 'critical'
    CHECK (severity IN ('critical', 'high', 'medium', 'low'));

CREATE VIEW monitor_domain_criticality AS
SELECT domain_id, criticality,
       CASE
           WHEN criticality = 'critical' THEN 5
           WHEN criticality = 'high' THEN 3
           WHEN criticality = 'normal' THEN 0
           WHEN criticality = 'low' THEN -3
           WHEN 'monitor-critical' = ANY(regexp_split_to_array(
               btrim(lower(COALESCE(tags,''))), '[[:space:]]*,[[:space:]]*')) THEN 5
           ELSE 0
       END AS priority_boost_seconds,
       CASE criticality
           WHEN 'high' THEN 'high'
           WHEN 'normal' THEN 'medium'
           WHEN 'low' THEN 'low'
           ELSE 'critical'
       END AS default_incident_severity
FROM monitored_domains;
