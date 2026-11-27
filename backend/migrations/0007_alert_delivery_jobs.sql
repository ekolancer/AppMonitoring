-- All accepted work keeps one authoritative status in the ordinary jobs registry.
ALTER TABLE jobs DROP CONSTRAINT jobs_job_type_check;
ALTER TABLE jobs ADD CONSTRAINT jobs_job_type_check CHECK(job_type IN ('monitoring','security','backup','report','alert_digest','alert_test','alert_command'));
DO $$ DECLARE c RECORD; BEGIN
    FOR c IN SELECT conname FROM pg_constraint WHERE conrelid='jobs'::regclass AND contype='c' AND pg_get_constraintdef(oid) LIKE '%domain_id%' LOOP
        EXECUTE format('ALTER TABLE jobs DROP CONSTRAINT %I',c.conname);
    END LOOP;
END $$;
ALTER TABLE jobs ADD CONSTRAINT jobs_shape CHECK(
    (job_role='parent' AND status IS NULL AND domain_id IS NULL)
    OR (job_role<>'parent' AND status IS NOT NULL AND (job_type<>'monitoring' OR domain_id IS NOT NULL))
);
ALTER TABLE jobs ADD COLUMN alert_payload JSONB NOT NULL DEFAULT '{}';
-- Typed projection, not a second status table. Updates write directly to jobs.
CREATE VIEW alert_jobs AS SELECT job_id AS id,owner_id,
    CASE job_type WHEN 'alert_test' THEN 'test' WHEN 'alert_digest' THEN 'ssl_digest' ELSE 'bot_command' END AS kind,
    status,alert_payload AS payload,idempotency_key,submitted_at,finished_at,error_code,lease_owner,lease_token,lease_until
FROM jobs WHERE job_type IN ('alert_test','alert_digest','alert_command');
CREATE FUNCTION insert_alert_job() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN
    IF NEW.kind NOT IN ('test','ssl_digest','bot_command') THEN RAISE EXCEPTION 'invalid alert kind'; END IF;
    NEW.id:=COALESCE(NEW.id,gen_random_uuid());
    NEW.status:=COALESCE(NEW.status,'pending'); NEW.payload:=COALESCE(NEW.payload,'{}');
    NEW.submitted_at:=COALESCE(NEW.submitted_at,clock_timestamp()); NEW.lease_token:=COALESCE(NEW.lease_token,0);
    INSERT INTO jobs(job_id,job_role,job_type,source_kind,owner_id,owner_name,idempotency_key,payload_hash,status,alert_payload,submitted_at,finished_at,error_code,lease_owner,lease_token,lease_until,timeout_seconds,tls_port)
    VALUES(NEW.id,'standalone',CASE NEW.kind WHEN 'test' THEN 'alert_test' WHEN 'ssl_digest' THEN 'alert_digest' ELSE 'alert_command' END,'manual',NEW.owner_id,'alert-api',NEW.idempotency_key,md5(NEW.payload::text),NEW.status,NEW.payload,NEW.submitted_at,NEW.finished_at,NEW.error_code,NEW.lease_owner,NEW.lease_token,NEW.lease_until,10,443);
    RETURN NEW;
END $$;
CREATE TRIGGER alert_jobs_insert INSTEAD OF INSERT ON alert_jobs FOR EACH ROW EXECUTE FUNCTION insert_alert_job();
ALTER TABLE alert_outbox ADD COLUMN alert_job_id UUID REFERENCES jobs(job_id), ADD COLUMN destination_chat_id TEXT;
CREATE TABLE alert_delivery_clock (
    singleton BOOLEAN PRIMARY KEY DEFAULT true CHECK(singleton),
    next_send_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp()
);
INSERT INTO alert_delivery_clock(singleton) VALUES(true);
