ALTER TABLE monitored_domains ADD COLUMN required_http_keyword TEXT
    CHECK (octet_length(required_http_keyword) BETWEEN 1 AND 256);
