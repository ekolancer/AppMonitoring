CREATE TABLE monitor_sla_target_versions (
    revision uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    domain_id uuid NOT NULL REFERENCES monitored_domains(domain_id),
    target_ppm integer NOT NULL CHECK (target_ppm BETWEEN 1 AND 1000000),
    effective_from timestamptz NOT NULL,
    author_user_id uuid NOT NULL,
    UNIQUE (domain_id, effective_from)
);
