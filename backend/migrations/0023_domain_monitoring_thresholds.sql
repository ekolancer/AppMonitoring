ALTER TABLE monitored_domains
    ADD COLUMN check_timeout_override INTEGER CHECK (check_timeout_override BETWEEN 1 AND 20),
    ADD COLUMN latency_threshold_ms INTEGER CHECK (latency_threshold_ms BETWEEN 1 AND 20000),
    ADD COLUMN ssl_warn_days_override INTEGER CHECK (ssl_warn_days_override BETWEEN 0 AND 36500),
    ADD COLUMN ssl_critical_days_override INTEGER CHECK (ssl_critical_days_override BETWEEN 0 AND 36500),
    ADD COLUMN failure_confirmations_override INTEGER CHECK (failure_confirmations_override BETWEEN 1 AND 10000),
    ADD CHECK (ssl_critical_days_override <= ssl_warn_days_override);
