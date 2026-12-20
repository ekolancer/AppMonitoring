CREATE TABLE storage_capacity_samples (
    scope text NOT NULL CHECK (scope IN (
        'database', 'native_backup', 'backend_root_filesystem', 'backup_filesystem'
    )),
    source_key text NOT NULL,
    sample_day date NOT NULL,
    sampled_at timestamptz NOT NULL,
    sample_bytes bigint NOT NULL CHECK (sample_bytes >= 0),
    PRIMARY KEY (scope, source_key, sample_day)
);
