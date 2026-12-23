ALTER TABLE alert_state
    ADD COLUMN flap_transition_times timestamptz[] NOT NULL DEFAULT '{}'
    CHECK (cardinality(flap_transition_times) <= 10000);
