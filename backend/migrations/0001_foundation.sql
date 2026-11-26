-- Business tables are introduced in Phase 3; startup never executes this migration.
CREATE TABLE foundation_metadata (
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    created_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
);
INSERT INTO foundation_metadata (singleton) VALUES (true);
