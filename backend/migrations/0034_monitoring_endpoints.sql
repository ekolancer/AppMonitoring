ALTER TABLE monitored_domains ADD COLUMN monitoring_endpoints JSONB NOT NULL DEFAULT '[]'::jsonb
    CHECK (CASE WHEN jsonb_typeof(monitoring_endpoints) = 'array'
                THEN jsonb_array_length(monitoring_endpoints) <= 3 ELSE false END);
