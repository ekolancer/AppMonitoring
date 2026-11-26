from pathlib import Path
import csv,hashlib,json,re
root=Path(__file__).resolve().parents[4]
evidence=Path(__file__).parent
source=root.parent/'NetWatch'
if not (source/'docs/migration/phase-0/evidence/source-manifest.json').exists():source=Path('/Users/yodhi/Project Odin/NetWatch')
baseline=json.loads((source/'docs/migration/phase-0/evidence/source-manifest.json').read_text())['files']
for name,digest in baseline.items():assert hashlib.sha256((source/name).read_bytes()).hexdigest()==digest,name
snapshot=json.loads((root/'docs/migration/phase-2/frontend-origin.json').read_text())
for item in snapshot['files']:assert hashlib.sha256((root/item['path']).read_bytes()).hexdigest()==item['sha256'],item['path']
from collections import defaultdict
columns=defaultdict(set)
for row in csv.DictReader((evidence/'schema-columns.csv').open()):columns[row['table_name']].add(row['column_name'])
spec=json.loads((root/'backend/src/import-schema.json').read_text());source_columns=sum(len(t['columns']) for t in spec)
for table in spec:assert {c['name'] for c in table['columns']} <= columns[table['name']],table['name']
api=json.loads((root/'docs/migration/phase-3/openapi.json').read_text())
assert sum(len(ops) for ops in api['paths'].values())==17
for reference in re.findall(r'"\$ref": "#/components/schemas/([^"/]+)"',json.dumps(api)):assert reference in api['components']['schemas']
for report in ['runtime-results.json','compose-results.json']:
 data=json.loads((evidence/report).read_text());assert all(value is not False for value in data.values())
summary={}
for filename in ['tests.log','database-tests.log']:
 log=(evidence/filename).read_text();assert 'test result: FAILED' not in log
 results=re.findall(r'test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored',log)
 assert results
 summary[filename]={'passed':sum(int(r[0]) for r in results),'failed':sum(int(r[1]) for r in results),'ignored':sum(int(r[2]) for r in results)}
assert summary['tests.log']['passed']==26 and summary['database-tests.log']['passed']==4
for filename in ['clippy.log','fmt.log']:assert 'error:' not in (evidence/filename).read_text()
assert 'DONE' in (evidence/'image-build.log').read_text()
report={'status':'PASS','source_tables':len(spec),'source_columns_present':source_columns,'legacy_source_files_unchanged':len(baseline),'frontend_snapshot_unchanged':len(snapshot['files']),'openapi_operations':17,'tests':summary,'runtime_and_compose':True}
(evidence/'artifact-validation.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
