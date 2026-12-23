WITH events AS (
    SELECT observed_at AS at, 'dns'::text AS kind, generation, observation_seq AS position,
           jsonb_build_object('before',previous_addresses,'after',addresses) AS data
    FROM monitor_dns_history WHERE domain_id=$1 AND previous_addresses IS NOT NULL
    UNION ALL
    SELECT observed_at,'renewal',generation,observation_seq,
           jsonb_build_object(
               'before',jsonb_build_object('fingerprint',previous_fingerprint,'not_before',previous_not_before,'not_after',previous_not_after),
               'after',jsonb_build_object('fingerprint',fingerprint,'not_before',not_before,'not_after',not_after)
           )
    FROM monitor_ssl_renewals WHERE domain_id=$1
    UNION ALL
    SELECT checked_at,'redirect',generation,id::bigint,result_json->'redirect_change'
    FROM check_history
    WHERE domain_id=$1 AND domain=$2
      AND result_json#>>'{redirect_change,observed_at}'=result_json->>'checked_at'
    UNION ALL
    SELECT h.checked_at,'certificate',h.generation,h.id::bigint,
           (h.result_json->'ssl_certificate_change') ||
           CASE WHEN h.result_json->'ssl_certificate_change' ? 'after' THEN '{}'::jsonb ELSE
               jsonb_build_object('after',jsonb_build_object(
                   'fingerprint',h.result_json#>>'{ssl,fingerprint_sha256}',
                   'issuer',h.result_json#>>'{ssl,issuer}',
                   'not_before',h.result_json#>>'{ssl,not_before}',
                   'not_after',h.result_json#>>'{ssl,not_after}'
               ))
           END
    FROM check_history h
    WHERE h.domain_id=$1 AND h.domain=$2
      AND h.result_json#>>'{ssl_certificate_change,observed_at}'=h.result_json->>'checked_at'
      AND (h.result_json#>>'{ssl_certificate_change,issuer}'='true' OR NOT EXISTS (
          SELECT 1 FROM monitor_ssl_renewals r
          WHERE r.domain_id=h.domain_id AND r.generation=h.generation AND r.observation_seq=h.observation_seq
      ))
    UNION ALL
    SELECT checked_at,'http_headers',generation,id::bigint,result_json->'http_header_change'
    FROM check_history
    WHERE domain_id=$1 AND domain=$2
      AND result_json#>>'{http_header_change,observed_at}'=result_json->>'checked_at'
    UNION ALL
    SELECT created_at,'config',0,id,details
    FROM audit_events
    WHERE $3 AND object_id=$2 AND action='domain.update' AND details ? 'revision'
)
SELECT at,kind,generation,position,data
FROM events
WHERE $4::timestamptz IS NULL OR (at,kind,generation,position)<($4,$5,$6,$7)
ORDER BY at DESC,kind DESC,generation DESC,position DESC
LIMIT $8
