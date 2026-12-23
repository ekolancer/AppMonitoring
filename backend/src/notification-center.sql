WITH filtered AS (
    SELECT n.id,n.domain,n.severity,n.event_type,n.created_at,r.read_at,associated.incident_status,associated.incidents
    FROM monitor_notifications n
    LEFT JOIN monitor_notification_reads r ON r.notification_id=n.id AND r.user_id=$1
    LEFT JOIN LATERAL (
        SELECT CASE WHEN bool_or(NOT i.resolved) THEN 'open'
                    WHEN count(*)>0 THEN 'resolved' ELSE 'unlinked' END AS incident_status,
               COALESCE(jsonb_agg(jsonb_build_object('incident_id',i.incident_id,'domain',i.domain)
                   ORDER BY i.domain,i.incident_id),'[]') AS incidents,
               bool_or(i.domain=$2) AS domain_matches
        FROM (
            SELECT n.incident_id AS id WHERE n.incident_id IS NOT NULL
            UNION
            SELECT o.transition_incident_id FROM alert_outbox o WHERE o.grouped_into_outbox_id=n.id
        ) links JOIN monitor_incidents i ON i.incident_id=links.id
    ) associated ON true
    WHERE ($2::text IS NULL OR n.domain=$2 OR associated.domain_matches)
      AND ($3::text IS NULL OR n.severity=$3)
      AND ($4::timestamptz IS NULL OR n.created_at >= $4)
      AND ($5::timestamptz IS NULL OR n.created_at < $5)
      AND ($6::text IS NULL OR associated.incident_status=$6)
      AND ($7::boolean IS NULL OR (r.read_at IS NOT NULL)=$7)
), page AS (
    SELECT * FROM filtered ORDER BY created_at DESC,id DESC LIMIT $8 OFFSET $9
)
SELECT jsonb_build_object(
    'total',(SELECT count(*) FROM filtered),
    'items',COALESCE((SELECT jsonb_agg(to_jsonb(page) ORDER BY created_at DESC,id DESC) FROM page),'[]')
)
