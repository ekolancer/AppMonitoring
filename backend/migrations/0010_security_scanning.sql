CREATE TABLE security_job_items (
 job_id UUID NOT NULL REFERENCES jobs(job_id), domain TEXT NOT NULL,
 domain_id UUID NOT NULL, generation BIGINT NOT NULL,
 status TEXT NOT NULL DEFAULT 'pending' CHECK(status IN ('pending','completed','failed')),
 result JSONB, PRIMARY KEY(job_id,domain)
);
CREATE TABLE security_batch_views (owner_id UUID PRIMARY KEY,job_id UUID REFERENCES jobs(job_id));
ALTER TABLE security_scans ADD COLUMN source_job_id UUID REFERENCES jobs(job_id);
CREATE UNIQUE INDEX security_scans_job_domain ON security_scans(source_job_id,domain) WHERE source_job_id IS NOT NULL;

ALTER TABLE jobs ADD COLUMN security_auth_revision BIGINT;
ALTER TABLE jobs ADD COLUMN security_url TEXT;
