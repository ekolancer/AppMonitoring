ALTER TABLE alert_outbox ADD COLUMN source_observed_at timestamptz;

UPDATE alert_outbox o
SET source_observed_at=COALESCE(
    (SELECT c.checked_at FROM check_commit_ledger c WHERE c.job_id=o.source_job_id),
    o.created_at
)
WHERE NOT o.import_hold AND o.domain_id IS NOT NULL AND o.source_job_id IS NOT NULL
  AND o.event_type IN ('offline','recovery','latency','flapping');

CREATE INDEX alert_outbox_routine_cooldown
    ON alert_outbox (domain_id,event_type,source_observed_at DESC)
    WHERE source_observed_at IS NOT NULL AND NOT import_hold;
