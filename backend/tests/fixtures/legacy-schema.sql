-- Disposable legacy-shaped schema for Phase 3 exporter tests. Never run against an existing database.

CREATE TABLE "check_history" (
    "id" SERIAL NOT NULL,
    "domain" VARCHAR(255) NOT NULL,
    "checked_at" TIMESTAMPTZ NOT NULL,
    "http_online" BOOLEAN,
    "http_status_code" INTEGER,
    "http_latency_ms" DOUBLE PRECISION,
    "http_version" VARCHAR(20),
    "http_server" VARCHAR(255),
    "http_content_type" VARCHAR(100),
    "http_response_size" INTEGER,
    "http_redirect_count" INTEGER,
    "http_final_url" TEXT,
    "http_note" TEXT,
    "http_error" TEXT,
    "ssl_valid" BOOLEAN,
    "ssl_subject" VARCHAR(255),
    "ssl_issuer" VARCHAR(255),
    "ssl_expiry_date" VARCHAR(20),
    "ssl_issued_date" VARCHAR(20),
    "ssl_days_remaining" INTEGER,
    "ssl_tls_version" VARCHAR(20),
    "ssl_cipher_suite" VARCHAR(100),
    "ssl_grade" VARCHAR(5),
    "ssl_wildcard" BOOLEAN,
    "ssl_self_signed" BOOLEAN,
    "ssl_verified" BOOLEAN,
    "ssl_note" TEXT,
    "ssl_error" TEXT,
    PRIMARY KEY ("id","checked_at")
);

CREATE TABLE "app_config" (
    "key" VARCHAR(100) NOT NULL,
    "value" TEXT NOT NULL,
    PRIMARY KEY ("key")
);

CREATE TABLE "monitored_domains" (
    "domain" VARCHAR(255) NOT NULL,
    "added_at" TIMESTAMP NOT NULL,
    "tags" VARCHAR(500),
    "unit_owner" VARCHAR(255),
    "pic_name" VARCHAR(255),
    "pic_contact" VARCHAR(255),
    "description" TEXT,
    "environment" VARCHAR(50),
    "is_public" BOOLEAN NOT NULL,
    "is_active" BOOLEAN NOT NULL,
    "in_use" BOOLEAN NOT NULL,
    "service_type" VARCHAR(100),
    "scan_interval_override" INTEGER,
    "public_label" VARCHAR(100),
    PRIMARY KEY ("domain")
);

CREATE TABLE "incidents" (
    "id" SERIAL NOT NULL,
    "domain" VARCHAR(255) NOT NULL,
    "started_at" TIMESTAMPTZ NOT NULL,
    "resolved_at" TIMESTAMPTZ,
    "duration_secs" INTEGER,
    "trigger_reason" VARCHAR(500),
    "resolved" BOOLEAN NOT NULL,
    PRIMARY KEY ("id")
);

CREATE TABLE "alert_state" (
    "domain" VARCHAR(255) NOT NULL,
    "last_alert_at" TIMESTAMP,
    "last_status" VARCHAR(20),
    "last_ssl_grade" VARCHAR(5),
    "last_days_remain" INTEGER,
    "alerted_offline" BOOLEAN,
    "consecutive_failures" INTEGER,
    "alerted_ssl_warn" BOOLEAN,
    "alerted_ssl_crit" BOOLEAN,
    "ssl_warn_last_date" DATE,
    "ssl_crit_last_date" DATE,
    "ssl_exp_last_date" DATE,
    "ssl_digest_last_date" DATE,
    "offline_since" TIMESTAMP,
    "last_escalation_at" TIMESTAMP,
    "last_escalation_step" INTEGER,
    "latency_spike_last_at" TIMESTAMP,
    "consecutive_anomalies" INTEGER,
    "recovered_at" TIMESTAMP,
    "status_change_count" INTEGER,
    "flap_window_start" TIMESTAMP,
    "flap_last_alert_at" TIMESTAMP,
    "is_flapping" BOOLEAN,
    "muted_until" TIMESTAMP,
    "muted_until_resolved" BOOLEAN,
    PRIMARY KEY ("domain")
);

CREATE TABLE "alert_outbox" (
    "id" SERIAL NOT NULL,
    "domain" VARCHAR(255) NOT NULL,
    "payload" TEXT NOT NULL,
    "severity" VARCHAR(20) NOT NULL,
    "event_type" VARCHAR(50),
    "status" VARCHAR(20) NOT NULL,
    "attempts" INTEGER NOT NULL,
    "created_at" TIMESTAMP NOT NULL,
    "sent_at" TIMESTAMP,
    PRIMARY KEY ("id")
);

