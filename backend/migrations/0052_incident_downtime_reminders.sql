ALTER TABLE monitor_incidents
    ADD COLUMN last_reminder_at timestamptz,
    ADD COLUMN reminder_sequence bigint NOT NULL DEFAULT 0 CHECK (reminder_sequence >= 0);

ALTER TABLE alert_outbox
    ADD COLUMN reminder_incident_id uuid REFERENCES monitor_incidents(incident_id);

CREATE INDEX alert_outbox_downtime_reminders
    ON alert_outbox (reminder_incident_id,status)
    WHERE reminder_incident_id IS NOT NULL;
