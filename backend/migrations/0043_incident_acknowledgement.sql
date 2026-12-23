ALTER TABLE monitor_incidents
    ADD COLUMN acknowledged_by_user_id uuid,
    ADD COLUMN acknowledged_by text,
    ADD COLUMN acknowledged_at timestamptz,
    ADD CONSTRAINT monitor_incident_acknowledgement_complete CHECK (
        num_nonnulls(acknowledged_by_user_id, acknowledged_by, acknowledged_at) IN (0, 3)
    );
