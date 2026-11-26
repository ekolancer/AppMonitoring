from pathlib import Path
import ast,csv,hashlib,json,re
root=Path(__file__).resolve().parents[4];evidence=Path(__file__).parent
source=root.parent/'NetWatch'
if not (source/'backend/models.py').exists():source=Path('/Users/yodhi/Project Odin/NetWatch')
baseline=json.loads((source/'docs/migration/phase-0/evidence/source-manifest.json').read_text())['files']
for name,digest in baseline.items():assert hashlib.sha256((source/name).read_bytes()).hexdigest()==digest,name
snapshot=json.loads((root/'docs/migration/phase-2/frontend-origin.json').read_text())
for item in snapshot['files']:assert hashlib.sha256((root/item['path']).read_bytes()).hexdigest()==item['sha256'],item['path']
columns={}
for row in csv.DictReader((evidence/'schema-columns.csv').open()):columns.setdefault(row['table_name'],set()).add(row['column_name'])
spec=json.loads((root/'backend/src/import-schema.json').read_text())
for table in spec:assert {c['name'] for c in table['columns']}<=columns[table['name']],table['name']
api=json.loads((root/'docs/migration/phase-4/openapi.json').read_text());assert sum(len(x) for x in api['paths'].values())==28
for ref in re.findall(r'"\$ref": "#/components/schemas/([^"/]+)"',json.dumps(api)):assert ref in api['components']['schemas'],ref
legacy_fields={}
for node in ast.parse((source/'backend/models.py').read_text()).body:
 if isinstance(node,ast.ClassDef) and node.name in ['HTTPResult','SSLResult','DomainCheckResult']:
  fields=[item.target.id for item in node.body if isinstance(item,ast.AnnAssign)]
  assert set(fields)<=api['components']['schemas'][node.name]['properties'].keys(),node.name
  legacy_fields[node.name]=fields
summary=json.loads((evidence/'verification-results.json').read_text());assert summary['status']=='PASS'
for filename in ['tests.log','database-tests.log']:assert 'test result: FAILED' not in (evidence/filename).read_text()
assert summary['normal_passed']>=34 and summary['database_passed']>=8
compose=json.loads((evidence/'compose-results.json').read_text());assert all(v is not False for v in compose.values())
assert 'DONE' in (evidence/'image-build.log').read_text()
report={'status':'PASS','source_tables':len(spec),'source_columns_preserved':sum(len(t['columns']) for t in spec),'legacy_source_files_unchanged':len(baseline),'frontend_snapshot_files_unchanged':len(snapshot['files']),'openapi_operations':28,'legacy_public_dto_fields':{name:len(fields) for name,fields in legacy_fields.items()},'tests':summary,'compose_smoke':'PASS','docker_image':'PASS'}
(evidence/'artifact-validation.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
