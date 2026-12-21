\set ON_ERROR_STOP on
-- Run as the same cluster administrator, in appmon_restore_template only.
DO $$ BEGIN
    IF current_database() <> 'appmon_restore_template' THEN
        RAISE EXCEPTION 'Connect to appmon_restore_template';
    END IF;
END $$;
CREATE EXTENSION IF NOT EXISTS timescaledb WITH SCHEMA public;
SELECT format('ALTER SCHEMA public OWNER TO %I',current_user) \gexec
REVOKE CREATE ON SCHEMA public FROM PUBLIC;
GRANT USAGE, CREATE ON SCHEMA public TO appmon_migrator WITH GRANT OPTION;
GRANT USAGE, CREATE ON SCHEMA public TO appmon_recovery;
GRANT USAGE ON SCHEMA public TO appmon_runtime;
CREATE SCHEMA IF NOT EXISTS appmon_restore_control;
REVOKE ALL ON SCHEMA appmon_restore_control FROM PUBLIC;
GRANT USAGE ON SCHEMA appmon_restore_control TO appmon_recovery,appmon_migrator;

CREATE OR REPLACE FUNCTION appmon_restore_control.set_restoring(enabled boolean)
RETURNS void LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $$
BEGIN
    IF session_user <> 'appmon_recovery'
       OR current_database() !~ '^appmon_restore_[a-z0-9_]+$'
       OR current_database() = 'appmon_restore_template'
       OR NOT EXISTS (SELECT FROM pg_database WHERE datname=current_database()
                      AND datdba IN ('appmon_recovery'::regrole,'appmon_migrator'::regrole))
       OR NOT EXISTS (
           SELECT FROM pg_proc p
           JOIN pg_depend d ON d.classid='pg_proc'::regclass AND d.objid=p.oid AND d.deptype='e'
           JOIN pg_extension e ON e.oid=d.refobjid AND e.extname='timescaledb'
           WHERE p.oid=CASE WHEN enabled THEN 'public.timescaledb_pre_restore()'::regprocedure
                            ELSE 'public.timescaledb_post_restore()'::regprocedure END
             AND p.proowner=current_user::regrole
       ) THEN
        RAISE EXCEPTION 'Restore control requires an isolated destination' USING ERRCODE='42501';
    END IF;
    IF enabled THEN
        PERFORM public.timescaledb_pre_restore();
    ELSE
        PERFORM public.timescaledb_post_restore();
    END IF;
END $$;
REVOKE ALL ON FUNCTION appmon_restore_control.set_restoring(boolean) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION appmon_restore_control.set_restoring(boolean) TO appmon_recovery,appmon_migrator;

CREATE OR REPLACE FUNCTION appmon_restore_control.seal_destination()
RETURNS void LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $$
DECLARE destination name := current_database();
BEGIN
    IF session_user <> 'appmon_recovery'
       OR destination !~ '^appmon_restore_[a-z0-9_]+$'
       OR destination = 'appmon_restore_template'
       OR NOT EXISTS (SELECT FROM pg_database WHERE datname=destination AND datdba='appmon_migrator'::regrole)
    THEN
        RAISE EXCEPTION 'Only a verified staging destination can be handed off' USING ERRCODE='42501';
    END IF;
    EXECUTE format('GRANT CONNECT ON DATABASE %I TO appmon_migrator,appmon_runtime',destination);
    EXECUTE format('REVOKE ALL ON DATABASE %I FROM appmon_recovery',destination);
    EXECUTE format('ALTER DATABASE %I OWNER TO appmon_database_owner',destination);
END $$;
REVOKE ALL ON FUNCTION appmon_restore_control.seal_destination() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION appmon_restore_control.seal_destination() TO appmon_recovery,appmon_migrator;

-- Extension configuration is restored only in databases cloned from this template.
SELECT format('GRANT USAGE ON SCHEMA %I TO appmon_recovery,appmon_migrator',n.nspname)
FROM pg_extension e CROSS JOIN LATERAL unnest(e.extconfig) id
JOIN pg_class c ON c.oid=id JOIN pg_namespace n ON n.oid=c.relnamespace
WHERE e.extname='timescaledb' GROUP BY n.nspname \gexec
SELECT format('GRANT SELECT, INSERT, UPDATE, DELETE ON %I.%I TO appmon_recovery,appmon_migrator',n.nspname,c.relname)
FROM pg_extension e CROSS JOIN LATERAL unnest(e.extconfig) id
JOIN pg_class c ON c.oid=id JOIN pg_namespace n ON n.oid=c.relnamespace
WHERE e.extname='timescaledb' \gexec
GRANT USAGE ON SCHEMA _timescaledb_internal TO appmon_recovery,appmon_migrator,appmon_runtime;

GRANT CREATE ON SCHEMA _timescaledb_internal TO appmon_migrator WITH GRANT OPTION;
-- Physical NetWatch chunks are recreated in this staging schema by pg_restore.
GRANT CREATE ON SCHEMA _timescaledb_internal TO appmon_recovery;
