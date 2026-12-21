\set ON_ERROR_STOP on
-- Run as the cluster administrator in the installation database.
DO $$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname='appmon_database_owner') THEN
        CREATE ROLE appmon_database_owner NOLOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
    END IF;
    IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname='appmon_runtime') THEN
        CREATE ROLE appmon_runtime LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
    END IF;
    IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname='appmon_migrator') THEN
        CREATE ROLE appmon_migrator LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
    END IF;
    IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname='appmon_recovery') THEN
        CREATE ROLE appmon_recovery LOGIN NOSUPERUSER CREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS NOINHERIT;
    END IF;
END $$;
ALTER ROLE appmon_runtime NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
ALTER ROLE appmon_migrator NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
ALTER ROLE appmon_recovery NOSUPERUSER CREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS NOINHERIT;
-- The migrator must be able to transfer ownership of the two refreshable views.
GRANT appmon_runtime TO appmon_migrator WITH INHERIT TRUE, SET TRUE;
GRANT appmon_migrator TO appmon_recovery WITH INHERIT FALSE, SET TRUE;
REVOKE CONNECT, TEMP ON DATABASE postgres FROM PUBLIC;
GRANT CONNECT ON DATABASE postgres TO appmon_recovery;
REVOKE CONNECT, TEMP ON DATABASE template1 FROM PUBLIC;
SELECT format('ALTER DATABASE %I OWNER TO appmon_database_owner',current_database()) \gexec
SELECT format('REVOKE ALL ON DATABASE %I FROM PUBLIC',current_database()) \gexec
SELECT format('GRANT CONNECT ON DATABASE %I TO appmon_runtime,appmon_migrator',current_database()) \gexec
SELECT format('REVOKE ALL ON DATABASE %I FROM appmon_recovery',current_database()) \gexec
REVOKE CREATE ON SCHEMA public FROM PUBLIC;
GRANT USAGE, CREATE ON SCHEMA public TO appmon_migrator WITH GRANT OPTION;
GRANT USAGE ON SCHEMA public TO appmon_runtime;
-- These schemas are created by the standard TimescaleDB image.
SELECT format('GRANT USAGE ON SCHEMA %I TO appmon_migrator,appmon_runtime', nspname)
FROM pg_namespace WHERE nspname IN ('_timescaledb_internal','_timescaledb_catalog','_timescaledb_config') \gexec
SELECT 'GRANT CREATE ON SCHEMA _timescaledb_internal TO appmon_migrator WITH GRANT OPTION'
WHERE to_regnamespace('_timescaledb_internal') IS NOT NULL \gexec
-- Transfer application objects on an existing installation, leaving extension ownership alone.
SELECT format('ALTER %s %I.%I OWNER TO appmon_migrator',
              CASE WHEN c.relkind='m' OR c.relname IN ('check_history_hourly','check_history_daily') THEN 'MATERIALIZED VIEW'
                   WHEN c.relkind='v' THEN 'VIEW' WHEN c.relkind='S' THEN 'SEQUENCE' ELSE 'TABLE' END, n.nspname,c.relname)
FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace
WHERE n.nspname='public' AND c.relkind IN ('r','p','v','m','S')
  AND NOT EXISTS (SELECT FROM pg_depend d WHERE d.classid='pg_class'::regclass AND d.objid=c.oid AND d.deptype IN ('e','a','i'))
ORDER BY CASE c.relkind WHEN 'S' THEN 3 WHEN 'm' THEN 2 ELSE 1 END \gexec
SELECT format('ALTER ROUTINE %I.%I(%s) OWNER TO appmon_migrator',
              n.nspname,p.proname,pg_get_function_identity_arguments(p.oid))
FROM pg_proc p JOIN pg_namespace n ON n.oid=p.pronamespace
WHERE n.nspname='public' AND p.prokind IN ('f','p')
  AND NOT EXISTS (SELECT FROM pg_depend d WHERE d.classid='pg_proc'::regclass AND d.objid=p.oid AND d.deptype='e')
\gexec
-- A no-login owner can appear in trusted NetWatch archive metadata.
SELECT 'CREATE ROLE netwatch NOLOGIN' WHERE NOT EXISTS (SELECT FROM pg_roles WHERE rolname='netwatch') \gexec
SELECT 'CREATE DATABASE appmon_restore_template TEMPLATE template1 IS_TEMPLATE true'
WHERE NOT EXISTS (SELECT FROM pg_database WHERE datname='appmon_restore_template') \gexec
REVOKE ALL ON DATABASE appmon_restore_template FROM PUBLIC;
