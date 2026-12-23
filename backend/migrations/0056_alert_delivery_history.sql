ALTER TABLE alert_outbox
    ADD COLUMN channel text NOT NULL DEFAULT 'telegram' CHECK (channel='telegram'),
    ADD COLUMN legacy_attempt_count integer NOT NULL DEFAULT 0 CHECK (legacy_attempt_count>=0);

UPDATE alert_outbox SET legacy_attempt_count=attempts WHERE attempts>0;

CREATE TABLE alert_delivery_attempts (
    outbox_id integer NOT NULL REFERENCES alert_outbox(id) ON DELETE CASCADE,
    lease_token bigint NOT NULL,
    started_at timestamptz NOT NULL,
    finished_at timestamptz,
    status text NOT NULL DEFAULT 'started'
        CHECK (status IN ('started','sent','retry_scheduled','failed','unconfirmed')),
    error_code text,
    PRIMARY KEY (outbox_id,lease_token)
);

CREATE INDEX alert_outbox_channel_history ON alert_outbox(channel,created_at DESC,id DESC)
    WHERE NOT import_hold;
