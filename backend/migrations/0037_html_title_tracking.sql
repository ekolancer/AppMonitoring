ALTER TABLE monitored_domains ADD COLUMN http_title_tracking JSONB
    CHECK (http_title_tracking IS NULL OR CASE WHEN jsonb_typeof(http_title_tracking) = 'array'
                THEN jsonb_array_length(http_title_tracking) <= 3 ELSE false END);
ALTER TABLE monitor_domain_state ADD COLUMN title_comparison_state JSONB;
