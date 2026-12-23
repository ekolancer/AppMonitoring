CREATE INDEX monitor_incidents_history_order ON monitor_incidents (opened_at DESC, incident_id DESC);
CREATE INDEX monitor_incidents_domain_history_order ON monitor_incidents (domain, opened_at DESC, incident_id DESC);
