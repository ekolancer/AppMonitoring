CREATE TABLE monitor_incident_change_markers (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    incident_id uuid NOT NULL REFERENCES monitor_incidents(incident_id),
    change_kind text NOT NULL CHECK (change_kind IN ('deployment','rollback','configuration')),
    version text NOT NULL CHECK (octet_length(version) BETWEEN 1 AND 128),
    note text NOT NULL CHECK (octet_length(note) BETWEEN 1 AND 4000),
    author_user_id uuid NOT NULL,
    author text NOT NULL,
    occurred_at timestamptz NOT NULL,
    recorded_at timestamptz NOT NULL,
    CHECK (occurred_at <= recorded_at)
);

CREATE INDEX monitor_incident_change_markers_timeline
    ON monitor_incident_change_markers (incident_id, occurred_at, id);
