-- Source-derived union of the 15 legacy tables; no production schema was inspected.
-- Timestamp-naive imports require explicit per-column timezone mapping.
-- Retention, hypertable conversion and aggregates are intentionally not activated here.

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
    PRIMARY KEY ("id", "checked_at")
);
CREATE INDEX "ix_check_history_domain_checked_at" ON "check_history" ("domain", "checked_at");
CREATE INDEX "ix_check_history_domain" ON "check_history" ("domain");
CREATE INDEX "ix_check_history_checked_at" ON "check_history" ("checked_at");

CREATE TABLE "app_config" (
    "key" VARCHAR(100) NOT NULL,
    "value" TEXT NOT NULL,
    PRIMARY KEY ("key")
);

CREATE TABLE "monitored_domains" (
    "domain" VARCHAR(255) NOT NULL,
    "added_at" TIMESTAMPTZ NOT NULL,
    "tags" VARCHAR(500) DEFAULT '',
    "unit_owner" VARCHAR(255),
    "pic_name" VARCHAR(255),
    "pic_contact" VARCHAR(255),
    "description" TEXT,
    "environment" VARCHAR(50),
    "is_public" BOOLEAN DEFAULT TRUE NOT NULL,
    "is_active" BOOLEAN DEFAULT TRUE NOT NULL,
    "in_use" BOOLEAN DEFAULT TRUE NOT NULL,
    "service_type" VARCHAR(100),
    "scan_interval_override" INTEGER,
    "public_label" VARCHAR(100),
    domain_id UUID NOT NULL DEFAULT gen_random_uuid() UNIQUE,
    generation BIGINT NOT NULL DEFAULT 1 CHECK (generation > 0),
    schedule_revision BIGINT NOT NULL DEFAULT 1 CHECK (schedule_revision > 0),
    retired_at TIMESTAMPTZ,
    CONSTRAINT domain_interval CHECK (scan_interval_override IS NULL OR scan_interval_override BETWEEN 60 AND 86400),
    PRIMARY KEY ("domain")
);

CREATE TABLE "incidents" (
    "id" SERIAL NOT NULL,
    "domain" VARCHAR(255) NOT NULL,
    "started_at" TIMESTAMPTZ NOT NULL,
    "resolved_at" TIMESTAMPTZ,
    "duration_secs" INTEGER,
    "trigger_reason" VARCHAR(500),
    "resolved" BOOLEAN DEFAULT FALSE NOT NULL,
    PRIMARY KEY ("id")
);
CREATE INDEX "ix_incidents_domain_started" ON "incidents" ("domain", "started_at");
CREATE INDEX "ix_incidents_domain" ON "incidents" ("domain");

CREATE TABLE "alert_state" (
    "domain" VARCHAR(255) NOT NULL,
    "last_alert_at" TIMESTAMPTZ,
    "last_status" VARCHAR(20),
    "last_ssl_grade" VARCHAR(5),
    "last_days_remain" INTEGER,
    "alerted_offline" BOOLEAN DEFAULT FALSE,
    "consecutive_failures" INTEGER DEFAULT 0,
    "alerted_ssl_warn" BOOLEAN DEFAULT FALSE,
    "alerted_ssl_crit" BOOLEAN DEFAULT FALSE,
    "ssl_warn_last_date" DATE,
    "ssl_crit_last_date" DATE,
    "ssl_exp_last_date" DATE,
    "ssl_digest_last_date" DATE,
    "offline_since" TIMESTAMPTZ,
    "last_escalation_at" TIMESTAMPTZ,
    "last_escalation_step" INTEGER,
    "latency_spike_last_at" TIMESTAMPTZ,
    "consecutive_anomalies" INTEGER DEFAULT 0,
    "recovered_at" TIMESTAMPTZ,
    "status_change_count" INTEGER DEFAULT 0,
    "flap_window_start" TIMESTAMPTZ,
    "flap_last_alert_at" TIMESTAMPTZ,
    "is_flapping" BOOLEAN DEFAULT FALSE,
    "muted_until" TIMESTAMPTZ,
    "muted_until_resolved" BOOLEAN DEFAULT FALSE,
    PRIMARY KEY ("domain")
);

CREATE TABLE "alert_outbox" (
    import_hold BOOLEAN NOT NULL DEFAULT false,
    "id" SERIAL NOT NULL,
    "domain" VARCHAR(255) NOT NULL,
    "payload" TEXT NOT NULL,
    "severity" VARCHAR(20) DEFAULT 'info' NOT NULL,
    "event_type" VARCHAR(50),
    "status" VARCHAR(20) DEFAULT 'pending' NOT NULL,
    "attempts" INTEGER DEFAULT 0 NOT NULL,
    "created_at" TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP NOT NULL,
    "sent_at" TIMESTAMPTZ,
    PRIMARY KEY ("id")
);
CREATE INDEX "ix_alert_outbox_domain" ON "alert_outbox" ("domain");

CREATE TABLE "users" (
    "username" VARCHAR(100) NOT NULL,
    "password_hash" VARCHAR(255) NOT NULL,
    "role" VARCHAR(20) DEFAULT 'user' NOT NULL,
    "is_active" BOOLEAN DEFAULT TRUE NOT NULL,
    "created_at" TIMESTAMPTZ,
    "last_login_at" TIMESTAMPTZ,
    user_id UUID NOT NULL DEFAULT gen_random_uuid() UNIQUE,
    auth_revision BIGINT NOT NULL DEFAULT 1 CHECK (auth_revision > 0),
    CONSTRAINT users_role CHECK (role IN ('admin','user')),
    PRIMARY KEY ("username")
);

