ALTER TABLE monitored_domains ADD COLUMN expected_http_title TEXT
    CHECK (octet_length(expected_http_title) BETWEEN 1 AND 512);
