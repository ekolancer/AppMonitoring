CREATE TABLE monitor_dns_history (
    domain_id UUID NOT NULL REFERENCES monitored_domains(domain_id),
    generation BIGINT NOT NULL,
    observation_seq BIGINT NOT NULL,
    observed_at TIMESTAMPTZ NOT NULL,
    addresses JSONB NOT NULL,
    previous_addresses JSONB,
    PRIMARY KEY (domain_id, generation, observation_seq)
);