CREATE TABLE "security_scans" (
    "id" SERIAL NOT NULL,
    "domain" VARCHAR(255) NOT NULL,
    "scanned_at" TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP NOT NULL,
    "overall_score" INTEGER,
    "overall_grade" VARCHAR(2),
    "result_json" JSONB NOT NULL,
    PRIMARY KEY ("id")
);
CREATE INDEX "ix_security_scans_domain_scanned_at" ON "security_scans" ("domain", "scanned_at");
CREATE INDEX "ix_security_scans_domain" ON "security_scans" ("domain");

CREATE TABLE "agents" (
    "id" UUID DEFAULT gen_random_uuid() NOT NULL,
    "name" VARCHAR(255) NOT NULL,
    "server_hostname" VARCHAR(255),
    "server_ip" VARCHAR(45),
    "api_key_hash" VARCHAR(64) NOT NULL UNIQUE,
    "watch_dirs" JSONB,
    "status" VARCHAR(20) DEFAULT 'offline',
    "agent_version" VARCHAR(20),
    "last_heartbeat" TIMESTAMPTZ,
    "config" JSONB,
    "created_at" TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY ("id")
);

CREATE TABLE "scan_jobs" (
    "id" UUID DEFAULT gen_random_uuid() NOT NULL,
    "agent_id" UUID REFERENCES "agents"("id") ON DELETE CASCADE,
    "job_type" VARCHAR(20),
    "status" VARCHAR(20) DEFAULT 'pending',
    "started_at" TIMESTAMPTZ,
    "finished_at" TIMESTAMPTZ,
    "summary" JSONB,
    "created_at" TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY ("id")
);
CREATE INDEX "ix_scan_jobs_agent_id" ON "scan_jobs" ("agent_id");

CREATE TABLE "scan_results" (
    "id" UUID DEFAULT gen_random_uuid() NOT NULL,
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
    "status" VARCHAR(20) DEFAULT 'pending',
    "scanned_at" TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY ("id")
);
CREATE INDEX "ix_scan_results_agent_id" ON "scan_results" ("agent_id");

CREATE TABLE "yara_rules" (
    "id" UUID DEFAULT gen_random_uuid() NOT NULL,
    "name" VARCHAR(255) NOT NULL UNIQUE,
    "content" TEXT NOT NULL,
    "category" VARCHAR(50),
    "is_active" BOOLEAN DEFAULT TRUE,
    "version" INTEGER DEFAULT 1,
    "created_by" VARCHAR(100),
    "created_at" TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP,
    "updated_at" TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY ("id")
);

CREATE TABLE "file_baselines" (
    "id" UUID DEFAULT gen_random_uuid() NOT NULL,
    "agent_id" UUID REFERENCES "agents"("id") ON DELETE CASCADE,
    "file_path" TEXT NOT NULL,
    "file_hash" VARCHAR(64) NOT NULL,
    "file_size" INTEGER,
    "last_seen_clean" TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY ("id")
);
CREATE UNIQUE INDEX "ix_file_baselines_agent_path" ON "file_baselines" ("agent_id", "file_path");
CREATE INDEX "ix_file_baselines_agent_id" ON "file_baselines" ("agent_id");

CREATE TABLE "alerts_webshield" (
    "id" UUID DEFAULT gen_random_uuid() NOT NULL,
    "scan_result_id" UUID REFERENCES "scan_results"("id") ON DELETE CASCADE,
    "level" VARCHAR(10) NOT NULL,
    "message" TEXT,
    "notified_via" JSONB,
    "notified_at" TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP,
    "acknowledged" BOOLEAN DEFAULT FALSE,
    "acknowledged_by" VARCHAR(100),
    "acknowledged_at" TIMESTAMPTZ,
    PRIMARY KEY ("id")
);
CREATE INDEX "ix_alerts_webshield_scan_result_id" ON "alerts_webshield" ("scan_result_id");

CREATE TABLE "backup_log" (
    "id" SERIAL NOT NULL,
    "filename" TEXT NOT NULL UNIQUE,
    "size_bytes" INTEGER,
    "status" VARCHAR(20),
    "error" TEXT,
    "created_at" TIMESTAMPTZ DEFAULT NOW() NOT NULL,
    PRIMARY KEY ("id")
);

CREATE TABLE config_state (
    singleton BOOLEAN PRIMARY KEY DEFAULT true CHECK (singleton),
    revision BIGINT NOT NULL DEFAULT 1 CHECK (revision > 0)
);
INSERT INTO config_state (singleton) VALUES (true);
CREATE TABLE audit_events (
    id BIGSERIAL PRIMARY KEY,
    actor TEXT NOT NULL,
    action TEXT NOT NULL,
    object_id TEXT NOT NULL,
    details JSONB NOT NULL DEFAULT '{}',
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE monitor_lifecycle_events (
    id BIGSERIAL PRIMARY KEY,
    domain_id UUID NOT NULL,
    generation BIGINT NOT NULL,
    effective_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    schedule_revision BIGINT NOT NULL DEFAULT 1,
    config_revision BIGINT NOT NULL DEFAULT 1,
    action TEXT NOT NULL DEFAULT 'legacy-import',
    is_active BOOLEAN NOT NULL,
    in_use BOOLEAN NOT NULL,
    retired BOOLEAN NOT NULL,
    interval_seconds INTEGER,
    actor TEXT NOT NULL
);
CREATE INDEX lifecycle_domain_time ON monitor_lifecycle_events(domain_id, effective_at);

