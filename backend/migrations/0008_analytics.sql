CREATE EXTENSION IF NOT EXISTS timescaledb WITH SCHEMA public;
SELECT public.create_hypertable('check_history','checked_at',chunk_time_interval=>interval '1 day',migrate_data=>true,if_not_exists=>true);
CREATE MATERIALIZED VIEW check_history_hourly WITH (timescaledb.continuous) AS
SELECT domain,public.time_bucket(interval '1 hour',checked_at) AS bucket,count(*) AS total,count(*) FILTER(WHERE http_online=true) AS online,count(*) FILTER(WHERE http_online=false) AS offline,count(http_latency_ms) AS latency_count,sum(http_latency_ms) AS latency_sum,min(http_latency_ms) AS min_ms,max(http_latency_ms) AS max_ms FROM check_history GROUP BY domain,bucket WITH NO DATA;
CREATE MATERIALIZED VIEW check_history_daily WITH (timescaledb.continuous) AS
SELECT domain,public.time_bucket(interval '1 day',checked_at) AS bucket,count(*) AS total,count(*) FILTER(WHERE http_online=true) AS online,count(*) FILTER(WHERE http_online=false) AS offline,count(http_latency_ms) AS latency_count,sum(http_latency_ms) AS latency_sum,min(http_latency_ms) AS min_ms,max(http_latency_ms) AS max_ms FROM check_history GROUP BY domain,bucket WITH NO DATA;
ALTER MATERIALIZED VIEW check_history_hourly SET(timescaledb.materialized_only=false);
ALTER MATERIALIZED VIEW check_history_daily SET(timescaledb.materialized_only=false);
SELECT public.add_continuous_aggregate_policy('check_history_hourly',start_offset=>interval '400 days',end_offset=>interval '1 hour',schedule_interval=>interval '5 minutes');
SELECT public.add_continuous_aggregate_policy('check_history_daily',start_offset=>interval '400 days',end_offset=>interval '1 day',schedule_interval=>interval '1 hour');
ALTER TABLE check_history SET(timescaledb.compress,timescaledb.compress_segmentby='domain',timescaledb.compress_orderby='checked_at DESC');
CREATE TABLE analytics_storage_state(singleton boolean PRIMARY KEY DEFAULT true CHECK(singleton),raw_removed_before timestamptz,raw_retention_days integer,summary_retention_days integer,compression_after_days integer,retention_enabled boolean NOT NULL DEFAULT false);
INSERT INTO analytics_storage_state(singleton) VALUES(true);
-- No retention or compression job is installed: final raw/summary lifetimes require an explicit operator decision.
