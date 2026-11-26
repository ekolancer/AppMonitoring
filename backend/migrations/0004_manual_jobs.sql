-- Manual durable admission precedes the full scheduler/lease implementation in phase 5.
ALTER TABLE monitored_domains ADD COLUMN managed BOOLEAN NOT NULL DEFAULT true;
ALTER TABLE monitored_domains ADD COLUMN allow_http_fallback BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE monitored_domains ADD COLUMN health_policy TEXT NOT NULL DEFAULT 'legacy_lt500' CHECK(health_policy IN ('legacy_lt500','healthy_2xx3xx'));
CREATE TABLE jobs (
    job_id UUID PRIMARY KEY,
    parent_job_id UUID REFERENCES jobs(job_id),
    job_role TEXT NOT NULL CHECK(job_role IN ('parent','standalone','child')),
    job_type TEXT NOT NULL CHECK(job_type IN ('monitoring','security','backup','report','alert_digest','alert_test')),
    source_kind TEXT NOT NULL CHECK(source_kind IN ('manual','scheduled')),
    owner_id UUID NOT NULL,
    owner_name TEXT NOT NULL,
    idempotency_key TEXT,
    payload_hash TEXT NOT NULL,
    domain TEXT,
    domain_id UUID,
    generation BIGINT,
    config_revision BIGINT,
    timeout_seconds INTEGER NOT NULL CHECK(timeout_seconds BETWEEN 1 AND 20),
    tls_port INTEGER NOT NULL CHECK(tls_port BETWEEN 1 AND 65535),
    override_pause BOOLEAN NOT NULL DEFAULT false,
    status TEXT CHECK(status IN ('pending','running','completed','failed','cancelled')),
    submitted_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
    started_at TIMESTAMPTZ,
    network_not_after TIMESTAMPTZ,
    finished_at TIMESTAMPTZ,
    error_code TEXT,
    result JSONB,
    CHECK ((job_role='parent' AND status IS NULL AND domain_id IS NULL) OR (job_role<>'parent' AND status IS NOT NULL AND domain_id IS NOT NULL)),
    CHECK ((job_role='child') = (parent_job_id IS NOT NULL)),
    UNIQUE(owner_id,job_type,idempotency_key)
);
CREATE INDEX jobs_pending ON jobs(submitted_at,job_id) WHERE status IN ('pending','running');
CREATE INDEX jobs_parent ON jobs(parent_job_id);
