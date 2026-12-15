#!/usr/bin/env python3
"""Restore a trusted NetWatch dump to owned databases; never overwrite the active DB."""
import datetime
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import urllib.parse
from zoneinfo import ZoneInfo

os.umask(0o077)
ROOT = Path(__file__).resolve().parent
PG_BIN = Path(os.environ.get('APPMON_PG_BIN_DIR', '/usr/lib/postgresql/16/bin'))
BASE = urllib.parse.urlsplit(os.environ['DATABASE_URL'])
BASE_ENV = dict(os.environ, PGHOST=BASE.hostname or 'db', PGPORT=str(BASE.port or 5432),
                PGUSER=urllib.parse.unquote(BASE.username or ''),
                PGPASSWORD=urllib.parse.unquote(BASE.password or ''),
                PGOPTIONS='-c statement_timeout=600000 -c lock_timeout=5000 -c timezone=UTC -c timescaledb.enable_bulk_decompression=off -c timescaledb.enable_decompression_sorted_merge=off')
BACKUPS = Path(os.environ['BACKUP_DIR'])
PHASES = ['restoring', 'preparing', 'importing', 'verifying', 'ready']

class RestoreError(Exception):
    pass

def write_json(path, value):
    temp = path.with_suffix('.tmp')
    with temp.open('w') as f:
        json.dump(value, f, separators=(',', ':'))
        f.flush()
        os.fsync(f.fileno())
    temp.replace(path)
    fd = os.open(path.parent, os.O_RDONLY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)

def run(cmd, database='postgres', stdout=None, timeout=1200, extra=None):
    env = dict(BASE_ENV, PGDATABASE=database, **(extra or {}))
    result = subprocess.run(cmd, env=env, stdout=stdout or subprocess.PIPE,
                            stderr=subprocess.PIPE, timeout=timeout)
    if result.returncode:
        raise RestoreError('RESTORE_COMMAND_FAILED')
    return result.stdout if stdout is None else b''

def sql(query, database='postgres', stdout=None):
    return run([str(PG_BIN/'psql'), '-X', '-qAt', '-v', 'ON_ERROR_STOP=1',
                '-v', 'FETCH_COUNT=1000', '-c', query], database, stdout).decode().strip()

def qname(value):
    if not re.fullmatch(r'[a-zA-Z_][a-zA-Z0-9_]*', value):
        raise RestoreError('RESTORE_SCHEMA_UNSUPPORTED')
    return '"' + value + '"'

def db_url(name):
    return urllib.parse.urlunsplit(BASE._replace(path='/' + name))

def backend(name, *args):
    data = run(['/usr/local/bin/app-mon-backend', *args], name,
               extra={'DATABASE_URL':db_url(name), 'APPMON_MAINTENANCE':'1',
                      'APPMON_UI_RESTORE_ENABLED':'false','APPMON_RESTORE_STAGING':'1'})
    lines = data.decode().strip().splitlines()
    return json.loads(lines[-1]) if lines else {}

def db_names(job_id):
    if not re.fullmatch(r'[0-9a-f-]{36}', job_id):
        raise RestoreError('RESTORE_JOB_INVALID')
    suffix = job_id.replace('-', '')
    return 'appmon_restore_legacy_' + suffix, 'appmon_restore_ui_' + suffix

def drop_owned(name, active):
    if name != active and re.fullmatch(r'appmon_restore_(legacy|ui)_[0-9a-f]{32}', name):
        sql('DROP DATABASE IF EXISTS ' + qname(name) + ' WITH (FORCE)')

def active_pointer():
    path = BACKUPS/'ui-active-database.json'
    return json.loads(path.read_text()) if path.exists() else {}

def recover():
    pending = BACKUPS/'netwatch-restore'/'pending.json'
    if not pending.exists():
        return
    try:
        job_id = json.loads(pending.read_text())['job_id']
    except (ValueError, KeyError):
        pending.unlink()
        return
    source, target = db_names(job_id)
    job = pending.parent/job_id
    job.mkdir(mode=0o700, exist_ok=True)
    state = json.loads((job/'status.json').read_text()) if (job/'status.json').exists() else {'job_id':job_id,'phase':'queued'}
    pointer = active_pointer()
    if pointer.get('database') == target:
        state['phase'] = 'completed'
        write_json(job/'status.json', state)
        drop_owned(source, pointer.get('database'))
        shutil.rmtree(job/'work', ignore_errors=True)
        (job/'upload.dump').unlink(missing_ok=True)
        pending.unlink()
    elif state['phase'] not in ['ready', 'failed']:
        state.update(phase='failed', error_code='RESTORE_INTERRUPTED')
        write_json(job/'status.json', state)
        drop_owned(source, pointer.get('database'))
        drop_owned(target, pointer.get('database'))
        shutil.rmtree(job/'work', ignore_errors=True)
        (job/'upload.dump').unlink(missing_ok=True)
        pending.unlink()
    elif state['phase'] == 'failed':
        pending.unlink()

