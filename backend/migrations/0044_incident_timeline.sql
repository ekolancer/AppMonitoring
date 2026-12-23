CREATE INDEX alert_outbox_incident_source ON alert_outbox (domain_id, generation, source_seq)
    WHERE source_seq IS NOT NULL AND source_job_id IS NOT NULL;
