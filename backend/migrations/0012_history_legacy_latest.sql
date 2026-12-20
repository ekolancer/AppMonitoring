-- Avail the dashboard of the same fallback index used by the existing DEV tuning.
-- Bound lock acquisition so a migration blocked by an active writer fails promptly.
SET LOCAL lock_timeout = '2s';
CREATE INDEX IF NOT EXISTS history_legacy_latest
    ON check_history (domain, checked_at DESC, id DESC)
    WHERE result_json IS NULL;
