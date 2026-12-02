"""Count original COPY rows without retaining data values; history parents come from DDL."""
from pathlib import Path
import argparse,datetime,gzip,hashlib,json,re
p=argparse.ArgumentParser();p.add_argument('--backup',type=Path,required=True);a=p.parse_args();out=Path(__file__).parent
counts={};active=None;created=None;history_tables=set()
with gzip.open(a.backup,'rt') as f:
 for line in f:
  if active:
   if line.rstrip('\r\n')=='\\.':active=None
   else:counts[active]+=1
   continue
  ddl=re.match(r'^CREATE TABLE (\S+) \(',line)
  if ddl:created=ddl.group(1)
  if re.search(r'INHERITS \(public\.check_history\)',line):history_tables.add(created)
  copy=re.match(r'^COPY ([a-z_][a-z_0-9]*\.[a-z_][a-z_0-9]*) \(.*\) FROM stdin;',line)
  if copy:active=copy.group(1);assert active not in counts;counts[active]=0
assert history_tables and history_tables<=counts.keys()
r=json.loads((out/'import-reconciliation.json').read_text());i=json.loads((out/'import-results.json').read_text())
metadata={name.split('.')[1]:n for name,n in counts.items() if name.startswith('public.') and name not in ['public.app_config','public.check_history']}
checks={name:r['table_proofs'][name]['count']==n for name,n in metadata.items()};checks['config_original_count']=counts['public.app_config']==r['source_config_rows']
raw=sum(counts[name] for name in history_tables)+counts['public.check_history'];checks['raw_history_count']=raw==i['raw_visible_history'];checks['complete_history_sum']=raw+i['recovered_compressed_rows']==i['full_history_rows'];checks['backup_identity']=hashlib.sha256(a.backup.read_bytes()).hexdigest()==i['backup_sha256'];assert all(checks.values()),checks
value={'status':'PASS_INDEPENDENT_RAW_COPY_COUNTS','at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'backup_sha256':i['backup_sha256'],'metadata_table_counts':metadata,'original_config_rows':counts['public.app_config'],'history_child_tables_from_original_ddl':len(history_tables),'raw_uncompressed_history_copy_rows':raw,'recovered_compressed_history_rows':i['recovered_compressed_rows'],'full_history_rows':i['full_history_rows'],'checks':checks,'scope':'Direct original SQL COPY counts compared with source/export/import; DDL separates raw history from materialized CAGG chunks; compressed content verified separately by official decompressor and reconciliation; no data values retained'}
(out/'import-independent-copy-counts.json').write_text(json.dumps(value,indent=2)+'\n');print(value['status'],len(metadata),'metadata tables; full history',value['full_history_rows'])
