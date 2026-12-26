CREATE TABLE monitor_domain_favorites (
    user_id uuid NOT NULL REFERENCES users(user_id) ON DELETE CASCADE,
    domain_id uuid NOT NULL REFERENCES monitored_domains(domain_id) ON DELETE CASCADE,
    PRIMARY KEY (user_id, domain_id)
);
