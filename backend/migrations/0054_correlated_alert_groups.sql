ALTER TABLE alert_outbox
    ADD COLUMN transition_incident_id uuid REFERENCES monitor_incidents(incident_id),
    ADD COLUMN grouped_into_outbox_id integer REFERENCES alert_outbox(id);

CREATE INDEX alert_outbox_offline_group_candidates
    ON alert_outbox (source_observed_at,id)
    WHERE event_type='offline' AND status='pending' AND transition_incident_id IS NOT NULL;

CREATE INDEX alert_outbox_group_members ON alert_outbox (grouped_into_outbox_id)
    WHERE grouped_into_outbox_id IS NOT NULL;
