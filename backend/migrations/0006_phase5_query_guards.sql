-- Bound the rolling anomaly window without scanning all historical samples.
CREATE INDEX check_history_latency_window
    ON check_history(domain_id,generation,observation_seq DESC)
    WHERE http_online=true AND http_latency_ms IS NOT NULL;
-- A scheduled slot has one durable identity, including terminal rows.
CREATE UNIQUE INDEX jobs_scheduled_slot
    ON jobs(domain_id,generation,schedule_revision,scheduled_for)
    WHERE source_kind='scheduled' AND scheduled_for IS NOT NULL;
