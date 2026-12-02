import ast,datetime,hashlib,importlib.util,json,pathlib,subprocess,sys,tempfile,types,unittest,uuid
BASE=pathlib.Path(__file__).resolve().parent
spec=importlib.util.spec_from_file_location('audit_run',BASE/'audit_run.py');audit=importlib.util.module_from_spec(spec);spec.loader.exec_module(audit)
class AuditTests(unittest.TestCase):
 def test_coalescing_is_terminal_only_before_claim(self):
  row={'job_id':'a','status':'cancelled','error_code':'COALESCED','claim_count':0,'started_at':None}
  self.assertTrue(audit.terminal_jobs([row])['pass'])
  for changed in [{'error_code':'DOMAIN_GENERATION_CHANGED'},{'claim_count':1},{'started_at':'2026-01-01T00:00:00Z'},{'status':'pending'}]:self.assertFalse(audit.terminal_jobs([{**row,**changed}])['pass'])
 def test_host_gap_never_excuses_api_failure(self):
  events=[{'event':'continuity_gap_invalidates_profile','at':'2026-01-01T01:00:00Z','wall_seconds':3600,'monotonic_seconds':15}]
  _,rows=audit.classify_errors(events,[{'at':'2026-01-01T01:00:00Z','status':503}]);self.assertFalse(rows[0]['classified_faults'])
 def test_only_observed_fault_window_and_bounded_recovery(self):
  events=[{'event':'db_stop_start','at':'2026-01-01T00:00:00Z'},{'event':'db_stop_end','at':'2026-01-01T00:00:45Z'}]
  _,rows=audit.classify_errors(events,[{'at':'2026-01-01T00:01:00Z','status':503},{'at':'2026-01-01T00:03:00Z','status':503}]);self.assertTrue(rows[0]['classified_faults']);self.assertFalse(rows[1]['classified_faults'])
 def test_fractional_iso_python39(self):
  for n in range(1,7):self.assertEqual(audit.timestamp('2026-01-01T00:00:00.'+'1'*n+'+00:00').microsecond,int(('1'*n).ljust(6,'0')))
 def test_500_hashes_checked_from_raw_not_boolean(self):
  proof={'expected':[{'node':n,'files':{str(f):hashlib.sha256(f'{n}/{f}'.encode()).hexdigest() for f in range(10)}} for n in range(50)]}
  proof['actual']=[{'node':r['node'],'file_path':p,'file_hash':h} for r in proof['expected'] for p,h in r['files'].items()];self.assertTrue(audit.hashes(proof)['pass']);proof['all500_latest_hashes_match']=True;proof['actual'][0]['file_hash']='0'*64;self.assertFalse(audit.hashes(proof)['pass'])
 def test_duplicate_actual_cannot_hide_missing_file(self):
  proof={'expected':[{'node':0,'files':{'a':'a'*64}}],'actual':[{'node':0,'file_path':'a','file_hash':'a'*64}]*500};self.assertFalse(audit.hashes(proof)['pass'])
 def test_malformed_run_still_emits_failure_json(self):
  with tempfile.TemporaryDirectory() as t:
   root=pathlib.Path(t);(root/'run-manifest.json').write_text('{invalid');p=subprocess.run([sys.executable,str(BASE/'audit_run.py'),'--run-dir',t,'--output',str(root/'analysis.json')],capture_output=True,text=True);d=json.loads((root/'analysis.json').read_text());self.assertEqual(p.returncode,0);self.assertEqual(d['status'],'FAIL_G10_PROFILE');self.assertTrue(d['failures'])
 def test_health_failure_does_not_skip_raw500_collection(self):
  source=ast.parse((BASE/'harness/agent50-check.py').read_text());fn=next(n for n in source.body if isinstance(n,ast.FunctionDef) and n.name=='collect_diagnostics');identities=[{'agent_id':str(uuid.uuid4())} for _ in range(50)];expected=[{'node':n,'files':{f'/fixture/node-{n:02}/watch/{f}.php':hashlib.sha256(f'{n}/{f}'.encode()).hexdigest() for f in range(10)}} for n in range(50)];actual=[{'agent_id':identities[r['node']]['agent_id'],'file_path':p,'file_hash':h} for r in expected for p,h in r['files'].items()];calls=[]
  def docker(*args):
   calls.append(args)
   if 'python3' in args:return json.dumps(expected)
   return json.dumps(actual) if 'DISTINCT ON' in args[-1] else '30'
  with tempfile.TemporaryDirectory() as t:
   nodes=[{'alive':True,'initial_complete':True,'pending':0,'degraded':['scan_unknown'] if n==0 else [],'peak_rss_bytes':1000} for n in range(50)];snapshot={'nodes':nodes,'elapsed_seconds':21600,'churn_rounds':10};g={'json':json,'uuid':uuid,'ARGS':types.SimpleNamespace(namespace='owned'),'OUT':pathlib.Path(t),'NODE':'owned-nodes','created':['owned-nodes'],'state':{'db':'owned-db'},'identities':identities,'active':snapshot,'last':snapshot,'dependency_failed':False,'docker':docker};exec(compile(ast.Module(body=[fn],type_ignores=[]),'collection','exec'),g);checks,proof,_,_=g['collect_diagnostics']();self.assertFalse(checks['health_recovered']);self.assertTrue(checks['all500_latest_hashes_match']);self.assertTrue(checks['minimum_events']);self.assertEqual(proof['expected_count'],500);self.assertEqual(len(proof['actual']),500);self.assertTrue((pathlib.Path(t)/'agent50-collected.json').exists());self.assertGreaterEqual(len(calls),3)
 def test_mutable_runner_status_not_in_analysis_raw_inventory(self):
  with tempfile.TemporaryDirectory() as t:
   root=pathlib.Path(t);(root/'status.json').write_text('{}');(root/'immutable-observation.json').write_text('{}');result=audit.audit(root);self.assertNotIn('public/status.json',result['evidence_files']);self.assertIn('public/immutable-observation.json',result['evidence_files'])
 def test_500_files_from_one_node_do_not_satisfy_50_hosts(self):
  files={str(i):hashlib.sha256(str(i).encode()).hexdigest() for i in range(500)};proof={'expected':[{'node':0,'files':files}],'actual':[{'node':0,'file_path':p,'file_hash':h} for p,h in files.items()]};self.assertFalse(audit.hashes(proof)['pass'])
 def test_missing_cpu_memory_database_observations_do_not_pass_as_zero(self):
  with tempfile.TemporaryDirectory() as t:
   root=pathlib.Path(t);(root/'pilot-timeseries.jsonl').write_text(json.dumps({'phase':'normal','at':'2026-01-01T00:00:00Z','monotonic':0})+'\n');p=subprocess.run([sys.executable,str(BASE/'metrics.py'),'--evidence',t],capture_output=True,text=True);self.assertEqual(p.returncode,0);checks=json.loads((root/'pilot-metrics-evaluation.json').read_text())['checks']
   for name in ['normal_cpu_coverage','memory_coverage','db_coverage']:self.assertFalse(checks[name])
if __name__=='__main__':unittest.main()
