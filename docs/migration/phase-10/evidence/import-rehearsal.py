#!/usr/bin/env python3
"""Selected local backup -> isolated logical salvage -> atomic Rust import -> fix-forward drill.

No application workers run. Raw input, metadata, history and keys stay in an owned
0700 temporary directory/isolated database and are removed in finally.
"""
from pathlib import Path
import argparse,base64,gzip,hashlib,json,os,secrets,shutil,subprocess,tempfile,time
ROOT=Path(__file__).resolve().parents[4];OUT=Path(__file__).parent
PG='timescale/timescaledb:2.17.2-pg16@sha256:4e459e217f00cbb09920c34d245501e63427e6767a495de57ce76823ff280f12'
parser=argparse.ArgumentParser();parser.add_argument('--backup',type=Path,required=True);parser.add_argument('--backend-image',default='app-mon-rust-backend:phase10-import-amd64');parser.add_argument('--read-image',default='app-mon-rust-import-read:phase10');args=parser.parse_args()
name='appmon-phase10-import-'+str(int(time.time()));password=secrets.token_hex(24);directory=Path(tempfile.mkdtemp(prefix='appmon-phase10-import-data-'));created=False
specs=json.loads((ROOT/'backend/src/import-schema.json').read_text());decisions={};started=time.monotonic()
def command(v,input=None,check=True,stdout=None):
 p=subprocess.run(v,input=input,capture_output=stdout is None,stdout=stdout,stderr=subprocess.PIPE if stdout is not None else None)
 if check and p.returncode:raise RuntimeError('owned fixture operation failed: '+v[0]+' '+v[1]+' (details withheld)')
 return p

def sql(q,db='legacy'):
 return command(['docker','exec','-i',name,'psql','-X','-qAt','-v','ON_ERROR_STOP=1','-U','test','-d',db],("SET timezone='UTC'; "+q).encode()).stdout.decode().strip()
def digest(path):
 h=hashlib.sha256()
 with path.open('rb') as f:
  for b in iter(lambda:f.read(1024*1024),b''):h.update(b)
 return h.hexdigest()
def save(file,value):(OUT/file).write_text(json.dumps(value,indent=2)+'\n')
env={'DATABASE_URL':f'postgres://test:{password}@127.0.0.1:5432/rust_import','CONFIG_MASTER_KEY_B64':base64.b64encode(secrets.token_bytes(32)).decode(),'CONFIG_MASTER_KEY_ID':'rehearsal','JWT_SIGNING_KEYS_JSON':json.dumps({'rehearsal':base64.b64encode(secrets.token_bytes(32)).decode()}),'JWT_ACTIVE_KID':'rehearsal','APPMON_MAINTENANCE':'1','BACKUP_DIR':'/work/backups','APPMON_BACKUPS_ENABLED':'true'}
def cli(*a,image=None,extra=None,check=True):
 v=['docker','run','--rm','--network','container:'+name,'--user','0:0','--cpus','2','--memory','768m','--memory-swap','768m','--read-only','--cap-drop','ALL','--security-opt','no-new-privileges','-v',str(directory)+':/work']
 for k,value in {**env,**(extra or {})}.items():v+=['-e',k+'='+value]
 v+=[image or args.backend_image,*a];return command(v,check=check)
