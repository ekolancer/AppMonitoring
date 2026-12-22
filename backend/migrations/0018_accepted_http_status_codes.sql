ALTER TABLE monitored_domains ADD COLUMN accepted_http_status_codes SMALLINT[]
    CHECK (cardinality(accepted_http_status_codes) BETWEEN 1 AND 500
           AND array_position(accepted_http_status_codes, NULL) IS NULL
           AND 100 <= ALL (accepted_http_status_codes)
           AND 599 >= ALL (accepted_http_status_codes));
