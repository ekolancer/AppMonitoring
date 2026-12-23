ALTER TABLE alert_state
    ADD COLUMN first_failure_evidence jsonb,
    ADD COLUMN first_failure_evidence_expires_at timestamptz;

ALTER TABLE monitor_incidents
    ADD COLUMN first_failed_at timestamptz,
    ADD COLUMN first_failure_evidence jsonb,
    ADD COLUMN first_failure_evidence_expires_at timestamptz;

CREATE INDEX alert_state_evidence_expiry ON alert_state (first_failure_evidence_expires_at)
    WHERE first_failure_evidence IS NOT NULL;

CREATE INDEX monitor_incidents_evidence_expiry ON monitor_incidents (first_failure_evidence_expires_at)
    WHERE first_failure_evidence IS NOT NULL;
