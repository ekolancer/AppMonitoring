CREATE TABLE monitor_maintenance_schedules (
    id uuid PRIMARY KEY,
    scope text NOT NULL CHECK (scope IN ('domain','environment','service_type')),
    target text NOT NULL,
    reason text NOT NULL CHECK (octet_length(reason) BETWEEN 1 AND 1000),
    mute boolean NOT NULL,
    exclude_sla boolean NOT NULL,
    recurrence text NOT NULL CHECK (recurrence IN ('once','daily','weekly')),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    created_by text NOT NULL
);

CREATE TABLE monitor_maintenance_targets (
    schedule_id uuid NOT NULL REFERENCES monitor_maintenance_schedules(id),
    domain_id uuid NOT NULL REFERENCES monitored_domains(domain_id),
    PRIMARY KEY (schedule_id,domain_id)
);
CREATE INDEX monitor_maintenance_domain ON monitor_maintenance_targets(domain_id,schedule_id);

CREATE TABLE monitor_maintenance_windows (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    schedule_id uuid NOT NULL REFERENCES monitor_maintenance_schedules(id),
    starts_at timestamptz NOT NULL,
    ends_at timestamptz NOT NULL,
    summary jsonb,
    summarized_at timestamptz,
    CHECK (starts_at<ends_at),
    UNIQUE (schedule_id,starts_at)
);
CREATE INDEX monitor_maintenance_summary_due ON monitor_maintenance_windows(ends_at,id) WHERE summary IS NULL;

CREATE FUNCTION maintenance_mutes(did uuid, at_time timestamptz) RETURNS boolean
LANGUAGE sql STABLE AS $$
    SELECT EXISTS (
        SELECT 1 FROM monitor_maintenance_targets t
        JOIN monitor_maintenance_schedules s ON s.id=t.schedule_id
        JOIN monitor_maintenance_windows w ON w.schedule_id=t.schedule_id
        WHERE t.domain_id=did AND s.mute AND w.starts_at<=at_time AND at_time<w.ends_at
    )
$$;