CREATE TABLE "users" (
    "username" VARCHAR(100) NOT NULL,
    "password_hash" VARCHAR(255) NOT NULL,
    "role" VARCHAR(20) NOT NULL,
    "is_active" BOOLEAN NOT NULL,
    "created_at" TIMESTAMP,
    "last_login_at" TIMESTAMP,
    PRIMARY KEY ("username")
);

CREATE TABLE "security_scans" (
    "id" SERIAL NOT NULL,
    "domain" VARCHAR(255) NOT NULL,
    "scanned_at" TIMESTAMPTZ NOT NULL,
    "overall_score" INTEGER,
    "overall_grade" VARCHAR(2),
    "result_json" JSONB NOT NULL,
    PRIMARY KEY ("id")
);

CREATE TABLE "agents" (
    "id" UUID NOT NULL,
    "name" VARCHAR(255) NOT NULL,
    "server_hostname" VARCHAR(255),
    "server_ip" VARCHAR(45),
    "api_key_hash" VARCHAR(64) NOT NULL UNIQUE,
    "watch_dirs" JSONB,
    "status" VARCHAR(20),
    "agent_version" VARCHAR(20),
    "last_heartbeat" TIMESTAMPTZ,
    "config" JSONB,
    "created_at" TIMESTAMPTZ,
    PRIMARY KEY ("id")
);

CREATE TABLE "scan_jobs" (
    "id" UUID NOT NULL,
    "agent_id" UUID REFERENCES "agents"("id") ON DELETE CASCADE,
    "job_type" VARCHAR(20),
    "status" VARCHAR(20),
    "started_at" TIMESTAMPTZ,
    "finished_at" TIMESTAMPTZ,
    "summary" JSONB,
    "created_at" TIMESTAMPTZ,
    PRIMARY KEY ("id")
);

CREATE TABLE "scan_results" (
    "id" UUID NOT NULL,
    "agent_id" UUID REFERENCES "agents"("id") ON DELETE CASCADE,
    "file_path" TEXT NOT NULL,
    "file_hash" VARCHAR(64),
    "file_size" INTEGER,
    "risk_score" INTEGER,
    "risk_level" VARCHAR(10),
    "threat_type" VARCHAR(50),
    "yara_matches" JSONB,
    "ast_findings" JSONB,
    "entropy_score" DOUBLE PRECISION,
    "ml_confidence" DOUBLE PRECISION,
    "metadata_json" JSONB,
    "status" VARCHAR(20),
    "scanned_at" TIMESTAMPTZ,
    PRIMARY KEY ("id")
);

CREATE TABLE "yara_rules" (
    "id" UUID NOT NULL,
    "name" VARCHAR(255) NOT NULL UNIQUE,
    "content" TEXT NOT NULL,
    "category" VARCHAR(50),
    "is_active" BOOLEAN,
    "version" INTEGER,
    "created_by" VARCHAR(100),
    "created_at" TIMESTAMPTZ,
    "updated_at" TIMESTAMPTZ,
    PRIMARY KEY ("id")
);

CREATE TABLE "file_baselines" (
    "id" UUID NOT NULL,
    "agent_id" UUID REFERENCES "agents"("id") ON DELETE CASCADE,
    "file_path" TEXT NOT NULL,
    "file_hash" VARCHAR(64) NOT NULL,
    "file_size" INTEGER,
    "last_seen_clean" TIMESTAMPTZ,
    PRIMARY KEY ("id"),
    UNIQUE ("agent_id","file_path")
);

CREATE TABLE "alerts_webshield" (
    "id" UUID NOT NULL,
    "scan_result_id" UUID REFERENCES "scan_results"("id") ON DELETE CASCADE,
    "level" VARCHAR(10) NOT NULL,
    "message" TEXT,
    "notified_via" JSONB,
    "notified_at" TIMESTAMPTZ,
    "acknowledged" BOOLEAN,
    "acknowledged_by" VARCHAR(100),
    "acknowledged_at" TIMESTAMPTZ,
    PRIMARY KEY ("id")
);

CREATE TABLE "backup_log" (
    "id" SERIAL NOT NULL,
    "filename" TEXT NOT NULL UNIQUE,
    "size_bytes" INTEGER,
    "status" VARCHAR(20),
    "error" TEXT,
    "created_at" TIMESTAMPTZ NOT NULL,
    PRIMARY KEY ("id"),
    UNIQUE ("filename")
);
