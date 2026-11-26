"""Check document structure/traceability and design arithmetic, not runtime correctness."""
from collections import Counter
import csv
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path
import re
import subprocess

phase = Path(__file__).resolve().parents[1]
repo = phase.parents[2]
source_manifest = json.loads((phase.parent / 'phase-0/evidence/source-manifest.json').read_text())
source_repo = Path(source_manifest['source_root'])
constraints = json.loads((phase / 'design-constraints.json').read_text())
requirements = set(constraints['requirements'])
tests = list(csv.DictReader((phase / 'test-matrix.csv').open()))
features = list(csv.DictReader((phase / 'feature-traceability.csv').open()))
baseline_features = list(csv.DictReader((phase.parent / 'phase-0/feature-parity.csv').open()))
api = list(csv.DictReader((phase / 'api-migration-map.csv').open()))
baseline_api = list(csv.DictReader((phase.parent / 'phase-0/endpoint-inventory.csv').open()))
methods = {'GET','POST','PUT','PATCH','DELETE','HEAD','OPTIONS'}
app_ops = {(r['method'],r['backend_path']) for r in baseline_api if r['method'] in methods and not r['backend_path'] in {'/openapi.json','/docs','/docs/oauth2-redirect','/redoc','/metrics'}}
target_ops = {(r['existing_method'],r['existing_backend_path']) for r in api}
assert len(app_ops) == 69 and target_ops == app_ops and len(api) == 69
assert len({r['id'] for r in api}) == 69
assert set(r['decision'] for r in api) <= {'preserve','change','adapter','deprecate'}
assert len(tests) == 60 and len({r['test_id'] for r in tests}) == 60
assert all(r['status'] == 'planned' for r in tests)
covered=set()
for row in tests:
    for req in row['requirement_ids'].split(';'):
        assert req in requirements, req
        covered.add(req)
assert covered == requirements
assert len(features) == 45
assert {f['feature_id'] for f in features} == {f['feature_id'] for f in baseline_features}
for row in features:
    assert set(row['requirement_ids'].split(';')) <= requirements
    assert set(row['planned_test_ids'].split(';')) <= {r['test_id'] for r in tests}
    assert (phase/row['design_document']).exists()
assert sum(constraints['memory_budget_mib_assuming_4096'].values()) == 4096
assert sum(constraints['disk_budget_gb_decimal'].values()) == 100
c=constraints['concurrency']; d=constraints['deadlines']; a=constraints['admission']
assert c['scheduled_probe_reserved']+c['low_priority_manual_security_shared']==c['target_probe_tcp_total_single_executor']==16
assert c['manual_active_within_monitoring']<=c['monitoring_logical_total']==8
assert d['logical_network_seconds']+d['commit_seconds']<d['lease_seconds']
assert d['heartbeat_seconds']<d['lease_seconds'] and d['shutdown_drain_seconds']<d['container_grace_min_seconds']
assert a['bulk_50_global_rows']==a['max_domains_per_request']+1==51
assert a['bulk_50_global_rows']<=a['global_nonterminal_rows_including_parents_children']==100
assert a['bulk_50_manual_top_level_slots']==1<=a['manual_top_level_submissions']==20
assert constraints['sla']['freshness_intervals']*constraints['user_inputs']['interval_seconds']==constraints['sla']['default_freshness_seconds']==120
assert constraints['user_inputs']['domain_count']*1440==72000
json_examples=0
for p in phase.glob('*.md'):
    text=p.read_text()
    assert text.count('```')%2==0, str(p)
    for snippet in re.findall(r'```json\s*\n(.*?)```',text,re.S):
        json.loads(snippet);json_examples+=1
    for req in re.findall(r'\bFR-[A-Z]+\b',text):
        assert req in requirements, (p,req)
# The report's own existence is part of the index, so reserve it before link validation.
report_path=phase/'evidence/design-validation.json'
report_path.write_text('{}\n')
for p in list(phase.rglob('*.md'))+[phase.parent/'README.md',phase.parent/'implementation-plan.md']:
    for dest in re.findall(r'\]\(([^)]+)\)',p.read_text()):
        dest=dest.strip('<>').split('#')[0]
        if not dest or dest.startswith(('http://','https://','mailto:','codex:')):
            continue
        assert (p.parent/dest).exists(), (str(p),dest)
for relative,digest in source_manifest['files'].items():
    assert hashlib.sha256((source_repo/relative).read_bytes()).hexdigest()==digest, relative
code_diff=subprocess.run(['git','diff','--exit-code','--','backend','frontend','docker-compose.yml','docker-compose.prod.yml'],cwd=source_repo,capture_output=True)
assert code_diff.returncode==0
report={
 'status':'pass-document-consistency-checks',
 'scope':'Fase1 design only; no Rust/runtime test or benchmark result',
 'source_commit':source_manifest['commit'],
 'checked_utc':datetime.now(timezone.utc).isoformat(),
 'requirements':len(requirements),'planned_tests':len(tests),'baseline_features_mapped':len(features),'baseline_application_operations_mapped':len(api),
 'api_decisions':dict(Counter(r['decision'] for r in api)),
 'json_examples_parsed':json_examples,
 'checks':['local Markdown links','balanced code fences','unique test/feature/API IDs','all69 endpoint set equality','all45 feature ID equality','13requirement test coverage','all feature test references','RAM/storage budget arithmetic','concurrency/deadline/admission/freshness invariants','existing source hashes unchanged','empty existing application source diff'],
 'capacity_arithmetic':{'normal_theoretical_checks_per_minute_at6s':8*60/6,'network_only_upper_bound_at20s':8*60/20,'upper_bound_with5s_commit':8*60/25,'required_checks_per_minute':50},
 'limitations':['Design check does not prove implementation correctness','All60targettests are planned,not executed','Fase0existing116pass not rerun for docs-only change','No liveDB/schema/runtimeREA capture/performance benchmark','No phase2appfoundation initialized']}
report_path.write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps({k:v for k,v in report.items() if k in {'status','requirements','planned_tests','baseline_features_mapped','baseline_application_operations_mapped','api_decisions','json_examples_parsed','capacity_arithmetic'}}))
