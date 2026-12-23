ALTER TABLE alert_outbox ADD COLUMN dispatch_started_at timestamptz;

-- Earlier workers did not persist a dispatch boundary. Keep potentially
-- delivered messages visible without making them eligible to send again.
UPDATE alert_outbox
SET status='failed', terminal_reason='DELIVERY_UNCONFIRMED',
    last_error_code='DELIVERY_UNCONFIRMED', lease_owner=NULL, lease_until=NULL
WHERE NOT import_hold AND status IN ('pending','failed') AND (
    lease_owner IS NOT NULL OR attempts>1 OR
    (attempts=1 AND COALESCE(last_error_code,'') NOT IN (
        'PROVIDER_RATE_LIMIT','PROVIDER_REJECTED','PROVIDER_REDIRECT_REJECTED',
        'INVALID_BOT_TOKEN','BOT_DESTINATION_REVOKED','MESSAGE_TOO_LONG'
    ))
);
