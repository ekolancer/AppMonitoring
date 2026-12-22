ALTER TABLE monitored_domains ADD COLUMN forbidden_http_keyword TEXT
    CHECK (octet_length(forbidden_http_keyword) BETWEEN 1 AND 256);
