CREATE TABLE monitor_dashboard_filters (
    user_id uuid PRIMARY KEY REFERENCES users(user_id) ON DELETE CASCADE,
    status text NOT NULL,
    tag text,
    domain_id uuid REFERENCES monitored_domains(domain_id) ON DELETE SET NULL
);
