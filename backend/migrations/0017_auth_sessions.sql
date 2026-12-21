CREATE TABLE auth_sessions (
    id uuid PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES users(user_id) ON DELETE CASCADE,
    auth_revision bigint NOT NULL,
    signed_in_at timestamptz NOT NULL,
    expires_at timestamptz NOT NULL CHECK (expires_at > signed_in_at),
    revoked_at timestamptz,
    reauthenticated_at timestamptz,
    user_agent text NOT NULL DEFAULT '',
    factor text NOT NULL
);

CREATE INDEX auth_sessions_user_history ON auth_sessions(user_id, signed_in_at DESC, id);
CREATE INDEX auth_sessions_user_active ON auth_sessions(user_id, auth_revision, expires_at)
    WHERE revoked_at IS NULL;
