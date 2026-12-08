import ast,os,stat,tempfile,subprocess,unittest
from pathlib import Path
SOURCE=Path(__file__).resolve().parent/'harness/pilot-load.py'
class Permissions(unittest.TestCase):
 def test_actual_certificate_generation_under_service_umask(self):
  tree=ast.parse(SOURCE.read_text());nodes=[]
  for n in ast.walk(tree):
   if isinstance(n,ast.Expr) and isinstance(n.value,ast.Call):
    c=n.value
    if isinstance(c.func,ast.Name) and c.func.id=='command' and c.args and isinstance(c.args[0],ast.List):
     source=ast.unparse(c)
     if "'/CN=AppMon Phase10 Local Fixture CA'" in source or ("'ca.pem'" in source and "'ca.der'" in source):nodes.append(n)
    elif isinstance(c.func,ast.Name) and c.func.id=='prepare_public_ca':nodes.append(n)
  helpers=[n for n in tree.body if isinstance(n,ast.FunctionDef) and n.name=='prepare_public_ca']
  with tempfile.TemporaryDirectory() as d:
   def command(args):subprocess.run(args,check=True,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
   env={'TMP':Path(d),'command':command}
   old=os.umask(0o077)
   try:exec(compile(ast.fix_missing_locations(ast.Module(body=helpers+sorted(nodes,key=lambda n:n.lineno),type_ignores=[])),str(SOURCE),'exec'),env)
   finally:os.umask(old)
   self.assertEqual(stat.S_IMODE((Path(d)/'ca.der').stat().st_mode),0o644,'public CA must be readable by backend UID65532')
   self.assertEqual(stat.S_IMODE((Path(d)/'ca.key').stat().st_mode),0o600,'private key must stay private')
 def test_backend_exit_and_ports(self):
  tree=ast.parse(SOURCE.read_text());nodes=[n for n in tree.body if isinstance(n,(ast.FunctionDef,ast.ClassDef)) and n.name in ('BackendStartupError','backend_ports')];env={}
  exec(compile(ast.fix_missing_locations(ast.Module(body=nodes,type_ignores=[])),str(SOURCE),'exec'),env)
  self.assertIn('backend_ports',env)
  f=env['backend_ports'];E=env['BackendStartupError']
  with self.assertRaisesRegex(E,'BACKEND_STARTUP_FAILED'):f({'State':{'Running':False,'ExitCode':101}})
  self.assertIsNone(f({'State':{'Running':True},'NetworkSettings':{'Ports':{}}}))
  ports={p:[{'HostIp':'127.0.0.1','HostPort':str(i)}] for p,i in [('8000/tcp',32000),('9000/tcp',32001)]}
  self.assertEqual(f({'State':{'Running':True},'NetworkSettings':{'Ports':ports}}),ports)
  ports['8000/tcp'][0]['HostIp']='0.0.0.0'
  with self.assertRaisesRegex(E,'BACKEND_PORT_BINDING_UNSAFE'):f({'State':{'Running':True},'NetworkSettings':{'Ports':ports}})
 def test_explicit_loopback_ports_are_distinct_and_released(self):
  import socket
  tree=ast.parse(SOURCE.read_text());nodes=[n for n in tree.body if isinstance(n,ast.FunctionDef) and n.name=='allocate_backend_ports'];env={'socket':socket}
  exec(compile(ast.fix_missing_locations(ast.Module(body=nodes,type_ignores=[])),str(SOURCE),'exec'),env)
  a,b=env['allocate_backend_ports']();self.assertNotEqual(a,b)
  for port in (a,b):
   with socket.socket() as probe:probe.bind(('127.0.0.1',port))
 def test_backend_docker_run_uses_explicit_ports(self):
  tree=ast.parse(SOURCE.read_text());calls=[]
  for n in ast.walk(tree):
   if isinstance(n,ast.Call) and isinstance(n.func,ast.Name) and n.func.id=='docker' and any(isinstance(a,ast.Name) and a.id=='BACKEND' for a in n.args) and any(isinstance(a,ast.Constant) and a.value=='run' for a in n.args):calls.append(n)
  self.assertEqual(len(calls),1);text=ast.unparse(calls[0]);self.assertIn('127.0.0.1:{api_port}:8000',text);self.assertIn('127.0.0.1:{metrics_port}:9000',text)
 def test_failed_or_missing_normal_commit_budget_stops_before_mixed(self):
  tree=ast.parse(SOURCE.read_text());node=next(n for n in tree.body if isinstance(n,ast.FunctionDef) and n.name=='require_normal_commit_budget');env={}
  exec(compile(ast.fix_missing_locations(ast.Module(body=[node],type_ignores=[])),str(SOURCE),'exec'),env)
  required=('normal_commit_p95_upper_le250ms','commit_observations_sufficient','normal_commit_failures_zero','commit_absolute_le5s')
  f=env['require_normal_commit_budget'];checks={k:True for k in required};f({'checks':checks})
  for key in required:
   with self.assertRaisesRegex(RuntimeError,'NORMAL_COMMIT_SLO_FAILED'):f({'checks':{**checks,key:False}})
  with self.assertRaisesRegex(RuntimeError,'NORMAL_COMMIT_SLO_FAILED'):f({})
if __name__=='__main__':unittest.main(verbosity=2)
