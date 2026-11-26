-- Additive to the legacy columns so old snapshots retain their original representation.
ALTER TABLE check_history
    ADD COLUMN job_id UUID,
    ADD COLUMN domain_id UUID,
    ADD COLUMN generation BIGINT,
    ADD COLUMN config_revision BIGINT,
    ADD COLUMN completed_at TIMESTAMPTZ,
    ADD COLUMN total_duration_ms DOUBLE PRECISION,
    ADD COLUMN failure_stage TEXT,
    ADD COLUMN evidence JSONB,
    ADD COLUMN result_json JSONB;
CREATE INDEX history_domain_identity_time ON check_history(domain_id,generation,checked_at DESC,id DESC);
CREATE TABLE monitor_latest_results (
    domain_id UUID PRIMARY KEY REFERENCES monitored_domains(domain_id),
    generation BIGINT NOT NULL,
    history_id INTEGER NOT NULL,
    checked_at TIMESTAMPTZ NOT NULL,
    result_json JSONB NOT NULL
);
-- No FK to a single history ID: Timescale partitioning needs the timestamp too,
-- and raw retention must not remove a durable latest summary.

CREATE TABLE check_commit_ledger (
    job_id UUID PRIMARY KEY,
    history_id INTEGER NOT NULL,
    checked_at TIMESTAMPTZ NOT NULL
);
CREATE INDEX history_job ON check_history(job_id) WHERE job_id IS NOT NULL;
