CREATE TABLE monitor_sla_calendar_versions (
    revision uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    domain_id uuid NOT NULL REFERENCES monitored_domains(domain_id),
    calendar jsonb NOT NULL CHECK (jsonb_typeof(calendar) IN ('object', 'null')),
    effective_from timestamptz NOT NULL,
    author_user_id uuid NOT NULL,
    UNIQUE (domain_id, effective_from)
);
