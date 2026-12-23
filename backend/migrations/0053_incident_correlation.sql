ALTER TABLE monitor_incidents ADD COLUMN opening_service_type text;

CREATE INDEX monitor_incidents_failure_time
    ON monitor_incidents ((COALESCE(first_failed_at,opened_at)),incident_id);
