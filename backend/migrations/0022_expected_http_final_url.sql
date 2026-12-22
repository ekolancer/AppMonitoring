ALTER TABLE monitored_domains ADD COLUMN expected_http_final_url TEXT
    CHECK (octet_length(expected_http_final_url) BETWEEN 1 AND 2048);
