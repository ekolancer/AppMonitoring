CREATE TABLE monitor_incident_notes (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    incident_id uuid NOT NULL REFERENCES monitor_incidents(incident_id),
    author_user_id uuid NOT NULL,
    author text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    body text NOT NULL CHECK (octet_length(body) BETWEEN 1 AND 4000)
);

CREATE INDEX monitor_incident_notes_timeline ON monitor_incident_notes (incident_id, created_at, id);
