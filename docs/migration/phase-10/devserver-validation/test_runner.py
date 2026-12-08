import argparse,contextlib,hashlib,io,json,os,sys,tarfile,tempfile,unittest
from pathlib import Path
from unittest.mock import patch
sys.path.insert(0,str(Path(__file__).parent))
import runner
import package
class RunnerTests(unittest.TestCase):
 def config(self):return {'images':{r:'sha256:'+'a'*64 for r in runner.ROLES}}
 def test_full_defaults_and_no_shortened_g10(self):
  c=runner.validate_config(self.config(),'g10');self.assertEqual(c['durations']['normal'],3600);self.assertEqual(c['durations']['mixed'],21600)
  c=self.config();c['durations']={'mixed':30}
  with self.assertRaises(AssertionError):runner.validate_config(c,'g10')
 def test_explicit_smoke_does_not_inherit_full_duration(self):self.assertEqual(runner.validate_config(self.config(),'smoke')['durations']['mixed'],120)
 def test_smoke_flag_cannot_launch_full_profile_accidentally(self):
  c=self.config();c['durations']={'normal':3600,'mixed':21600};self.assertEqual(runner.validate_config(c,'smoke')['durations']['mixed'],120)
  c['smoke_durations']={'mixed':3600}
  with self.assertRaises(AssertionError):runner.validate_config(c,'smoke')
 def test_successful_agent_collection_may_finish_during_drain_only(self):
  with tempfile.TemporaryDirectory() as t:
   public=Path(t);ident='appmon-dev-lifecycle';image='sha256:'+'a'*64
   checks={k:True for k in ('agent_count_50','all_alive_initial_complete','churn_lower_bound','per_node_memory','spool_drained','health_recovered','all500_latest_hashes_match','minimum_events','pilot_dependency_valid','collection_complete')};checks['duration_full']=False
   manifest={'run_id':ident,'mode':'smoke','images':{'agent':image}}
   result={'run':ident+'-agents','domain_pilot_run':ident+'-pilot','status':'SMOKE_NOT_G10','image':image,'checks':checks}
   marker={'run_id':ident,'status':'COLLECTED','checks':checks}
   runner.atomic(public/'agent50-results.json',result);runner.atomic(public/'agent50-collected.json',marker)
   self.assertTrue(runner.agent_completed_during_drain(public,manifest,'drain',0))
   for phase in ('setup','warmup','normal','mixed'):self.assertFalse(runner.agent_completed_during_drain(public,manifest,phase,0))
   self.assertFalse(runner.agent_completed_during_drain(public,manifest,'drain',1))
   self.assertFalse(runner.agent_completed_during_drain(public,{**manifest,'mode':'g10'},'drain',0))
   marker['run_id']='other-run';runner.atomic(public/'agent50-collected.json',marker)
   self.assertFalse(runner.agent_completed_during_drain(public,manifest,'drain',0))
 def test_terminal_progress_without_phase_preserves_observed_drain(self):
  for status in ('SMOKE_NOT_G10','PASS_LOCAL_PILOT'):
   self.assertEqual(runner.observed_pilot_phase({'status':status},'drain'),'drain')
   for phase in ('setup','warmup','normal','mixed'):
    self.assertEqual(runner.observed_pilot_phase({'status':status},phase),phase)
  self.assertEqual(runner.observed_pilot_phase({'phase':'finalize'},'drain'),'finalize')
  with self.assertRaises(RuntimeError):runner.observed_pilot_phase({'phase':'unexpected'},'drain')
 def test_terminal_result_writer_keeps_explicit_final_phase(self):
  import ast
  tree=ast.parse((Path(__file__).parent/'harness/pilot-load.py').read_text())
  terminal=[]
  for n in ast.walk(tree):
   if isinstance(n,ast.Dict):
    fields={k.value:v for k,v in zip(n.keys,n.values) if isinstance(k,ast.Constant)}
    if 'runtime_image' in fields and 'production_tools_image' in fields:terminal.append(fields)
  self.assertEqual(len(terminal),1)
  self.assertEqual(terminal[0]['phase'].value,'finalize')
 def test_tags_and_missing_image_rejected(self):
  c=self.config();c['images']['agent']='agent:latest'
  with self.assertRaises(AssertionError):runner.validate_config(c,'g10')
 def test_bool_duration_is_not_integer_seconds(self):
  c=self.config();c['smoke_durations']={'mixed':True}
  with self.assertRaises(AssertionError):runner.validate_config(c,'smoke')
 def test_remote_context_rejected_before_engine_mutations(self):
  with patch.dict(os.environ,{'DOCKER_CONTEXT':'prod','DOCKER_HOST':'unix:///safe.sock'},clear=False),patch.object(runner,'cmd',return_value='[{"Endpoints":{"docker":{"Host":"ssh://remote"}}}]'):
   with self.assertRaises(AssertionError):runner.pin_local_daemon()
 def test_local_endpoint_is_pinned(self):
  with patch.dict(os.environ,{'DOCKER_HOST':'unix:///local.sock'},clear=True):self.assertEqual(runner.pin_local_daemon(),'unix:///local.sock')
 def test_namespace_has_no_path_or_production_default(self):
  self.assertIsNone(runner.NAMESPACE.fullmatch('../production'));self.assertIsNone(runner.NAMESPACE.fullmatch('production'));self.assertIsNotNone(runner.NAMESPACE.fullmatch('appmon-dev-smoke'))
 def test_source_manifest_has_no_private_outputs(self):
  m=runner.source_manifest();self.assertIn('runner.py',m['files']);self.assertTrue(all(not p.startswith('/') and '__pycache__' not in p for p in m['files']))
 def fixture(self,root):
  p=root/'appmon-dev-test-20261201000000-abcdef';p.mkdir();(p/'private').mkdir();(p/'public').mkdir();runner.atomic(p/'owner.json',{'run_id':p.name,'uid':os.getuid()});runner.atomic(p/'public/status.json',{'status':'SMOKE_NOT_G10'});runner.atomic(p/'public/run-manifest.json',{'run_id':p.name,'source_manifest_sha256':'b'*64,'images':{'backend':'sha256:'+'c'*64}});return p
 def test_collect_never_includes_private_canary(self):
  with tempfile.TemporaryDirectory() as t:
   root=Path(t);run=self.fixture(root);(run/'private/api-key').write_text('PRIVATE_CANARY');out=root/'evidence.tar.gz'
   with contextlib.redirect_stdout(io.StringIO()):runner.collect(argparse.Namespace(run_dir=run,output=out))
   with tarfile.open(out) as archive:
    self.assertTrue(all(n=='bundle-manifest.json' or n.startswith('public/') for n in archive.getnames()));self.assertFalse(any(b'PRIVATE_CANARY' in archive.extractfile(m).read() for m in archive.getmembers()))
 def test_collect_rejects_public_symlink(self):
  with tempfile.TemporaryDirectory() as t:
   root=Path(t);run=self.fixture(root);(run/'private/password').write_text('PRIVATE');(run/'public/report.json').symlink_to(run/'private/password')
   with self.assertRaises(AssertionError):runner.collect(argparse.Namespace(run_dir=run,output=root/'bundle.tar.gz'))
 def test_collect_rejects_running_snapshot(self):
  with tempfile.TemporaryDirectory() as t:
   root=Path(t);run=self.fixture(root);runner.atomic(run/'public/status.json',{'status':'RUNNING'})
   with self.assertRaises(AssertionError):runner.collect(argparse.Namespace(run_dir=run,output=root/'bundle.tar.gz'))
 def test_software_load_requires_trusted_manifest_pin(self):
  with tempfile.TemporaryDirectory() as t:
   p=Path(t);(p/'handoff-manifest.json').write_text('{}')
   with self.assertRaises(AssertionError):package.load(argparse.Namespace(directory=p,expected_manifest_sha256='0'*64))
 def test_collect_rejects_output_symlink_and_public_recursion(self):
  with tempfile.TemporaryDirectory() as t:
   root=Path(t);run=self.fixture(root);link=root/'output.tar.gz';link.symlink_to(root/'must-not-exist.tar.gz')
   with self.assertRaises(AssertionError):runner.collect(argparse.Namespace(run_dir=run,output=link))
   self.assertFalse((root/'must-not-exist.tar.gz').exists())
   with self.assertRaises(AssertionError):runner.collect(argparse.Namespace(run_dir=run,output=run/'public/recursive.tar.gz'))
 def test_source_inventory_excludes_unexpected_secret_files(self):
  with tempfile.TemporaryDirectory() as t:
   root=Path(t);(root/'runner.py').write_text('# controlled code');(root/'secret-config.json').write_text('{"password":"PRIVATE"}');(root/'unexpected.py').write_text('PRIVATE')
   with patch.object(runner,'BASE',root):self.assertEqual(set(runner.source_manifest()['files']),{'runner.py'})
 def test_owned_rejects_symlink_run_directory(self):
  with tempfile.TemporaryDirectory() as t:
   root=Path(t);run=self.fixture(root);link=root/'link';link.symlink_to(run)
   with self.assertRaises(AssertionError):runner.owned(link)
 def test_host_backup_guard_reads_names_without_arguments_or_killing(self):
  with tempfile.TemporaryDirectory() as d:
   root=Path(d);proc=root/'proc';proc.mkdir();public=root/'run/public';public.mkdir(parents=True)
   for pid,name in [(123,'pg_dump'),(124,'postgres'),(125,'pg_dumpall'),(126,'not_pg_dump')]:
    path=proc/str(pid);path.mkdir();(path/'comm').write_text(name+'\n');(path/'cmdline').write_text('PRIVATE_CREDENTIAL_CANARY')
   self.assertEqual(runner.find_host_backups(proc),[{'pid':123,'name':'pg_dump'},{'pid':125,'name':'pg_dumpall'}])
   with patch.object(os,'kill',side_effect=AssertionError('must not kill external processes')):
    with self.assertRaisesRegex(RuntimeError,'HOST_BACKGROUND_BACKUP_DETECTED'):runner.assert_no_host_backup(public,'mixed',proc)
   report=(public/'host-backup-check.json').read_text();self.assertNotIn('PRIVATE_CREDENTIAL_CANARY',report);self.assertFalse(json.loads(report)['external_processes_stopped'])
 def test_host_backup_guard_empty_and_unavailable_inventory(self):
  with tempfile.TemporaryDirectory() as d:
   root=Path(d);public=root/'run/public';public.mkdir(parents=True);proc=root/'proc';proc.mkdir()
   runner.assert_no_host_backup(public,'preflight',proc,record_empty=True)
   self.assertEqual(json.loads((public/'host-backup-check.json').read_text())['status'],'NO_VISIBLE_BACKUP')
   with self.assertRaisesRegex(RuntimeError,'HOST_PROCESS_INVENTORY_UNAVAILABLE'):runner.find_host_backups(root/'missing')
 def test_database_log_summary_excludes_raw_sql_and_credentials(self):
  import ast,collections,re
  source=Path(__file__).parent/'harness/pilot-load.py';tree=ast.parse(source.read_text());node=next(n for n in tree.body if isinstance(n,ast.FunctionDef) and n.name=='database_log_summary');env={'collections':collections,'re':re}
  exec(compile(ast.fix_missing_locations(ast.Module(body=[node],type_ignores=[])),str(source),'exec'),env)
  value=env['database_log_summary']('ERROR:  55P03: PRIVATE_CREDENTIAL_CANARY\nERROR:  40P01: SQL_CANARY\nstill waiting for ShareLock')
  self.assertEqual(value['sqlstate_counts'],{'ERROR:55P03':1,'ERROR:40P01':1});self.assertTrue(value['lock_wait_logged']);self.assertNotIn('CANARY',json.dumps(value));self.assertFalse(value['raw_log_exported'])
if __name__=='__main__':unittest.main()
