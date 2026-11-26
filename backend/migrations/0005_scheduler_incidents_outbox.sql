-- Durable monitoring schedule, domain ownership and alert transition state.
ALTER TABLE jobs
    ADD COLUMN schedule_revision BIGINT,
    ADD COLUMN scheduled_for TIMESTAMPTZ,
    ADD COLUMN lease_owner UUID,
    ADD COLUMN lease_token BIGINT,
    ADD COLUMN lease_until TIMESTAMPTZ,
    ADD COLUMN observation_seq BIGINT,
    ADD COLUMN observed_at TIMESTAMPTZ,
    ADD COLUMN claim_count INTEGER NOT NULL DEFAULT 0,
    ADD COLUMN recovery_count INTEGER NOT NULL DEFAULT 0,
    ADD COLUMN not_before TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp();
ALTER TABLE check_history ADD COLUMN observation_seq BIGINT;
ALTER TABLE monitor_latest_results ADD COLUMN observation_seq BIGINT NOT NULL DEFAULT 0;
ALTER TABLE check_commit_ledger
    ADD COLUMN domain_id UUID,
    ADD COLUMN generation BIGINT,
    ADD COLUMN lease_token BIGINT,
    ADD COLUMN observation_seq BIGINT,
    ADD COLUMN committed_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp();
CREATE INDEX jobs_reclaim ON jobs(lease_until) WHERE status='running';
CREATE INDEX jobs_ready ON jobs(not_before,submitted_at) WHERE status='pending';

CREATE TABLE monitor_domain_state (
    domain_id UUID PRIMARY KEY REFERENCES monitored_domains(domain_id),
    generation BIGINT NOT NULL CHECK(generation>0),
    last_allocated_seq BIGINT NOT NULL DEFAULT 0,
    last_allocated_observed_at TIMESTAMPTZ,
    last_applied_seq BIGINT NOT NULL DEFAULT 0,
    active_job_id UUID REFERENCES jobs(job_id),
    lease_fence_counter BIGINT NOT NULL DEFAULT 0,
    active_lease_token BIGINT,
    active_lease_owner UUID,
    active_lease_until TIMESTAMPTZ,
    latest_result JSONB,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp()
);
CREATE TABLE monitor_schedules (
    domain_id UUID PRIMARY KEY REFERENCES monitored_domains(domain_id),
    generation BIGINT NOT NULL,
    schedule_revision BIGINT NOT NULL,
    enabled BOOLEAN NOT NULL,
    anchor_at TIMESTAMPTZ NOT NULL,
    interval_seconds INTEGER NOT NULL CHECK(interval_seconds BETWEEN 60 AND 86400),
    next_due_at TIMESTAMPTZ NOT NULL,
    coalesced_slots_count BIGINT NOT NULL DEFAULT 0,
    last_completed_job_id UUID,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX monitor_schedules_due ON monitor_schedules(next_due_at,domain_id) WHERE enabled;
INSERT INTO monitor_domain_state(domain_id,generation)
SELECT domain_id,generation FROM monitored_domains ON CONFLICT DO NOTHING;
INSERT INTO monitor_schedules(domain_id,generation,schedule_revision,enabled,anchor_at,interval_seconds,next_due_at)
SELECT d.domain_id,d.generation,d.schedule_revision,
       d.is_active AND d.in_use AND d.retired_at IS NULL,
       clock_timestamp(),COALESCE(d.scan_interval_override,(SELECT (value::jsonb)::integer FROM app_config WHERE key='scheduler_interval'),60),
       clock_timestamp()
FROM monitored_domains d ON CONFLICT DO NOTHING;

CREATE TABLE monitor_job_attempts (
    job_id UUID NOT NULL REFERENCES jobs(job_id),
    lease_token BIGINT NOT NULL,
    observation_seq BIGINT NOT NULL,
    claimed_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
    network_not_after TIMESTAMPTZ NOT NULL,
    ended_at TIMESTAMPTZ,
    outcome TEXT,
    failure_code TEXT,
    PRIMARY KEY(job_id,lease_token)
);

CREATE TABLE monitor_incidents (
    incident_id UUID PRIMARY KEY,
    domain_id UUID NOT NULL REFERENCES monitored_domains(domain_id),
    domain TEXT NOT NULL,
    opening_generation BIGINT NOT NULL,
    opening_seq BIGINT NOT NULL,
    opened_at TIMESTAMPTZ NOT NULL,
    trigger_reason TEXT NOT NULL,
    resolved_at TIMESTAMPTZ,
    closing_generation BIGINT,
    closing_seq BIGINT,
    resolved BOOLEAN NOT NULL DEFAULT false,
    created_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp()
);
CREATE UNIQUE INDEX monitor_one_open_incident ON monitor_incidents(domain_id) WHERE NOT resolved;
CREATE INDEX monitor_incidents_domain_time ON monitor_incidents(domain_id,opened_at DESC);

ALTER TABLE alert_state
    ADD COLUMN domain_id UUID,
    ADD COLUMN generation BIGINT NOT NULL DEFAULT 1,
    ADD COLUMN last_applied_seq BIGINT NOT NULL DEFAULT 0,
    ADD COLUMN alert_revision BIGINT NOT NULL DEFAULT 1;
UPDATE alert_state a SET domain_id=d.domain_id,generation=d.generation
FROM monitored_domains d WHERE d.domain=a.domain;
ALTER TABLE alert_outbox
    ADD COLUMN event_id UUID,
    ADD COLUMN event_key TEXT,
    ADD COLUMN domain_id UUID,
    ADD COLUMN generation BIGINT,
    ADD COLUMN source_job_id UUID,
    ADD COLUMN source_seq BIGINT,
    ADD COLUMN next_attempt_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
    ADD COLUMN lease_owner UUID,
    ADD COLUMN lease_token BIGINT NOT NULL DEFAULT 0,
    ADD COLUMN lease_until TIMESTAMPTZ,
    ADD COLUMN last_error_code TEXT,
    ADD COLUMN terminal_reason TEXT,
    ADD COLUMN sent_provider_id TEXT;
CREATE UNIQUE INDEX alert_outbox_event_key ON alert_outbox(event_key) WHERE event_key IS NOT NULL;
CREATE INDEX alert_outbox_ready ON alert_outbox(next_attempt_at,id) WHERE status='pending' AND import_hold=false;
UPDATE alert_state a SET last_applied_seq=s.last_applied_seq
FROM monitor_domain_state s WHERE s.domain_id=a.domain_id;
