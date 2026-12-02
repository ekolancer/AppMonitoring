#!/usr/bin/env python3
"""Offline acceptance audit; raw failures remain mandatory even when host time jumps."""
import argparse,collections,datetime,hashlib,json,math,re,statistics,subprocess,sys
from pathlib import Path

def timestamp(value):
    value=re.sub(r'\.(\d+)(?=Z|[+-]\d{2}:\d{2}$)',lambda m:'.'+m[1].ljust(6,'0')[:6],value)
    return datetime.datetime.fromisoformat(value.replace('Z','+00:00'))

def percentile(values,p):
    values=sorted(values)
    return values[max(0,math.ceil(len(values)*p)-1)] if values else None

def terminal_jobs(rows):
    invalid=[r for r in rows if r.get('status') not in ('completed','failed') and not(r.get('status')=='cancelled' and r.get('error_code')=='COALESCED' and r.get('claim_count')==0 and r.get('started_at') is None)]
    return {'statuses':dict(collections.Counter(r.get('status','missing') for r in rows)),'invalid_job_ids':[r.get('job_id') for r in invalid],'pass':bool(rows) and not invalid}

def hashes(proof):
    expected={(r['node'],p):h for r in proof.get('expected',[]) for p,h in r.get('files',{}).items()}
    actual={(r['node'],r['file_path']):r['file_hash'] for r in proof.get('actual',[])}
    valid=lambda h:isinstance(h,str) and re.fullmatch('[0-9a-f]{64}',h) is not None
    expected_nodes={r['node'] for r in proof.get('expected',[])};actual_nodes=collections.Counter(r['node'] for r in proof.get('actual',[]));profile=expected_nodes==set(range(50)) and len(proof.get('expected',[]))==50 and all(len(r.get('files',{}))==10 for r in proof.get('expected',[])) and set(actual_nodes)==set(range(50)) and all(n==10 for n in actual_nodes.values())
    good=profile and len(expected)==500 and len(actual)==500 and len(proof.get('actual',[]))==500 and all(valid(h) for h in [*expected.values(),*actual.values()]) and expected==actual and not proof.get('errors')
    return {'expected_count':len(expected),'actual_count':len(actual),'matched_count':sum(actual.get(k)==h for k,h in expected.items()),'pass':good,'actual_hashes':list(actual.values())}

def classify_errors(events,rows):
    starts={};windows=[];pairs={'backend_sigkill_start':'backend_sigkill_end','db_stop_start':'db_stop_end'}
    for e in events:
        if e.get('event') in pairs:starts[e['event']]=e
        for a,b in pairs.items():
            if e.get('event')==b and a in starts:windows.append({'kind':a,'start':starts[a]['at'],'end':e['at']})
    result=[]
    for r in rows:
        t=timestamp(r['at']);matched=[w['kind'] for w in windows if timestamp(w['start'])-datetime.timedelta(seconds=10)<=t<=timestamp(w['end'])+datetime.timedelta(seconds=120)]
        result.append({**r,'classified_faults':matched})
    return windows,result

