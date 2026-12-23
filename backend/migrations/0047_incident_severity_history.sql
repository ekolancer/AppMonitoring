ALTER TABLE monitor_incidents ADD COLUMN failure_kind text;

CREATE TABLE monitor_incident_severity_changes (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    incident_id uuid NOT NULL REFERENCES monitor_incidents(incident_id),
    observed_at timestamptz NOT NULL,
    generation bigint NOT NULL,
    observation_seq bigint NOT NULL,
    previous_severity text NOT NULL CHECK (previous_severity IN ('critical','high','medium','low')),
    severity text NOT NULL CHECK (severity IN ('critical','high','medium','low')),
    failure_kind text NOT NULL,
    domain_criticality text CHECK (domain_criticality IN ('critical','high','normal','low')),
    CHECK (previous_severity <> severity),
    UNIQUE (incident_id, generation, observation_seq)
);

CREATE INDEX monitor_incident_severity_changes_timeline
    ON monitor_incident_severity_changes (incident_id, observed_at, id);
