-- Fase 10 appmon-dev tuning, applied 2026-12-15. Run explicitly against DEV only.
-- Keep SQLx migration checksums unchanged. This is a supplemental performance index.
-- No row updates; application deadlines and durability remain unchanged.
BEGIN;
SET LOCAL lock_timeout = '1s';
SET LOCAL statement_timeout = '120s';
CREATE INDEX IF NOT EXISTS history_legacy_latest
ON public.check_history (domain, checked_at DESC, id DESC)
WHERE result_json IS NULL;
COMMIT;
-- Optional rollback during a maintenance window: DROP INDEX public.history_legacy_latest;