def audit(root):
    errors=[]
    def read(name,lines=False):
        try:
            raw=(root/name).read_text();return [json.loads(v) for v in raw.splitlines() if v.strip()] if lines else json.loads(raw)
        except (OSError,ValueError) as e:errors.append({'file':name,'error':type(e).__name__});return [] if lines else {}
    manifest=read('run-manifest.json');primary=read('pilot-results.json');samples=read('pilot-timeseries.jsonl',True);events=read('pilot-events.jsonl',True);api=read('pilot-api.jsonl',True);agent=read('agent50-results.json');health=read('agent50-final-summary.json');hp=read('agent50-hash-proof.json');cleanup=read('pilot-cleanup.json');independent_cleanup=read('cleanup.json');ac=read('agent50-cleanup.json');aux=read('pilot-workload-audit.json')
    run_id=manifest.get('run_id');mode=manifest.get('mode');bindings={'run_id':run_id,'source_manifest_sha256':manifest.get('source_manifest_sha256'),'images':manifest.get('images',{})}
    criteria={};all_rows={};all_non200=[r for r in api if r.get('status')!=200];windows,classified=classify_errors(events,all_non200)
    gaps=[]
    for phase,minimum in [('normal',3600),('mixed',21600)]:
        rows=[r for r in samples if r.get('phase')==phase];phase_events=[e for e in events if e.get('phase')==phase];start=next((e for e in phase_events if e.get('event')=='phase_start'),{});end=next((e for e in reversed(phase_events) if e.get('event')=='phase_end'),{});duration=end.get('elapsed_monotonic_seconds');max_gap=0;phase_gaps=[]
        for a,b in zip(rows,rows[1:]):
            wall=(timestamp(b['at'])-timestamp(a['at'])).total_seconds();mono=b['monotonic']-a['monotonic'];max_gap=max(max_gap,wall,mono)
            if max(wall,mono)>90 or abs(wall-mono)>5:phase_gaps.append({'phase':phase,'start':a['at'],'end':b['at'],'wall_seconds':wall,'monotonic_seconds':mono})
        gaps.extend(phase_gaps);jobs=read('pilot-'+phase+'-jobs.json');all_rows[phase]=jobs;terminal=terminal_jobs(jobs);unclassified=[r for r in classified if r.get('phase')==phase and not r['classified_faults']];failed=[{'at':r['finished_at'],'job_id':r['job_id'],'error_code':r.get('error_code')} for r in jobs if r.get('status')=='failed' and r.get('finished_at')];_,failed_audit=classify_errors(events,failed)
        checks={'duration_full':isinstance(duration,(float,int)) and duration>=minimum,'phase_end_present':bool(start.get('at') and end.get('at')),'sample_count_sufficient':len(rows)>=minimum/25,'api_reads_sufficient':sum(r.get('phase')==phase for r in api)>=minimum*2.5*.9,'continuous':bool(rows) and not phase_gaps,'terminal_allowed':terminal['pass'],'unclassified_api_errors_zero':not unclassified,'unclassified_task_failures_zero':not any(not r['classified_faults'] for r in failed_audit)}
        summary=primary.get(phase,{})
        if phase=='normal':
            vals=[r['seconds'] for r in api if r.get('phase')=='normal' and r.get('status')==200];checks.update(failed_jobs_zero=not failed,api_errors_zero=not any(r.get('phase')=='normal' for r in all_non200),api_p95=bool(vals) and percentile(vals,.95)<=.3,api_p99=bool(vals) and percentile(vals,.99)<=1,scheduled_count=len(jobs)>=2950)
            for field,bound in [('start_lag_p95_seconds',5),('start_lag_max_seconds',15),('freshness_p95_seconds',30),('freshness_max_seconds',60)]:checks[field]=isinstance(summary.get(field),(float,int)) and summary[field]<=bound
        criteria[phase]={'pass':all(checks.values()),'checks':checks,'duration_seconds':duration,'sample_count':len(rows),'failed_mandatory':sum(v is not True for v in checks.values()),'max_gap_seconds':max_gap,'window_started_at':start.get('at'),'window_ended_at':end.get('at'),'metrics_file':'public/pilot-timeseries.jsonl','events_file':'public/pilot-events.jsonl','terminal':terminal,'unclassified_errors':len(unclassified),'unclassified_task_failures':[r for r in failed_audit if not r['classified_faults']]}
    rawhash=hashes(hp);snapshot=health.get('snapshot',{});nodes=snapshot.get('nodes',[]);active=agent.get('active_workload_seconds',snapshot.get('elapsed_seconds'));rounds=agent.get('actual_churn_rounds',snapshot.get('churn_rounds'));minimum=health.get('minimum_events_per_node');checks={'count_50':len(nodes)==50,'alive':len(nodes)==50 and all(n.get('alive') for n in nodes),'initial_complete':len(nodes)==50 and all(n.get('initial_complete') for n in nodes),'spool_drained':len(nodes)==50 and all(n.get('pending')==0 for n in nodes),'health_recovered':len(nodes)==50 and all(not n.get('degraded') for n in nodes),'memory':len(nodes)==50 and all(isinstance(n.get('peak_rss_bytes'),int) and n['peak_rss_bytes']<=256*1024*1024 for n in nodes),'duration_full':isinstance(active,(float,int)) and active>=21500,'churn_minimum':isinstance(active,(float,int)) and isinstance(rounds,int) and rounds>=int(active/6)-3,'minimum_events':isinstance(minimum,int) and isinstance(rounds,int) and minimum>=10+rounds,'raw500_match':rawhash['pass'],'identity':hp.get('run_id')==run_id and agent.get('image')==bindings['images'].get('agent'),'profile_rate':isinstance(snapshot.get('changes_per_minute_per_node'),(int,float)) and snapshot['changes_per_minute_per_node']>=10,'no_collection_errors':not hp.get('errors') and not health.get('collection_errors')}
    criteria['agent50']={'pass':all(checks.values()),'checks':checks,'duration_seconds':active,'agent_count':len(nodes),'min_files_per_agent':min([len(r.get('files',{})) for r in hp.get('expected',[])] or [0]),'min_changes_per_minute_per_agent':snapshot.get('changes_per_minute_per_node'),'accepted_sent_equal':checks['raw500_match'] and checks['minimum_events'],'spool_drained':checks['spool_drained'],'terminal_failures':sum(bool(n.get('degraded')) or not n.get('alive') for n in nodes),'raw500':rawhash}
    checks={'independent':independent_cleanup.get('status')=='PASS' and independent_cleanup.get('owned_resources_removed') is True and independent_cleanup.get('credential_state_removed') is True and not any(independent_cleanup.get('remaining',{}).values()),'pilot':cleanup.get('owned_resources_removed') is True,'agent':ac.get('owned_resources_removed') is True,'credentials':cleanup.get('credential_state_removed') is True and ac.get('credential_volume_removed') is True,'no_remaining':not ac.get('remaining_or_unverified')}
    criteria['cleanup']={'pass':all(checks.values()),'checks':checks,'resources_cleaned':all(checks.values())}
    auxchecks=aux.get('checks',{});criteria['auxiliary']={'pass':bool(auxchecks) and all(v is True for v in auxchecks.values()),'checks':auxchecks}
    metrics=read('pilot-metrics-evaluation.json');metricchecks=metrics.get('checks',{});criteria['resources']={'pass':bool(metricchecks) and all(v is True for v in metricchecks.values()),'checks':metricchecks}
    sourcefile=root/'source-manifest.json';source_bound=sourcefile.is_file() and hashlib.sha256(sourcefile.read_bytes()).hexdigest()==bindings['source_manifest_sha256']
    identity=source_bound and primary.get('run') in (run_id,str(run_id)+'-pilot') and primary.get('runtime_image')==bindings['images'].get('pilot_backend') and primary.get('production_tools_image')==bindings['images'].get('backend');criteria['primary']={'pass':primary.get('status')=='PASS_LOCAL_PILOT','checks':{'raw_primary_pass':primary.get('status')=='PASS_LOCAL_PILOT'}};criteria['identity']={'pass':identity and bool(bindings['source_manifest_sha256']),'checks':{'images_and_run':identity}}
    expected_pending={'normal':{'duration_full','sample_count_sufficient','api_reads_sufficient','scheduled_count'},'mixed':{'duration_full','sample_count_sufficient','api_reads_sufficient'},'agent50':{'duration_full'},'primary':{'raw_primary_pass'},'resources':{'commit_observations_sufficient'}} if mode=='smoke' else {}
    failures=[];pending=[]
    for k,x in criteria.items():
        failed=[n for n,v in x.get('checks',{}).items() if v is not True];deferred=[n for n in failed if n in expected_pending.get(k,set())];actual=[n for n in failed if n not in deferred]
        if deferred:pending.append({'criterion':k,'deferred_checks':deferred})
        if actual or (not x['pass'] and not failed):failures.append({'criterion':k,'failed_checks':actual})
    failures.extend({'criterion':'evidence_read','evidence':e} for e in errors)
    evidence={}
    for p in sorted(root.iterdir()):
        if p.is_file() and p.name not in ('analysis.json','proof-index.json','status.json') and not p.name.endswith('-proof.json') and p.suffix in ('.json','.jsonl'):evidence['public/'+p.name]=hashlib.sha256(p.read_bytes()).hexdigest()
    # The raw 500file proof is essential and must be bound despite its suffix.
    if (root/'agent50-hash-proof.json').exists():evidence['public/agent50-hash-proof.json']=hashlib.sha256((root/'agent50-hash-proof.json').read_bytes()).hexdigest()
    result={'schema':1,**bindings,'mode':mode,'status':'SMOKE_NOT_G10' if mode=='smoke' else ('PASS_G10_PROFILE' if mode=='g10' and not failures else 'FAIL_G10_PROFILE'),'criteria':criteria,'failures':failures,'pending':pending,'continuity_gaps':gaps,'api_errors':classified,'fault_windows':windows,'evidence_files':evidence,'notes':['Hostgaps never classify API failures as acceptable.','COALESCED cancellation is terminal only when never claimed/started; other cancellations fail.','Smoke evidence never approves G10.']}
    return result

