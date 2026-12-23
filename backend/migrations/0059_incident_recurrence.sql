ALTER TABLE monitor_incidents ADD COLUMN opening_failure_kind text;

-- For existing incidents only the last recorded failure classification is available.
UPDATE monitor_incidents SET opening_failure_kind = failure_kind WHERE failure_kind IS NOT NULL;

CREATE INDEX monitor_incidents_recurrence
    ON monitor_incidents (domain_id, opening_failure_kind, opened_at DESC, incident_id DESC)
    WHERE resolved AND opening_failure_kind IS NOT NULL;
