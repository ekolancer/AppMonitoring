ALTER TABLE jobs ADD COLUMN diagnostic_only BOOLEAN NOT NULL DEFAULT false
    CHECK (NOT diagnostic_only OR (job_type='monitoring' AND source_kind='manual' AND job_role='standalone'));