def emit(root,output):
    subprocess.run([sys.executable,str(Path(__file__).with_name('metrics.py')),'--evidence',str(root),'--cpu-cores','4','--backend-memory-mib','1536'],capture_output=True,timeout=120)
    result=audit(root);output.write_text(json.dumps(result,indent=2)+'\n');common={k:result[k] for k in ('run_id','source_manifest_sha256','images')};index={}
    for role in ('normal','mixed','agent50','raw_failures','cleanup'):
        facts=result['criteria'].get(role,{}) if role!='raw_failures' else {'raw500_count':result['criteria']['agent50']['raw500']['actual_count'],'raw500_hashes':result['criteria']['agent50']['raw500']['actual_hashes'],'unclassified_errors':sum(result['criteria'][p]['unclassified_errors'] for p in ('normal','mixed'))+sum(len(result['criteria'][p]['unclassified_task_failures']) for p in ('normal','mixed')),'pass':result['criteria']['agent50']['raw500']['pass'] and not any(not r['classified_faults'] for r in result['api_errors'])}
        if role=='raw_failures':facts['pass']=facts['pass'] and facts['unclassified_errors']==0
        proof={**common,**{k:v for k,v in facts.items() if k not in ('raw500','pass')},'status':'PENDING' if result['mode']=='smoke' else ('PASS' if facts.get('pass') else 'FAIL'),'evidence_files':list(result['evidence_files'])};name=role+'-proof.json';(root/name).write_text(json.dumps(proof,indent=2)+'\n');index[role]={'file':'public/'+name,'status':proof['status']}
    for role,name in [('host_profile','host-profile.json'),('ops','ops-checklist.json')]:
        index[role]={'file':'public/'+name,'status':'PENDING'}
    (root/'proof-index.json').write_text(json.dumps({'schema_version':1,**common,'proofs':index},indent=2)+'\n');return result

if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('--run-dir',required=True,type=Path);p.add_argument('--output',required=True,type=Path);p.add_argument('--strict',action='store_true');a=p.parse_args()
    try:r=emit(a.run_dir,a.output)
    except Exception as exc:
        r={'schema':1,'run_id':None,'mode':None,'status':'FAIL_G10_PROFILE','criteria':{k:{'pass':False} for k in ['normal','mixed','agent50','cleanup']},'failures':[{'criterion':'analysis_exception','error':type(exc).__name__}],'evidence_files':{}};a.output.write_text(json.dumps(r,indent=2)+'\n')
    print(r['status']);raise SystemExit(1 if a.strict and r['status']!='PASS_G10_PROFILE' else 0)
