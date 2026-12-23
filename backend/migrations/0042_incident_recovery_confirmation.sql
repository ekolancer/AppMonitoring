ALTER TABLE monitor_incidents
    ADD COLUMN recovery_successes integer NOT NULL DEFAULT 0 CHECK (recovery_successes >= 0),
    ADD COLUMN recovery_generation bigint;
