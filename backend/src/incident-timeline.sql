WITH incident AS (
    SELECT *,
           COALESCE(first_failed_at, opened_at) AS started_at,
           COALESCE((
               SELECT min(h.observation_seq)
               FROM check_history h
               WHERE h.domain_id=i.domain_id AND h.generation=i.opening_generation
                 AND h.checked_at>=i.first_failed_at AND h.checked_at<=i.opened_at
                 AND h.observation_seq<=i.opening_seq AND h.job_id IS NOT NULL
                 AND h.http_online=false
           ), opening_seq) AS first_seq
    FROM monitor_incidents i WHERE incident_id=$1
), observations AS (
    SELECT h.checked_at AS at, 0::integer AS rank, h.id::bigint AS position,
           'observation'::text AS kind,
           jsonb_build_object('online',h.http_online,'status_code',h.http_status_code,
                'generation',h.generation,'observation_seq',h.observation_seq) AS details
    FROM incident i JOIN check_history h ON h.domain_id=i.domain_id AND h.domain=i.domain
    WHERE h.job_id IS NOT NULL AND h.observation_seq IS NOT NULL
      AND h.checked_at>=i.started_at AND h.checked_at<=COALESCE(i.resolved_at,'infinity')
      AND (h.generation,h.observation_seq)>=(i.opening_generation,i.first_seq)
      AND (NOT i.resolved OR i.closing_seq IS NULL
           OR (h.generation,h.observation_seq)<=(i.closing_generation,i.closing_seq))
      AND ($2::timestamptz IS NULL OR (h.checked_at,0,h.id::bigint)>($2,$3,$4))
    ORDER BY h.checked_at,h.id LIMIT $5
), alerts AS (
    SELECT a.created_at AS at, 4::integer AS rank, a.id::bigint AS position,
           'alert'::text AS kind,
           jsonb_build_object(
               'type',a.event_type,
               'status',CASE WHEN a.status IN ('pending','sending','sent','failed','cancelled','grouped') THEN a.status END,
               'generation',a.generation,'observation_seq',a.source_seq) AS details
    FROM incident i JOIN alert_outbox a ON a.domain_id=i.domain_id
    WHERE (a.reminder_incident_id=i.incident_id OR (
        a.source_seq IS NOT NULL AND a.source_job_id IS NOT NULL
        AND a.event_type IN ('offline','recovery','latency','flapping')
        AND (a.generation,a.source_seq)>=(i.opening_generation,i.first_seq)
        AND (NOT i.resolved OR (
            (i.closing_seq IS NOT NULL AND (a.generation,a.source_seq)<=(i.closing_generation,i.closing_seq))
            OR (i.closing_seq IS NULL AND a.created_at<=i.resolved_at)
        ))
    ))
      AND ($2::timestamptz IS NULL OR (a.created_at,4,a.id::bigint)>($2,$3,$4))
    ORDER BY a.created_at,a.id LIMIT $5
), notes AS (
    SELECT created_at AS at, 5::integer AS rank, id AS position, 'note'::text AS kind,
           jsonb_build_object('author',author,'author_user_id',author_user_id,'body',body) AS details
    FROM monitor_incident_notes WHERE incident_id=$1
      AND ($2::timestamptz IS NULL OR (created_at,5,id)>($2,$3,$4))
    ORDER BY created_at,id LIMIT $5
), severity_changes AS (
    SELECT observed_at AS at, 6::integer AS rank, id AS position, 'severity_changed'::text AS kind,
           jsonb_build_object('previous_severity',previous_severity,'severity',severity,
               'failure_kind',failure_kind,'domain_criticality',domain_criticality,
               'generation',generation,'observation_seq',observation_seq) AS details
    FROM monitor_incident_severity_changes WHERE incident_id=$1
      AND ($2::timestamptz IS NULL OR (observed_at,6,id)>($2,$3,$4))
    ORDER BY observed_at,id LIMIT $5
), corrective_actions AS (
    SELECT created_at AS at, 7::integer AS rank, id AS position, 'corrective_action'::text AS kind,
           jsonb_build_object('author',author,'author_user_id',author_user_id,'action',action,'outcome',outcome) AS details
    FROM monitor_incident_corrective_actions WHERE incident_id=$1
      AND ($2::timestamptz IS NULL OR (created_at,7,id)>($2,$3,$4))
    ORDER BY created_at,id LIMIT $5
), change_markers AS (
    SELECT occurred_at AS at, 8::integer AS rank, id AS position, 'change_marker'::text AS kind,
           jsonb_build_object('marker_id',id::text,'change_kind',change_kind,'version',version,'note',note,
                'author',author,'author_user_id',author_user_id,'recorded_at',recorded_at) AS details
    FROM monitor_incident_change_markers WHERE incident_id=$1
      AND ($2::timestamptz IS NULL OR (occurred_at,8,id)>($2,$3,$4))
    ORDER BY occurred_at,id LIMIT $5
), milestones AS (
    SELECT opened_at AS at, 1 AS rank, 0::bigint AS position, 'confirmed' AS kind,
           jsonb_build_object('generation',opening_generation,'observation_seq',opening_seq) AS details
    FROM incident
    UNION ALL
    SELECT acknowledged_at, 2, 0::bigint, 'acknowledged',
           jsonb_build_object('actor',acknowledged_by)
    FROM incident WHERE acknowledged_at IS NOT NULL
    UNION ALL
    SELECT resolved_at, 3, 0::bigint, 'recovered',
           jsonb_build_object('generation',closing_generation,'observation_seq',closing_seq)
    FROM incident WHERE resolved AND resolved_at IS NOT NULL
)
SELECT at,rank,position,kind,details
FROM (
    SELECT * FROM observations
    UNION ALL SELECT * FROM alerts
    UNION ALL SELECT * FROM notes
    UNION ALL SELECT * FROM severity_changes
    UNION ALL SELECT * FROM corrective_actions
    UNION ALL SELECT * FROM change_markers
    UNION ALL SELECT * FROM milestones
) events
WHERE $2::timestamptz IS NULL OR (at,rank,position)>($2,$3,$4)
ORDER BY at,rank,position LIMIT $5
