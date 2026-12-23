WITH observations AS (
    SELECT (checked_at AT TIME ZONE 'Asia/Jakarta')::date AS day,
           COALESCE(evidence->'timings_ms', result_json#>'{evidence,timings_ms}') AS timings,
           (cardinality($6::text[])>0 AND COALESCE(failure_stage,evidence->>'failure_stage',
               result_json#>>'{evidence,failure_stage}') IS NOT DISTINCT FROM $5::text)
           OR COALESCE(evidence->>'error_code',result_json#>>'{evidence,error_code}','')
               = ANY($6::text[])
           OR ($5::text='tls' AND COALESCE(evidence->'https_handshake_failed',
               result_json#>'{evidence,https_handshake_failed}') IS NOT DISTINCT FROM 'true'::jsonb) AS failed
    FROM check_history
    WHERE domain=$1 AND (domain_id=$2 OR domain_id IS NULL)
      AND checked_at >= $3 AND checked_at < $4
), measurements AS (
    SELECT day, failed, jsonb_typeof(timings)='object' AS has_timings,
           CASE WHEN jsonb_typeof(timings->($7::text))='number'
                THEN (timings->>($7::text))::numeric END AS duration_ms
    FROM observations
), daily AS (
    SELECT day, count(*) AS observations, count(*) FILTER (WHERE failed OR CASE WHEN $5::text IN ('tls','ttfb') THEN duration_ms>=0 ELSE has_timings END)
               AS evidence_count,
           count(*) FILTER (WHERE failed) AS failure_count,
           count(*) FILTER (WHERE duration_ms>=0) AS duration_count,
           round(avg(duration_ms) FILTER (WHERE duration_ms>=0),4) AS avg_ms
    FROM measurements
    GROUP BY day
)
SELECT jsonb_build_object('day',calendar.day::date,'observations',COALESCE(daily.observations,0),
    'evidence_count',COALESCE(daily.evidence_count,0),'failure_count',CASE WHEN cardinality($6::text[])>0 AND daily.evidence_count>0 THEN daily.failure_count END,
    'duration_count',COALESCE(daily.duration_count,0),'avg_ms',daily.avg_ms)
FROM generate_series(
    date_trunc('day',$3::timestamptz AT TIME ZONE 'Asia/Jakarta'),
    $4::timestamptz AT TIME ZONE 'Asia/Jakarta', interval '1 day'
) calendar(day)
LEFT JOIN daily ON daily.day=calendar.day::date
WHERE calendar.day < $4::timestamptz AT TIME ZONE 'Asia/Jakarta'
ORDER BY calendar.day