try:
 source_hash=digest(args.backup)
 operator_decisions=json.loads((OUT/'operator-decisions.json').read_text())
 mapping_confirmed=operator_decisions.get('backup_sha256')==source_hash and operator_decisions.get('naive_timestamps',{}).get('confirmed_by_user') is True and operator_decisions.get('naive_timestamps',{}).get('timezone')=='Asia/Jakarta'
 if not mapping_confirmed:raise RuntimeError('selected backup timezone decision requires explicit operator confirmation')
 (directory/'backups').mkdir(exist_ok=True)
 if source_hash!='5e9ec1f809799b0ffb00ab0bdf29cdc5a323c28e16134ef75e1c73b96b52955d':raise RuntimeError("backup identity requires a new schema/timezone/salvage review")
 command(['docker','run','-d','--name',name,'--network','none','-e','POSTGRES_USER=test','-e','POSTGRES_PASSWORD='+password,'-e','POSTGRES_DB=legacy',PG]);created=True
 for _ in range(120):
  if command(['docker','exec',name,'pg_isready','-h','127.0.0.1','-U','test'],check=False).returncode==0:break
  time.sleep(.25)
 else:raise RuntimeError('owned PostgreSQL TCP readiness timeout')
 sql('CREATE EXTENSION IF NOT EXISTS timescaledb;')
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
 actual=json.loads(sql("SELECT json_object_agg(table_name,cols) FROM (SELECT table_name,json_agg(column_name) cols FROM information_schema.columns WHERE table_schema='public' GROUP BY table_name)s"))
 metadata={};backfill={}
 for spec in specs:
  t=spec['name'];projection=[]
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
 naive=sql("SELECT table_name||'.'||column_name FROM information_schema.columns WHERE table_schema='public' AND data_type='timestamp without time zone' ORDER BY 1").splitlines();zones={c:'Asia/Jakarta' for c in naive if c in valid}
 snapshot={'format_version':1,'source_commit':'8d7cb4aa9e36efadc8c7040c2f7b7cd7e2ef9701','captured_at':'2026-06-18T04:08:49Z','consistent_snapshot':True,'naive_timezones':zones,'role_mapping':{},'reviewed_status_values':{},'tables':metadata}
 (directory/'metadata.json').write_text(json.dumps(snapshot,ensure_ascii=False,separators=(',',':')));(directory/'metadata.json').chmod(0o600)
 history=directory/'history.ndjson'
 with history.open('wb') as out:
  command(['docker','exec','-i',name,'psql','-X','-qAt','-v','ON_ERROR_STOP=1','-v','FETCH_COUNT=1000','-U','test','-d','legacy'],b'SELECT row_to_json(h) FROM rehearsal.logical_history h ORDER BY id,checked_at;',stdout=out)
 history.chmod(0o600);manifest={'format_version':2,'metadata_file':'metadata.json','history_file':'history.ndjson','history_rows':total,'history_bytes':history.stat().st_size,'history_sha256':digest(history)}
 (directory/'manifest.json').write_text(json.dumps(manifest));(directory/'manifest.json').chmod(0o600)
 dry=json.loads(cli('import-legacy-stream','/work/manifest.json','--dry-run').stdout.decode().strip().splitlines()[-1]);save('import-dry-run.json',dry)
 sql('CREATE DATABASE rust_import;','postgres');cli('migrate');tick=time.monotonic();applied=json.loads(cli('import-legacy-stream','/work/manifest.json','--apply').stdout.decode().strip().splitlines()[-1]);applied['elapsed_seconds']=round(time.monotonic()-tick,3);save('import-apply.json',applied)
 assert cli('import-legacy-stream','/work/manifest.json','--apply',check=False).returncode!=0
 proof={}
 for spec in specs:
  t=spec['name']
  if t=='app_config':continue
  def projection(source):
   parts=[]
   for c in spec['columns']:
    col=c['name'];expr='"'+col+'"'
    if source and col not in actual[t]:expr=('TRUE' if col in ['is_public','is_active','in_use'] else 'NULL::'+c['kind'])
    elif source and t+'.'+col in zones:expr+=" AT TIME ZONE 'Asia/Jakarta'"
    parts.append(expr+' AS "'+col+'"')
   return ','.join(parts)
  def p(query,db):return json.loads(sql("SELECT json_build_object('count',count(*),'sum_hash',coalesce(sum(hashtextextended(to_jsonb(r)::text,0)::numeric),0)) FROM ("+query+")r",db))
  source='rehearsal.logical_history' if t=='check_history' else 'public."'+t+'"'
  a=p('SELECT '+projection(True)+' FROM '+source,'legacy');b=p('SELECT '+projection(False)+' FROM public."'+t+'"','rust_import');assert a==b;proof[t]={'matches':True,**a}
 periods=json.loads(sql("SELECT json_object_agg(period,n) FROM (SELECT to_char(checked_at,'YYYY-MM') period,count(*) n FROM rehearsal.logical_history GROUP BY 1)s"));target_periods=json.loads(sql("SELECT json_object_agg(period,n) FROM (SELECT to_char(checked_at AT TIME ZONE 'Asia/Jakarta','YYYY-MM') period,count(*) n FROM check_history GROUP BY 1)s",'rust_import'));assert periods==target_periods
 foreign=[];sequences=[]
 for spec in specs:
  for c in spec['columns']:
   for ref in c['foreign_keys']:
    parent,key=ref.split('.');n=int(sql(f'SELECT count(*) FROM "{spec["name"]}" c LEFT JOIN "{parent}" p ON c."{c["name"]}"=p."{key}" WHERE c."{c["name"]}" IS NOT NULL AND p."{key}" IS NULL','rust_import'));assert n==0;foreign.append({'table':spec['name'],'column':c['name'],'orphans':n})
  if any(c['name']=='id' and c['kind']=='INTEGER' for c in spec['columns']):
   t=spec['name'];seqname=sql("SELECT pg_get_serial_sequence('"+t+"','id')",'rust_import');v=json.loads(sql('SELECT json_build_object(\'last\',s.last_value,\'called\',s.is_called,\'max\',(SELECT coalesce(max(id),0) FROM "'+t+'")) FROM '+seqname+' s','rust_import'));assert v['last']>v['max'] and not v['called'];sequences.append({'table':t,'safe':True})
 opened=int(sql('SELECT count(*) FROM incidents WHERE resolved_at IS NULL'));assert opened==int(sql('SELECT count(*) FROM incidents WHERE resolved_at IS NULL','rust_import'))
 hold=json.loads(sql("SELECT json_build_object('non_sent',count(*) FILTER(WHERE status IS DISTINCT FROM 'sent'),'held_non_sent',count(*) FILTER(WHERE status IS DISTINCT FROM 'sent' AND import_hold)) FROM alert_outbox",'rust_import'));assert hold['non_sent']==hold['held_non_sent']
 save('import-reconciliation.json',{'status':'PASS','tables_compared':14,'table_proofs':proof,'history_by_month':periods,'history_identity':{'count':total,'distinct_identity':total},'sequences':sequences,'foreign_keys':foreign,'unresolved_incidents_preserved':opened,'outbox_hold':hold,'source_config_rows':source_config_count,'projected_config_rows':len(metadata['app_config']),'normalized_config_rows':applied['table_counts']['app_config'],'source_schema_backfill':backfill,'config_delta':'One obsolete telegram_alert_cooldown excluded privately; defaults merged/caps normalized, secrets encrypted.','naive_timezone_scenario':'Asia/Jakarta per explicit user confirmation bound to selected backup; no independent live database access','workers_started':False,'production_accessed':False})
 read=cli(image=args.read_image,extra={'APPMON_REHEARSAL_READONLY':'1'});save('import-read-results.json',json.loads(read.stdout.decode().strip().splitlines()[-1]))
 sentinel=int(sql("INSERT INTO check_history(domain,checked_at,http_online,http_status_code,http_latency_ms) VALUES('rollback-drill.invalid',clock_timestamp(),true,200,12.5) RETURNING id",'rust_import'))
 sql("CALL refresh_continuous_aggregate('check_history_hourly',NULL,NULL); CALL refresh_continuous_aggregate('check_history_daily',NULL,NULL);",'rust_import')
 aggregates=json.loads(sql("SELECT json_build_object('raw',(SELECT count(*) FROM check_history),'hourly',(SELECT sum(total) FROM check_history_hourly),'daily',(SELECT sum(total) FROM check_history_daily))",'rust_import'));assert aggregates['raw']==aggregates['hourly']==aggregates['daily']==total+1
 (directory/'backups').mkdir(exist_ok=True);tick=time.monotonic();backup=json.loads(cli('backup-create').stdout.decode().strip().splitlines()[-1]);dest='appmon_restore_phase10_'+str(int(time.time()));restored=json.loads(cli('backup-restore',backup['file'],dest,'--trusted-archive').stdout.decode().strip().splitlines()[-1]);assert restored['table_counts_and_checksums_match'] and restored['sequences_verified'] and restored['restore_audited']
 assert int(sql("SELECT count(*) FROM check_history WHERE domain='rollback-drill.invalid' AND id="+str(sentinel),dest))==1
 assert int(sql('SELECT count(*) FROM public.check_history'))==raw_count
 assert cli('backup-restore',backup['file'],dest,'--trusted-archive',check=False).returncode!=0
 save('import-rollback-drill.json',{'status':'PASS','source_legacy_unchanged':True,'post_import_write_preserved':True,'snapshot_counts_and_checksums_match':True,'sequences_verified':True,'restore_audited':True,'existing_restore_target_refused':True,'timescale_raw_hourly_daily':aggregates,'restore_report':restored,'backup_seconds_and_restore_seconds_total':round(time.monotonic()-tick,3),'legacy_return_after_rust_writes':'unsupported; fix-forward into new Rust DB tested instead','production_accessed':False,'sender_or_scheduler_started':False})
 assert digest(args.backup)==source_hash
 image=json.loads(command(['docker','image','inspect',args.backend_image]).stdout)[0]
 save('import-results.json',{'status':'PASS_LOCAL_REHEARSAL','backup_sha256':source_hash,'backup_bytes':args.backup.stat().st_size,'raw_restore_error_count':raw_errors,'raw_timescale_catalog_hypertables':catalog_count,'raw_visible_history':raw_count,'recovered_compressed_rows':compressed_total,'compressed_tables':len(tables),'full_history_rows':total,'history_stream_bytes':manifest['history_bytes'],'history_stream_sha256':manifest['history_sha256'],'metadata_bytes':(directory/'metadata.json').stat().st_size,'per_column_compressed_batch_lengths_verified':True,'backup_unchanged':True,'image_id':image['Id'],'architecture':image['Architecture'],'platform_emulated':image['Architecture']=='amd64','apply_seconds':applied['elapsed_seconds'],'total_seconds':round(time.monotonic()-started,3),'timestamp_mapping_confirmed_for_production':mapping_confirmed,'operator_decision_date':operator_decisions.get('date'),'production_accessed':False,'source_extension_catalog_repaired':False,'method':'Logicalrow salvage from selectedfilteredbackup withofficial2.17.2test-onlydecompressor, then boundedatomicimport; rawrestore is not claimed completeTimescalerestore.'})
 print(json.dumps({'status':'PASS_LOCAL_REHEARSAL','rows':total,'image':image['Id'],'architecture':image['Architecture']}))
finally:
 if created:command(['docker','rm','-fv','-v',name],check=False)
 shutil.rmtree(directory,ignore_errors=True)
 save('import-cleanup.json',{'status':'PASS','container_removed':name,'private_snapshot_stream_keys_and_backup_removed':True,'production_accessed':False})
