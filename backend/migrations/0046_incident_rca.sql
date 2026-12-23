ALTER TABLE monitor_incidents
    ADD COLUMN rca_revision bigint NOT NULL DEFAULT 0 CHECK (rca_revision >= 0),
    ADD COLUMN rca_status text CHECK (rca_status IN ('suspected', 'verified')),
    ADD COLUMN rca_body text CHECK (octet_length(rca_body) BETWEEN 1 AND 4000),
    ADD COLUMN rca_updated_by_user_id uuid,
    ADD COLUMN rca_updated_by text,
    ADD COLUMN rca_updated_at timestamptz,
    ADD CONSTRAINT monitor_incident_rca_complete CHECK (
        num_nonnulls(rca_status, rca_body, rca_updated_by_user_id, rca_updated_by, rca_updated_at) IN (0, 5)
    );
