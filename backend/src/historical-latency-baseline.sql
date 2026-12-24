WITH target AS (
    SELECT d.domain_id, lifecycle.generation, lifecycle.eligible
    FROM monitored_domains d
    LEFT JOIN LATERAL (
        SELECT generation, is_active AND in_use AND NOT retired AS eligible
        FROM monitor_lifecycle_events
        WHERE domain_id=d.domain_id AND effective_at<=$2
        ORDER BY effective_at DESC,id DESC LIMIT 1
    ) lifecycle ON true
    WHERE d.domain=$1 AND d.managed
), comparable AS (
    SELECT $3::timestamptz - week * interval '168 hours' AS hour_start
    FROM generate_series(1,$4::integer) week
), measured AS (
    SELECT h.checked_at,h.http_latency_ms, comparable.hour_start
    FROM target t CROSS JOIN comparable
    CROSS JOIN LATERAL (
        SELECT DISTINCT ON (checked_at) checked_at,http_online,http_latency_ms
        FROM check_history
        WHERE domain=$1 AND domain_id=t.domain_id AND generation=t.generation
          AND checked_at>=comparable.hour_start AND checked_at<comparable.hour_start+interval '1 hour'
        ORDER BY checked_at,id DESC
    ) h
    JOIN LATERAL (
        SELECT generation,is_active AND in_use AND NOT retired AS eligible
        FROM monitor_lifecycle_events WHERE domain_id=t.domain_id AND effective_at<=h.checked_at
        ORDER BY effective_at DESC,id DESC LIMIT 1
    ) lifecycle ON lifecycle.eligible AND lifecycle.generation=t.generation
    WHERE t.eligible AND h.http_online AND h.http_latency_ms>=0
      AND h.http_latency_ms<'Infinity'::float8
      AND NOT EXISTS (
          SELECT 1 FROM monitor_maintenance_targets mt
          JOIN monitor_maintenance_schedules ms ON ms.id=mt.schedule_id
          JOIN monitor_maintenance_windows mw ON mw.schedule_id=ms.id
          WHERE mt.domain_id=t.domain_id AND ms.exclude_sla
            AND mw.starts_at<=h.checked_at AND h.checked_at<mw.ends_at
      )
), stats AS (
    SELECT count(*) AS sample_count,count(DISTINCT hour_start) AS comparable_days,
           percentile_cont(0.5) WITHIN GROUP (ORDER BY http_latency_ms) AS median_ms
    FROM measured
)
SELECT target.eligible,stats.* FROM target CROSS JOIN stats
