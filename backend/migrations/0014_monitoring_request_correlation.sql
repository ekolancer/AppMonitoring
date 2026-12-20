-- Old jobs and scheduled jobs have no originating HTTP request.
ALTER TABLE jobs ADD COLUMN submission_request_id uuid;
