ALTER TABLE monitored_domains ADD COLUMN stable_html_selectors JSONB NOT NULL DEFAULT '[]'::jsonb
    CHECK (CASE WHEN jsonb_typeof(stable_html_selectors) = 'array'
                THEN jsonb_array_length(stable_html_selectors) <= 3 ELSE false END);
ALTER TABLE monitor_domain_state ADD COLUMN html_element_state JSONB;