def restore(job_id):
    source, target = db_names(job_id)
    job = BACKUPS/'netwatch-restore'/job_id
    state = json.loads((job/'status.json').read_text())
    def phase(value):
        state['phase'] = value
        write_json(job/'status.json', state)
    work = job/'work'
    work.mkdir(mode=0o700)
    ok = False
    try:
        if shutil.disk_usage(BACKUPS).free / shutil.disk_usage(BACKUPS).total < .20:
            raise RestoreError('RESTORE_DISK_LOW')
        phase('restoring')
        sql('CREATE DATABASE ' + qname(source) + ' TEMPLATE template0')
        sql('CREATE EXTENSION IF NOT EXISTS timescaledb', source)
        sql("DO $$ BEGIN IF NOT EXISTS(SELECT 1 FROM pg_roles WHERE rolname='netwatch') THEN CREATE ROLE netwatch NOLOGIN; END IF; END $$")
        sql('SELECT timescaledb_pre_restore()', source)
        run([str(PG_BIN/'pg_restore'), '--exit-on-error', '--no-owner', '--no-privileges',
             '--dbname', source, str(job/'upload.dump')], source)
        # Restoring mode hides compressed chunks. Disable every copied job before
        # re-enabling Timescale query hooks; no source retention or alert job may run.
        sql('UPDATE _timescaledb_config.bgw_job SET scheduled=false', source)
        sql('SELECT timescaledb_post_restore()', source)
        phase('preparing')
        physical = int(sql('SELECT count(*) FROM ONLY public.check_history', source))
        compressed_rows = 0
        chunks = json.loads(sql("SELECT coalesce(json_agg(json_build_object('schema',c.schema_name,'table',c.table_name,'compressed_schema',z.schema_name,'compressed_table',z.table_name)),'[]') FROM _timescaledb_catalog.chunk c JOIN _timescaledb_catalog.hypertable h ON h.id=c.hypertable_id LEFT JOIN _timescaledb_catalog.chunk z ON z.id=c.compressed_chunk_id WHERE h.schema_name='public' AND h.table_name='check_history' AND NOT c.dropped", source))
        for chunk in chunks:
            physical += int(sql('SELECT count(*) FROM ONLY '+qname(chunk['schema'])+'.'+qname(chunk['table']),source))
            if chunk['compressed_table']:
                n = int(sql('SELECT coalesce(sum(_ts_meta_count),0) FROM '+qname(chunk['compressed_schema'])+'.'+qname(chunk['compressed_table']),source))
                compressed_rows += n
                physical += n
        visible = int(sql('SELECT count(*) FROM public.check_history', source))
        if physical != visible:
            raise RestoreError('RESTORE_COMPRESSED_HISTORY_MISMATCH')

        specs = json.loads((ROOT/'import-schema.json').read_text())
        actual = json.loads(sql("SELECT json_object_agg(table_name,cols) FROM (SELECT table_name,json_agg(column_name) cols FROM information_schema.columns WHERE table_schema='public' GROUP BY table_name)s", source))
        metadata = {}
        counts = {}
        for spec in specs:
            table = spec['name']
            expected = {c['name'] for c in spec['columns']}
            if table not in actual or set(actual[table])-expected:
                raise RestoreError('RESTORE_SCHEMA_UNSUPPORTED')
            projection = []
            for column in spec['columns']:
                name = column['name']
                if name in actual[table]:
                    projection.append(qname(name))
                elif table == 'monitored_domains' and (column['nullable'] or name in ['is_public','is_active','in_use']):
                    projection.append(('TRUE' if name in ['is_public','is_active','in_use'] else 'NULL') + ' AS ' + qname(name))
                else:
                    raise RestoreError('RESTORE_SCHEMA_UNSUPPORTED')
            counts[table] = int(sql('SELECT count(*) FROM public.'+qname(table), source))
            metadata[table] = [] if table == 'check_history' else json.loads(sql("SELECT coalesce(json_agg(to_jsonb(t)),'[]') FROM (SELECT "+','.join(projection)+' FROM public.'+qname(table)+') t', source))
        metadata['app_config'] = [row for row in metadata['app_config'] if row['key'] != 'telegram_alert_cooldown']
        valid_zones = {t['name']+'.'+c['name'] for t in specs for c in t['columns'] if c['kind']=='TIMESTAMPTZ'}
        naive = sql("SELECT table_name||'.'||column_name FROM information_schema.columns WHERE table_schema='public' AND data_type='timestamp without time zone'", source).splitlines()
        zones = {col:'Asia/Jakarta' for col in naive if col in valid_zones}
        bounds = json.loads(sql("SELECT json_build_object('first',min(checked_at),'last',max(checked_at)) FROM check_history",source))
        def utc(value):
            dt = datetime.datetime.fromisoformat(value)
            if dt.tzinfo is None:
                dt = dt.replace(tzinfo=ZoneInfo('Asia/Jakarta'))
            return dt.astimezone(datetime.timezone.utc).isoformat()
        stamp = re.search(r'netwatch-backup-(\d{8})-(\d{6})\.dump$',state['filename'])
        captured = datetime.datetime.strptime(''.join(stamp.groups()),'%Y%m%d%H%M%S').replace(tzinfo=datetime.timezone.utc).isoformat() if stamp else utc(bounds['last'])
        data = {'format_version':1,'source_commit':'8d7cb4aa9e36efadc8c7040c2f7b7cd7e2ef9701',
                'captured_at':captured,'consistent_snapshot':True,'naive_timezones':zones,
                'role_mapping':{},'reviewed_status_values':{},'tables':metadata}
        write_json(work/'metadata.json', data)
        if (work/'metadata.json').stat().st_size > 50*1024*1024:
            raise RestoreError('RESTORE_METADATA_TOO_LARGE')
        history = work/'history.ndjson'
        with history.open('wb') as f:
            sql('SELECT row_to_json(h) FROM public.check_history h ORDER BY id,checked_at',source,f)
        if history.stat().st_size > 2*1024**3 or counts['check_history'] > 10000000:
            raise RestoreError('RESTORE_HISTORY_TOO_LARGE')
        digest = hashlib.sha256()
        with history.open('rb') as f:
            for chunk in iter(lambda:f.read(1048576),b''):
                digest.update(chunk)
        write_json(work/'manifest.json',{'format_version':2,'metadata_file':'metadata.json','history_file':'history.ndjson',
                   'history_rows':counts['check_history'],'history_bytes':history.stat().st_size,'history_sha256':digest.hexdigest()})
        phase('importing')
        sql('CREATE DATABASE ' + qname(target) + ' TEMPLATE template0')
        backend(target,'migrate')
        backend(target,'import-legacy-stream',str(work/'manifest.json'),'--dry-run')
        imported = backend(target,'import-legacy-stream',str(work/'manifest.json'),'--apply')
        phase('verifying')
        if int(sql('SELECT count(*) FROM check_history',target)) != counts['check_history']:
            raise RestoreError('RESTORE_HISTORY_MISMATCH')
        columns = ','.join(qname(c['name']) for c in specs[0]['columns'])
        with (work/'restored.ndjson').open('wb') as f:
            sql('SELECT row_to_json(h) FROM (SELECT '+columns+' FROM check_history ORDER BY id,checked_at) h',target,f)
        from history_integrity import compare_history
        compare_history(work,work/'restored.ndjson',ROOT/'import-schema.json')
        sql((ROOT/'legacy-latest-index.sql').read_text(),target)
        sql("UPDATE app_config SET value='false' WHERE key IN ('telegram_alerts_enabled','auto_backup_on_startup'); UPDATE config_state SET revision=revision+1",target)
        held = json.loads(sql("SELECT json_build_object('pending',count(*) FILTER(WHERE status IS DISTINCT FROM 'sent'),'held',count(*) FILTER(WHERE status IS DISTINCT FROM 'sent' AND import_hold)) FROM alert_outbox",target))
        if held['pending'] != held['held']:
            raise RestoreError('RESTORE_OUTBOX_MISMATCH')
        state['result']={'database':target,'history_rows':counts['check_history'],
                         'domains':counts['monitored_domains'],'users':counts['users'],
                         'first_checked_at':utc(bounds['first']), 'last_checked_at':utc(bounds['last']),
                         'history_content_verified':True,'pending_outbox_held':True,
                         'source_physical_history_rows':physical,'compressed_history_rows':compressed_rows,
                         'import_decisions':imported['decisions']}
        phase('ready')
        ok = True
    except Exception as error:
        import traceback
        (job/'error.private').write_text(traceback.format_exc())
        state['failed_step'] = state['phase']
        state.update(phase='failed', error_code=str(error) if isinstance(error,RestoreError) else 'RESTORE_FAILED')
        write_json(job/'status.json',state)
    finally:
        pointer = active_pointer()
        drop_owned(source,pointer.get('database'))
        if not ok:
            drop_owned(target,pointer.get('database'))
            # The supervising backend releases the reservation after this process exits.
        shutil.rmtree(work,ignore_errors=True)
        (job/'upload.dump').unlink(missing_ok=True)
    return 0 if ok else 1

if __name__=='__main__':
    if sys.argv[1:] == ['recover']:
        recover()
    elif len(sys.argv)==2:
        sys.exit(restore(sys.argv[1]))
    else:
        sys.exit(2)
