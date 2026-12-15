#!/usr/bin/env python3
import datetime
import hashlib
import io
import json
import tarfile
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from verify_bundle import Invalid, verify

H = 'a' * 64
I = {'backend': 'sha256:' + 'b'*64, 'agent': 'sha256:' + 'c'*64, 'fixture':'sha256:'+'f'*64}
def encode(value): return json.dumps(value, sort_keys=True).encode()
def sha(value): return hashlib.sha256(value).hexdigest()

class BundleTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.addCleanup(self.temp.cleanup)
        source = encode({'schema_version':1,'files':{'backend/src/example.rs':H}})
        self.identity = {'run_id':'fixture-only-test-run','source_manifest_sha256':sha(source),'images':I}
        self.data = {'public/source-manifest.json':source,'public/image-manifest.json':encode({'images':I}),'public/raw.json':encode({'run_id':'fixture-only-test-run','synthetic_unit_test_only':True})}
        self.data['public/run-manifest.json'] = encode({'schema_version':1,**self.identity,'source_sha256':{'backend/src/example.rs':H},'mode':'g10','platform':'linux/amd64'})
        self.data['public/status.json'] = encode({**self.identity,'status':'PASS'})
        proofs = {}
        facts = {
            'normal':{'duration_seconds':3600,'sample_count':360,'max_gap_seconds':10,'failed_mandatory':0},
            'mixed':{'duration_seconds':21600,'sample_count':2160,'max_gap_seconds':10,'failed_mandatory':0},
            'agent50':{'agent_count':50,'min_files_per_agent':10,'min_changes_per_minute_per_agent':10,'accepted_sent_equal':True,'spool_drained':True,'terminal_failures':0},
            'raw_failures':{'raw500_count':500,'raw500_hashes':[H]*500,'unclassified_errors':0},
            'cleanup':{'resources_cleaned':True},
            'host_profile':{'host_os':'Ubuntu 24.04 LTS','host_architecture':'x86_64','runtime_architecture':'amd64','emulated':False,'cpu_count':4,'memory_bytes':8_000_000_000,'disk_bytes':200_000_000_000,'minimum_free_fraction':.25,'disk_io_measured':True,'actual_data_mount_verified':True},
            'ops':{'decision_owner':'unit-fixture','key_recovery_owner':'unit-fixture','attempt_budget_hours':18,'recovery_budget_hours':6,'key_restore_verified':True,'internal_allowlist_reviewed':True,'single_writer_sender_verified':True}}
        for role, values in facts.items():
            name='public/'+role+'-proof.json'
            self.data[name] = encode({**self.identity,'status':'PASS','evidence_files':['public/raw.json'],**values})
            proofs[role]={'file':name}
        expected=[{'node':n,'files':{f'/fixture/node-{n:02}/watch/file-{f}.php':H for f in range(10)}} for n in range(50)]
        actual=[{'node':n['node'],'file_path':path,'file_hash':h} for n in expected for path,h in n['files'].items()]
        self.data['public/agent50-hash-proof.json']=encode({'schema':1,'run_id':self.identity['run_id'],'expected':expected,'actual':actual,'expected_count':500,'matched_count':500,'all500_latest_hashes_match':True,'errors':[]})
        self.mutate('public/raw_failures-proof.json',lambda x:x.update(evidence_files=['public/raw.json','public/agent50-hash-proof.json']))
        self.data['public/host-observations.json']=encode({**self.identity,'schema_version':1,'os_release':{'ID':'ubuntu','VERSION_ID':'24.04'},'architecture':'x86_64','runtime_architecture':'amd64','cpu_count':4,'memory_bytes':8_000_000_000,'docker':{'architecture':'amd64'},'disk_samples':[{'total_bytes':200_000_000_000,'free_bytes':50_000_000_000,'scope':'postgres_data_volume','mountpoint':'/var/lib/postgresql/data'}]*2,'actual_data_mount':{'verified':True,'volume':'unit-fixture-only','host_mountpoint':'/synthetic','container_destination':'/var/lib/postgresql/data'},'io_probe':{'status':'PASS','fsync':True,'bytes':67108864,'write_seconds':1,'read_seconds':1,'sha256_written':H,'sha256_read':H,'container_image':I['fixture']}})
        self.mutate('public/host_profile-proof.json',lambda x:x.update(evidence_files=['public/host-observations.json']))
        timing=[];events=[]
        base=datetime.datetime(2026,1,1,tzinfo=datetime.timezone.utc)
        for phase,offset,duration,count in [('normal',0,3600,360),('mixed',3660,21600,2160)]:
            begin=base+datetime.timedelta(seconds=offset);end=begin+datetime.timedelta(seconds=duration)
            events.extend([{'phase':phase,'event':'phase_start','at':begin.isoformat(),'duration_seconds':duration},{'phase':phase,'event':'phase_end','at':end.isoformat(),'elapsed_monotonic_seconds':duration}])
            timing.extend([{'phase':phase,'at':(begin+datetime.timedelta(seconds=5+10*i)).isoformat(),'monotonic':offset+5+10*i} for i in range(count)])
            self.mutate('public/'+phase+'-proof.json',lambda x:x.update(window_started_at=begin.isoformat(),window_ended_at=end.isoformat(),metrics_file='public/pilot-timeseries.jsonl',events_file='public/pilot-events.jsonl',evidence_files=['public/pilot-timeseries.jsonl','public/pilot-events.jsonl']))
        self.data['public/pilot-timeseries.jsonl']=b'\n'.join(encode(row) for row in timing)
        self.data['public/pilot-events.jsonl']=b'\n'.join(encode(row) for row in events)
        self.data['public/proof-index.json']=encode({'schema_version':1,'proofs':proofs})
        self.data['public/analysis.json']=encode({**self.identity,'schema_version':1,'mode':'g10','status':'PASS_G10_PROFILE','criteria':{r:{'pass':True} for r in ['normal','mixed','agent50','cleanup']},'failures':[],'evidence_files':{'raw.json':sha(self.data['public/raw.json'])}})
    def mutate(self,name,fn):
        obj=json.loads(self.data[name]);fn(obj);self.data[name]=encode(obj)
    def write(self):
        for p in self.root.rglob('*'):
            if p.is_file():p.unlink()
        for name,data in self.data.items():
            path=self.root/name;path.parent.mkdir(exist_ok=True);path.write_bytes(data)
        manifest=encode({'schema_version':1,'files':{n:{'sha256':sha(v),'size':len(v)} for n,v in self.data.items()}})
        (self.root/'bundle-manifest.json').write_bytes(manifest)
        return {'manifest_sha256':sha(manifest),'run_id':self.identity['run_id'],'source_sha256':self.identity['source_manifest_sha256'],'backend_image':I['backend'],'agent_image':I['agent']}
    def test_complete_synthetic_contract(self):
        result=verify(self.root,self.write());self.assertEqual(result['status'],'PASS');self.assertFalse(result['production_gate_passed']);self.assertIn('not authenticated',result['authenticity'])
    def test_missing_trusted_pins_pending(self):
        self.write();self.assertEqual(verify(self.root)['status'],'PENDING')
    def test_cli_exit_codes_are_pass_fail_pending(self):
        pins=self.write();script=Path(__file__).with_name('verify_bundle.py')
        args=[sys.executable,str(script),str(self.root)]
        pending=subprocess.run(args,capture_output=True,text=True)
        self.assertEqual(pending.returncode,2);self.assertEqual(json.loads(pending.stdout)['status'],'PENDING')
        for key,value in pins.items():args.extend(['--expected-'+key.replace('_','-'),value])
        passed=subprocess.run(args,capture_output=True,text=True)
        self.assertEqual(passed.returncode,0);self.assertEqual(json.loads(passed.stdout)['status'],'PASS')
        (self.root/'public/raw.json').write_bytes(b'{}')
        failed=subprocess.run(args,capture_output=True,text=True)
        self.assertEqual(failed.returncode,1);self.assertEqual(json.loads(failed.stdout)['status'],'FAIL')
    def test_tampered_member_rejected(self):
        pins=self.write();(self.root/'public/raw.json').write_bytes(b'{}')
        with self.assertRaises(Invalid):verify(self.root,pins)
    def test_manifest_missing_member_rejected(self):
        pins=self.write();(self.root/'public/raw.json').unlink()
        with self.assertRaises(Invalid):verify(self.root,pins)
    def test_missing_mandatory_proof_pending(self):
        self.mutate('public/proof-index.json',lambda x:x['proofs'].pop('mixed'));self.assertEqual(verify(self.root,self.write())['status'],'PENDING')
    def test_cross_run_rejected(self):
        self.mutate('public/mixed-proof.json',lambda x:x.update(run_id='other-run'))
        with self.assertRaises(Invalid):verify(self.root,self.write())
    def test_missing_pilot_pin_cannot_pass(self):
        for name in list(self.data):
            if name.endswith('.json'):
                obj=json.loads(self.data[name])
                if obj.get('images')==I:
                    obj['images']={**I,'pilot_backend':'sha256:'+'d'*64}
                    if name=='public/run-manifest.json':obj.update(runtime_image='sha256:'+'d'*64,production_tools_image=I['backend'])
                    self.data[name]=encode(obj)
        self.assertEqual(verify(self.root,self.write())['status'],'PENDING')
    def test_cross_image_rejected(self):
        self.mutate('public/image-manifest.json',lambda x:x.update(images={**I,'agent':'sha256:'+'d'*64}))
        with self.assertRaises(Invalid):verify(self.root,self.write())
    def test_short_duration_fails(self):
        end=(datetime.datetime(2026,1,1,tzinfo=datetime.timezone.utc)+datetime.timedelta(seconds=3660+21599)).isoformat()
        self.mutate('public/mixed-proof.json',lambda x:x.update(duration_seconds=21599,window_ended_at=end))
        events=[json.loads(row) for row in self.data['public/pilot-events.jsonl'].splitlines()]
        events[-1].update(at=end,elapsed_monotonic_seconds=21599)
        self.data['public/pilot-events.jsonl']=b'\n'.join(encode(row) for row in events)
        self.assertEqual(verify(self.root,self.write())['status'],'FAIL')
    def test_claimed_long_duration_cannot_override_short_raw_window(self):
        self.mutate('public/mixed-proof.json',lambda x:x.update(duration_seconds=21601))
        with self.assertRaises(Invalid):verify(self.root,self.write())
    def test_smoke_status_pending_not_pass(self):
        self.mutate('public/status.json',lambda x:x.update(status='SMOKE_NOT_G10'))
        self.mutate('public/analysis.json',lambda x:x.update(status='SMOKE_NOT_G10',failures=[{'criterion':'duration'}]))
        self.assertEqual(verify(self.root,self.write())['status'],'PENDING')
    def test_failed_mandatory_fails(self):
        self.mutate('public/normal-proof.json',lambda x:x.update(failed_mandatory=1));self.assertEqual(verify(self.root,self.write())['status'],'FAIL')
    def test_failed_analysis_cannot_hide(self):
        self.mutate('public/analysis.json',lambda x:x.update(status='FAIL_G10_PROFILE',failures=[{'criterion':'disk','evidence':'failure'}]));self.assertEqual(verify(self.root,self.write())['status'],'FAIL')
    def test_raw500_hash_proof_mandatory(self):
        self.mutate('public/raw_failures-proof.json',lambda x:x.pop('raw500_hashes'))
        with self.assertRaises(Invalid):verify(self.root,self.write())
    def test_raw_actual_hash_tamper_fails_even_summary_pass(self):
        self.mutate('public/agent50-hash-proof.json',lambda x:x['actual'][0].update(file_hash='f'*64))
        with self.assertRaises(Invalid):verify(self.root,self.write())
    def test_duplicate_raw_actual_file_rejected(self):
        self.mutate('public/agent50-hash-proof.json',lambda x:x['actual'].append(x['actual'][0]))
        with self.assertRaises(Invalid):verify(self.root,self.write())
    def test_missing_raw_file_hashes_rejected(self):
        del self.data['public/agent50-hash-proof.json']
        with self.assertRaises(Invalid):verify(self.root,self.write())
    def test_emulated_host_does_not_pass_native_profile(self):
        self.mutate('public/host_profile-proof.json',lambda x:x.update(emulated=True));self.assertEqual(verify(self.root,self.write())['status'],'FAIL')
    def test_measured_100gb_host_passes_without_fixed_capacity_floor(self):
        self.mutate('public/host_profile-proof.json',lambda x:x.update(disk_bytes=100_000_000_000))
        self.mutate('public/host-observations.json',lambda x:x.update(disk_samples=[{**s,'total_bytes':100_000_000_000,'free_bytes':25_000_000_000} for s in x['disk_samples']]))
        self.assertEqual(verify(self.root,self.write())['status'],'PASS')
    def test_capacity_floor_removal_keeps_twenty_percent_headroom(self):
        self.mutate('public/host_profile-proof.json',lambda x:x.update(minimum_free_fraction=.19))
        self.mutate('public/host-observations.json',lambda x:x.update(disk_samples=[{**s,'free_bytes':38_000_000_000} for s in x['disk_samples']]))
        self.assertEqual(verify(self.root,self.write())['status'],'FAIL')
    def test_raw_host_observations_cannot_contradict_pass_summary(self):
        self.mutate('public/host-observations.json',lambda x:x.update(architecture='arm64'))
        with self.assertRaises(Invalid):verify(self.root,self.write())
    def test_disk_io_hash_mismatch_cannot_pass(self):
        self.mutate('public/host-observations.json',lambda x:x['io_probe'].update(sha256_read='d'*64))
        with self.assertRaises(Invalid):verify(self.root,self.write())
    def test_pending_host_unknown_measurements_remain_pending(self):
        self.mutate('public/host_profile-proof.json',lambda x:x.update(status='PENDING',memory_bytes=None,disk_bytes=None,minimum_free_fraction=None))
        self.assertEqual(verify(self.root,self.write())['status'],'PENDING')
    def test_blank_operator_owner_cannot_pass(self):
        self.mutate('public/ops-proof.json',lambda x:x.update(decision_owner='   '))
        self.assertEqual(verify(self.root,self.write())['status'],'FAIL')
    def test_pending_ops_never_pass(self):
        self.mutate('public/ops-proof.json',lambda x:x.update(status='PENDING',key_restore_verified=False));self.assertEqual(verify(self.root,self.write())['status'],'PENDING')
    def test_symlink_rejected(self):
        pins=self.write();(self.root/'public/alias.json').symlink_to('/etc/passwd')
        with self.assertRaises(Invalid):verify(self.root,pins)
    def test_tar_traversal_and_special_rejected(self):
        for name,kind in [('../escape',tarfile.REGTYPE),('public/link',tarfile.SYMTYPE),('public/device',tarfile.CHRTYPE)]:
            path=self.root/'bad.tar'
            with tarfile.open(path,'w') as f:
                member=tarfile.TarInfo(name);member.type=kind;f.addfile(member,io.BytesIO(b''))
            with self.assertRaises(Invalid):verify(path)
    def test_oversized_pax_metadata_rejected(self):
        path=self.root/'pax.tar'
        with tarfile.open(path,'w',format=tarfile.PAX_FORMAT) as archive:
            info=tarfile.TarInfo('public/raw.json');info.pax_headers={'comment':'x'*70000};archive.addfile(info)
        with self.assertRaises(Invalid):verify(path)
    def test_secret_filename_rejected(self):
        self.data['public/credentials.json']=b'{}'
        with self.assertRaises(Invalid):verify(self.root,self.write())
    def test_trusted_source_pin_mismatch_rejected(self):
        pins=self.write();pins['source_sha256']='e'*64
        with self.assertRaises(Invalid):verify(self.root,pins)
    def test_regular_tar_supported_without_extractall(self):
        pins=self.write();path=self.root.parent/(self.root.name+'.tar.gz');self.addCleanup(lambda:path.unlink(missing_ok=True))
        with tarfile.open(path,'w:gz') as archive:
            for p in self.root.rglob('*'):
                if p.is_file():archive.add(p,arcname=p.relative_to(self.root).as_posix(),recursive=False)
        self.assertEqual(verify(path,pins)['status'],'PASS')
if __name__=='__main__':unittest.main()
