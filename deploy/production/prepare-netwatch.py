#!/usr/bin/env python3
"""Prepare a NetWatch archive in an owned offline fixture for Rust streaming import."""
from pathlib import Path
import argparse,base64,gzip,hashlib,json,os,secrets,shutil,subprocess,tempfile,time
ROOT=Path(__file__).resolve().parent;OUT=ROOT
PG='sha256:8b12100d9633f34465d87d96516757f35966087b10b8e97d9ebafdd7ebd1407e'
parser=argparse.ArgumentParser();parser.add_argument('--backup',type=Path,required=True);parser.add_argument('--output',type=Path,required=True);parser.add_argument('--naive-timezone',choices=['Asia/Jakarta','UTC'],required=True);parser.add_argument('--captured-at',required=True);args=parser.parse_args()
name='appmon-phase10-import-'+str(int(time.time()));password=secrets.token_hex(24);directory=Path(tempfile.mkdtemp(prefix='appmon-phase10-import-data-'));created=False
specs=json.loads((ROOT/'import-schema.json').read_text());decisions={};started=time.monotonic()
def command(v,input=None,check=True,stdout=None):
 p=subprocess.run(v,input=input,capture_output=stdout is None,stdout=stdout,stderr=subprocess.PIPE if stdout is not None else None)
 if check and p.returncode:
  raise RuntimeError('owned fixture operation failed: '+v[0]+' '+v[1]+' (details withheld)')
 return p

def sql(q,db='legacy'):
 return command(['docker','exec','-i',name,'psql','-X','-qAt','-v','ON_ERROR_STOP=1','-U','test','-d',db],("SET timezone='UTC'; SET timescaledb.enable_bulk_decompression=off; SET timescaledb.enable_decompression_sorted_merge=off; "+q).encode()).stdout.decode().strip()
def digest(path):
 h=hashlib.sha256()
 with path.open('rb') as f:
  for b in iter(lambda:f.read(1024*1024),b''):h.update(b)
 return h.hexdigest()
