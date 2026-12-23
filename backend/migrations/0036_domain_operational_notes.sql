ALTER TABLE monitored_domains
    ADD COLUMN operational_note TEXT CHECK (octet_length(operational_note) <= 4000),
    ADD COLUMN operational_note_updated_at TIMESTAMPTZ,
    ADD COLUMN operational_note_updated_by TEXT,
    ADD CHECK ((operational_note_updated_at IS NULL) = (operational_note_updated_by IS NULL)),
    ADD CHECK (operational_note IS NULL OR operational_note_updated_at IS NOT NULL);
