UPDATE alert_outbox o
SET transition_incident_id=i.incident_id
FROM monitor_incidents i
WHERE o.transition_incident_id IS NULL AND NOT o.import_hold
  AND o.domain_id=i.domain_id AND (
      (o.event_type='offline' AND (o.generation,o.source_seq)=(i.opening_generation,i.opening_seq))
      OR (o.event_type='recovery' AND (o.generation,o.source_seq)=(i.closing_generation,i.closing_seq))
  );

CREATE VIEW monitor_notifications AS
SELECT id,domain,severity,event_type,created_at,
       COALESCE(transition_incident_id,reminder_incident_id) AS incident_id
FROM alert_outbox
WHERE NOT import_hold AND grouped_into_outbox_id IS NULL AND alert_job_id IS NULL
  AND event_type IN ('offline','recovery','latency','flapping','downtime_reminder','ssl_digest');

CREATE TABLE monitor_notification_reads (
    user_id uuid NOT NULL REFERENCES users(user_id) ON DELETE CASCADE,
    notification_id integer NOT NULL REFERENCES alert_outbox(id) ON DELETE CASCADE,
    read_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (user_id,notification_id)
);

CREATE INDEX monitor_notifications_time ON alert_outbox (created_at DESC,id DESC)
    WHERE NOT import_hold AND grouped_into_outbox_id IS NULL AND alert_job_id IS NULL
      AND event_type IN ('offline','recovery','latency','flapping','downtime_reminder','ssl_digest');
