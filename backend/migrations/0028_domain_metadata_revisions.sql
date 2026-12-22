ALTER TABLE monitored_domains ADD COLUMN metadata_revision BIGINT NOT NULL DEFAULT 0
    CHECK (metadata_revision >= 0);

CREATE INDEX audit_config_revision_history ON audit_events (action, object_id, id DESC)
    WHERE details ? 'revision' AND action IN ('config.update', 'domain.update');
