CREATE TABLE monitor_ssl_renewals (
    domain_id UUID NOT NULL REFERENCES monitored_domains(domain_id),
    generation BIGINT NOT NULL,
    observation_seq BIGINT NOT NULL,
    observed_at TIMESTAMPTZ NOT NULL,
    previous_fingerprint TEXT NOT NULL,
    fingerprint TEXT NOT NULL,
    previous_not_before TIMESTAMPTZ NOT NULL,
    previous_not_after TIMESTAMPTZ NOT NULL,
    not_before TIMESTAMPTZ NOT NULL,
    not_after TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (domain_id, generation, observation_seq),
    UNIQUE (domain_id, generation, fingerprint)
);
