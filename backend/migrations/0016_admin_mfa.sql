CREATE TABLE admin_mfa (
    user_id uuid PRIMARY KEY REFERENCES users(user_id) ON DELETE CASCADE,
    seed_envelope text NOT NULL,
    setup_expires_at timestamptz NOT NULL,
    enrolled_at timestamptz,
    last_step bigint
);

CREATE TABLE admin_mfa_recovery_codes (
    user_id uuid NOT NULL REFERENCES admin_mfa(user_id) ON DELETE CASCADE,
    digest bytea NOT NULL CHECK (octet_length(digest) = 32),
    PRIMARY KEY (user_id, digest)
);
