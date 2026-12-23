CREATE TABLE monitor_incident_corrective_actions (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    incident_id uuid NOT NULL REFERENCES monitor_incidents(incident_id),
    author_user_id uuid NOT NULL,
    author text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    action text NOT NULL CHECK (octet_length(action) BETWEEN 1 AND 4000),
    outcome text NOT NULL CHECK (octet_length(outcome) BETWEEN 1 AND 4000)
);

CREATE INDEX monitor_incident_corrective_actions_timeline
    ON monitor_incident_corrective_actions (incident_id,created_at,id);