def save(file,value):(OUT/file).write_text(json.dumps(value,indent=2)+'\n')
try:
 source_hash=digest(args.backup)
 from datetime import datetime
 if datetime.fromisoformat(args.captured_at.replace('Z','+00:00')).utcoffset() is None:raise RuntimeError('capture time must include timezone')
 (directory/'backups').mkdir(exist_ok=True)
 legacy_gzip=args.backup.name.endswith('.sql.gz')
 if legacy_gzip and source_hash!='5e9ec1f809799b0ffb00ab0bdf29cdc5a323c28e16134ef75e1c73b96b52955d':raise RuntimeError('Unknown filtered SQL archive; use full NetWatch custom .dump backup')
 if not legacy_gzip:
  with args.backup.open('rb') as f:
   if f.read(5)!=b'PGDMP':raise RuntimeError('NetWatch custom dump expected')
 command(['docker','run','--platform','linux/amd64','-d','--name',name,'--network','none','-e','POSTGRES_USER=test','-e','POSTGRES_PASSWORD='+password,'-e','POSTGRES_DB=legacy',PG,'postgres','-c','timescaledb.max_background_workers=0']);created=True
 for _ in range(120):
  if command(['docker','exec',name,'pg_isready','-h','127.0.0.1','-U','test'],check=False).returncode==0:break
  time.sleep(.25)
 else:raise RuntimeError('owned PostgreSQL TCP readiness timeout')
 sql('CREATE EXTENSION IF NOT EXISTS timescaledb;')
 if legacy_gzip:
  with gzip.open(args.backup,'rb') as f:raw=f.read(128*1024*1024+1)
  if len(raw)>128*1024*1024:raise RuntimeError('reviewed SQL backup limit exceeded')
  restore=command(['docker','exec','-i',name,'psql','-X','-q','-U','test','-d','legacy'],raw,check=False)
  # --clean filtered SQL has expected absent-object errors. It is NOT treated as a complete Timescale restore.
  raw_errors=restore.stderr.count(b'ERROR:');del raw
  raw_count=int(sql('SELECT count(*) FROM public.check_history'))
  catalog_count=int(sql('SELECT count(*) FROM _timescaledb_catalog.hypertable'))
  sql("CREATE SCHEMA rehearsal; CREATE FUNCTION rehearsal.decompress_forward(_timescaledb_internal.compressed_data,ANYELEMENT) RETURNS TABLE(value ANYELEMENT) AS '$libdir/timescaledb-2.17.2','ts_compressed_data_decompress_forward' ROWS1000 LANGUAGE C IMMUTABLE PARALLEL SAFE;".replace('ROWS1000','ROWS 1000'))
  cols=json.loads(sql("SELECT json_agg(json_build_object('name',a.attname,'type',format_type(a.atttypid,a.atttypmod))) FROM pg_attribute a WHERE a.attrelid='public.check_history'::regclass AND a.attnum>0 AND NOT a.attisdropped"))
  compressed=json.loads(sql("SELECT json_agg(a.attname) FROM pg_attribute a WHERE a.attrelid='_timescaledb_internal.compress_hyper_4_32_chunk'::regclass AND a.atttypid='_timescaledb_internal.compressed_data'::regtype AND a.attnum>0 AND NOT a.attisdropped"))
  tables=sql("SELECT c.relname FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname='_timescaledb_internal' AND c.relname LIKE 'compress_hyper%' AND c.relkind='r' ORDER BY c.relname").splitlines()
  sql('CREATE TABLE rehearsal.logical_history (LIKE public.check_history); INSERT INTO rehearsal.logical_history SELECT * FROM public.check_history;')
  compressed_total=0
  for table in tables:
   expected=int(sql(f'SELECT coalesce(sum(_ts_meta_count),0) FROM _timescaledb_internal."{table}"'));compressed_total+=expected
   checks=' AND '.join(f'(c."{c["name"]}" IS NULL OR (SELECT count(*) FROM rehearsal.decompress_forward(c."{c["name"]}",NULL::{c["type"]}))=c._ts_meta_count)' for c in cols if c['name'] in compressed)
   assert sql(f'SELECT coalesce(bool_and({checks}),true) FROM _timescaledb_internal."{table}" c')=='t'
   srfs=','.join(f'rehearsal.decompress_forward(c."{c["name"]}",NULL::{c["type"]})' for c in cols if c['name'] in compressed)
   aliases=','.join('"'+c['name']+'"' for c in cols if c['name'] in compressed)
   selected=','.join(('d' if c['name'] in compressed else 'c')+'."'+c['name']+'"' for c in cols)
   sql(f'INSERT INTO rehearsal.logical_history SELECT {selected} FROM _timescaledb_internal."{table}" c,LATERAL ROWS FROM({srfs}) WITH ORDINALITY AS d({aliases},ord)')
  total=raw_count+compressed_total
  assert int(sql('SELECT count(*) FROM rehearsal.logical_history'))==total
  assert int(sql('SELECT count(DISTINCT(id,checked_at)) FROM rehearsal.logical_history'))==total
 else:
  runfile=directory/'netwatch.dump';shutil.copy2(args.backup,runfile)
  command(['docker','cp',str(runfile),name+':/tmp/netwatch.dump'])
  sql('CREATE ROLE netwatch NOLOGIN; SELECT timescaledb_pre_restore();')
  restored=command(['docker','exec',name,'pg_restore','--exit-on-error','--no-owner','--no-privileges','-U','test','-d','legacy','/tmp/netwatch.dump'])
  sql('SELECT timescaledb_post_restore();')
  raw_count=int(sql('SELECT count(*) FROM public.check_history'))
  catalog_count=int(sql('SELECT count(*) FROM _timescaledb_catalog.hypertable'))
  sql('CREATE SCHEMA rehearsal; CREATE TABLE rehearsal.logical_history AS SELECT * FROM public.check_history;')
  total=raw_count;compressed_total=0;tables=[];raw_errors=0
 actual=json.loads(sql("SELECT json_object_agg(table_name,cols) FROM (SELECT table_name,json_agg(column_name) cols FROM information_schema.columns WHERE table_schema='public' GROUP BY table_name)s"))
 metadata={};backfill={}
 for spec in specs:
  t=spec['name'];projection=[]
  if t not in actual:raise RuntimeError('required source table missing: '+t)
  if set(actual[t])-set(c['name'] for c in spec['columns']):raise RuntimeError('unreviewed extra source column')
  for c in spec['columns']:
   col=c['name']
   if col in actual[t]:projection.append('"'+col+'"')
   elif t=='monitored_domains' and (c['nullable'] or col in ['is_public','is_active','in_use']):
    value='TRUE' if col in ['is_public','is_active','in_use'] else 'NULL';projection.append(value+' AS "'+col+'"');backfill[t+'.'+col]=value
   else:raise RuntimeError('unreviewed missing source column')
  metadata[t]=[] if t=='check_history' else json.loads(sql(f'SELECT coalesce(json_agg(to_jsonb(t)),\'[]\') FROM (SELECT {",".join(projection)} FROM public."{t}") t'))
 source_config_count=len(metadata['app_config']);excluded=[r for r in metadata['app_config'] if r['key']=='telegram_alert_cooldown'];metadata['app_config']=[r for r in metadata['app_config'] if r['key']!='telegram_alert_cooldown']
 (directory/'excluded-config.json').write_text(json.dumps(excluded));(directory/'excluded-config.json').chmod(0o600)
 valid={t['name']+'.'+c['name'] for t in specs for c in t['columns'] if c['kind']=='TIMESTAMPTZ'}
 naive=sql("SELECT table_name||'.'||column_name FROM information_schema.columns WHERE table_schema='public' AND data_type='timestamp without time zone' ORDER BY 1").splitlines();zones={c:args.naive_timezone for c in naive if c in valid}
 snapshot={'format_version':1,'source_commit':'8d7cb4aa9e36efadc8c7040c2f7b7cd7e2ef9701','captured_at':args.captured_at,'consistent_snapshot':True,'naive_timezones':zones,'role_mapping':{},'reviewed_status_values':{},'tables':metadata}
 (directory/'metadata.json').write_text(json.dumps(snapshot,ensure_ascii=False,separators=(',',':')));(directory/'metadata.json').chmod(0o600)
 history=directory/'history.ndjson'
 with history.open('wb') as out:
  command(['docker','exec','-i',name,'psql','-X','-qAt','-v','ON_ERROR_STOP=1','-v','FETCH_COUNT=1000','-U','test','-d','legacy'],b'SELECT row_to_json(h) FROM rehearsal.logical_history h ORDER BY id,checked_at;',stdout=out)
 history.chmod(0o600);manifest={'format_version':2,'metadata_file':'metadata.json','history_file':'history.ndjson','history_rows':total,'history_bytes':history.stat().st_size,'history_sha256':digest(history)}
 (directory/'manifest.json').write_text(json.dumps(manifest));(directory/'manifest.json').chmod(0o600)

 destination=args.output.resolve()
 destination.mkdir(mode=0o700,exist_ok=False)
 for f in ['manifest.json','metadata.json','history.ndjson']:
  shutil.copy2(directory/f,destination/f)
 # Original backup stays at its supplied path; only the private normalized stream is emitted.
 if digest(args.backup)!=source_hash:raise RuntimeError('input changed during preparation')
 (destination/'prepare-report.json').write_text(json.dumps({'backup_sha256':source_hash,'backup_bytes':args.backup.stat().st_size,'history_rows':total,'history_sha256':manifest['history_sha256'],'format':'reviewed-legacy-gzip' if legacy_gzip else 'netwatch-custom','restored_history_visible':raw_count,'recovered_compressed_rows':compressed_total,'raw_restore_errors':raw_errors,'scalar_decompression':True,'captured_at':args.captured_at,'naive_timezone':args.naive_timezone,'source_table_counts':{t:len(v) if t!='check_history' else total for t,v in metadata.items()},'source_schema_backfill':backfill,'excluded_obsolete_config_rows':len(excluded)},indent=2))
 print(json.dumps({'rows':total,'history_sha256':manifest['history_sha256'],'backup_sha256':source_hash}))
finally:
 if created:command(['docker','rm','-fv','-v',name],check=False)
 shutil.rmtree(directory,ignore_errors=True)
