CREATE TABLE backup_artifacts (
 filename TEXT PRIMARY KEY,
 manifest JSONB NOT NULL,
 created_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
 job_id UUID REFERENCES jobs(job_id),
 status TEXT NOT NULL DEFAULT 'available' CHECK(status IN ('available','deleted'))
);
CREATE TABLE backup_clock (
 singleton BOOLEAN PRIMARY KEY DEFAULT true CHECK(singleton),
 last_scheduled_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp()
);
INSERT INTO backup_clock(singleton) VALUES(true);
