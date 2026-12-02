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
 def test_explicit_smoke_does_not_inherit_full_duration(self):self.assertEqual(runner.validate_config(self.config(),'smoke')['durations']['mixed'],15)
 def test_smoke_flag_cannot_launch_full_profile_accidentally(self):
  c=self.config();c['durations']={'normal':3600,'mixed':21600};self.assertEqual(runner.validate_config(c,'smoke')['durations']['mixed'],15)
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
if __name__=='__main__':unittest.main()
