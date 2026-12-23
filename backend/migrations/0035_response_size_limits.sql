ALTER TABLE monitored_domains
    ADD COLUMN min_response_size_bytes INTEGER CHECK (min_response_size_bytes BETWEEN 0 AND 1048576),
    ADD COLUMN max_response_size_bytes INTEGER CHECK (max_response_size_bytes BETWEEN 0 AND 1048576),
    ADD CHECK (min_response_size_bytes <= max_response_size_bytes);
