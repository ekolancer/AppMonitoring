CREATE TABLE monitor_result_revision (
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    revision bigint NOT NULL DEFAULT 0,
    reset_revision bigint NOT NULL DEFAULT 0,
    min_revision bigint GENERATED ALWAYS AS (GREATEST(reset_revision, revision-4096)) STORED
);
INSERT INTO monitor_result_revision(singleton) VALUES (true);

-- Keep only the most recent change per domain, including names no longer visible.
CREATE TABLE monitor_result_changes (
    domain varchar(255) PRIMARY KEY,
    revision bigint NOT NULL
);
CREATE INDEX monitor_result_changes_revision ON monitor_result_changes(revision);

CREATE FUNCTION mark_monitor_result_change(changed_domain text) RETURNS void
LANGUAGE plpgsql AS $$
DECLARE
    next_revision bigint;
    floor_revision bigint;
BEGIN
    -- This lock is taken by deferred triggers after the observation and lifecycle writes.
    -- Readers therefore cannot advance past a revision belonging to an uncommitted writer.
    UPDATE monitor_result_revision r SET revision=r.revision+1
        WHERE singleton RETURNING r.revision,r.min_revision INTO STRICT next_revision,floor_revision;
    INSERT INTO monitor_result_changes(domain,revision) VALUES(changed_domain,next_revision)
        ON CONFLICT(domain) DO UPDATE SET revision=excluded.revision;
    IF next_revision % 64 = 0 THEN
        DELETE FROM monitor_result_changes WHERE revision <= floor_revision;
    END IF;
END;
$$;

CREATE FUNCTION track_monitor_domain_result() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF OLD.managed AND OLD.retired_at IS NULL THEN
            PERFORM mark_monitor_result_change(OLD.domain);
        END IF;
    ELSIF TG_OP = 'INSERT' THEN
        IF NEW.managed AND NEW.retired_at IS NULL THEN
            PERFORM mark_monitor_result_change(NEW.domain);
        END IF;
    ELSE
        IF OLD.managed AND OLD.retired_at IS NULL
            AND (OLD.domain <> NEW.domain OR NOT NEW.managed OR NEW.retired_at IS NOT NULL) THEN
            PERFORM mark_monitor_result_change(OLD.domain);
        END IF;
        IF NEW.managed AND NEW.retired_at IS NULL THEN
            PERFORM mark_monitor_result_change(NEW.domain);
        END IF;
    END IF;
    RETURN NULL;
END;
$$;

CREATE CONSTRAINT TRIGGER track_monitor_domain_result_membership
    AFTER INSERT OR DELETE ON monitored_domains DEFERRABLE INITIALLY DEFERRED
    FOR EACH ROW EXECUTE FUNCTION track_monitor_domain_result();
CREATE CONSTRAINT TRIGGER track_monitor_domain_result_update
    AFTER UPDATE ON monitored_domains DEFERRABLE INITIALLY DEFERRED
    FOR EACH ROW WHEN (
        (OLD.domain,OLD.generation,OLD.in_use,OLD.managed,OLD.retired_at)
        IS DISTINCT FROM
        (NEW.domain,NEW.generation,NEW.in_use,NEW.managed,NEW.retired_at)
    ) EXECUTE FUNCTION track_monitor_domain_result();

CREATE FUNCTION track_monitor_latest_result() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    changed_domain text;
BEGIN
    IF TG_OP = 'DELETE' OR (TG_OP = 'UPDATE' AND OLD.domain_id <> NEW.domain_id) THEN
        SELECT domain INTO changed_domain FROM monitored_domains
            WHERE domain_id=OLD.domain_id AND managed AND retired_at IS NULL;
        IF FOUND THEN
            PERFORM mark_monitor_result_change(changed_domain);
        END IF;
    END IF;
    IF TG_OP <> 'DELETE' THEN
        SELECT domain INTO changed_domain FROM monitored_domains
            WHERE domain_id=NEW.domain_id AND managed AND retired_at IS NULL;
        IF FOUND THEN
            PERFORM mark_monitor_result_change(changed_domain);
        END IF;
    END IF;
    RETURN NULL;
END;
$$;

CREATE CONSTRAINT TRIGGER track_monitor_latest_result_change
    AFTER INSERT OR UPDATE OR DELETE ON monitor_latest_results DEFERRABLE INITIALLY DEFERRED
    FOR EACH ROW EXECUTE FUNCTION track_monitor_latest_result();

CREATE FUNCTION reset_monitor_result_revisions() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    UPDATE monitor_result_revision r SET revision=r.revision+1,reset_revision=r.revision+1
        WHERE singleton;
    DELETE FROM monitor_result_changes;
    RETURN NULL;
END;
$$;

CREATE TRIGGER reset_monitor_latest_result_revisions
    AFTER TRUNCATE ON monitor_latest_results
    FOR EACH STATEMENT EXECUTE FUNCTION reset_monitor_result_revisions();
