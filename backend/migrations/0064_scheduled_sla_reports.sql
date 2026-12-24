ALTER TABLE alert_outbox
    ADD COLUMN report_month date,
    ADD COLUMN report_pdf bytea CHECK (octet_length(report_pdf) BETWEEN 1 AND 2097152),
    ADD COLUMN report_generation_attempts integer NOT NULL DEFAULT 0 CHECK (report_generation_attempts BETWEEN 0 AND 5),
    ADD CHECK (report_month IS NULL OR EXTRACT(DAY FROM report_month)=1),
    ADD CHECK (report_pdf IS NULL OR report_month IS NOT NULL);

CREATE INDEX alert_outbox_report_generation ON alert_outbox(next_attempt_at,id)
    WHERE status='pending' AND report_month IS NOT NULL AND report_pdf IS NULL AND NOT import_hold;

CREATE FUNCTION scheduled_sla_report_delivery_enabled() RETURNS boolean
LANGUAGE sql STABLE AS $$
    SELECT EXISTS (SELECT 1 FROM app_config WHERE key='telegram_monthly_sla_pdf_enabled' AND value='true')
       AND EXISTS (SELECT 1 FROM app_config WHERE key='telegram_alerts_enabled' AND value='true')
       AND NOT EXISTS (
           SELECT 1 FROM app_config WHERE key='alerts_maintenance_until'
              AND NULLIF(value::jsonb #>> '{}','')::timestamptz > statement_timestamp()
       )
$$;
