"""Prove real-process cancellation closes an exclusively owned local TLS socket.

Uses an existing local Python image, disposable DB, exact local RFC1918 IP:443,
and synthetic keys. It never dials an existing listener or a public target.
"""
from pathlib import Path
import base64, hashlib, ipaddress, json, os, re, secrets, signal, socket
import subprocess, time, urllib.error, urllib.request

ROOT = Path(__file__).resolve().parents[4]
OUT = Path(__file__).parent
BINARY = Path('/private/tmp/netwatch-phase3-stage/target/debug/app-mon-backend')
BINARY_HASH = hashlib.sha256(BINARY.read_bytes()).hexdigest()
PG = 'appmon-g5-delivery'
DB = 'phase3_g5_socket_' + str(int(time.time()))
FIXTURE_ID = secrets.token_hex(8)
FIXTURE = 'appmon-g5-owned-socket-' + FIXTURE_ID
IMAGE = 'python:3.12-slim-bookworm'
process = None
handles = []
created_db = False
created_fixture = False
checks = {}


def run(args, **kwargs):
    return subprocess.run(args, text=True, capture_output=True, timeout=30, **kwargs)


def sql(statement, database=DB):
    p = run(['docker', 'exec', '-i', PG, 'psql', '-X', '-v', 'ON_ERROR_STOP=1', '-U', 'test', '-d', database, '-At'], input=statement)
    assert p.returncode == 0, p.stderr
    return p.stdout.strip()


def wait(predicate, seconds=25):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        try:
            value = predicate()
            if value:
                return value
        except (OSError, urllib.error.URLError):
            pass
        time.sleep(.1)
    raise AssertionError('timed out waiting for owned socket/process/database condition')


def free_port():
    with socket.socket() as sock:
        sock.bind(('127.0.0.1', 0))
        return sock.getsockname()[1]


def fixture_logs():
    p = run(['docker', 'logs', FIXTURE])
    assert p.returncode == 0, p.stderr
    return p.stdout + p.stderr


fixture_program = '''import socket,threading
s=socket.socket();s.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1);s.bind(("0.0.0.0",443));s.listen(8)
print("LISTENING",flush=True)
def hold(c):
 print("ACCEPT",flush=True)
 try:
  while True:
   data=c.recv(16384)
   if not data: print("EOF",flush=True);break
   print("HANDSHAKE_BYTES",len(data),"FIRST",data[0],flush=True)
 except OSError as e: print("CLOSED",e.errno,flush=True)
 finally:c.close()
while True:
 c,_=s.accept();threading.Thread(target=hold,args=(c,),daemon=True).start()
'''

http = free_port()
metrics = free_port()
env = {**os.environ,
       'DATABASE_URL': f'postgres://test:isolated-delivery-password@127.0.0.1:55437/{DB}',
       'BIND_ADDR': f'127.0.0.1:{http}', 'METRICS_BIND_ADDR': f'127.0.0.1:{metrics}',
       'JWT_SIGNING_KEYS_JSON': json.dumps({'test': base64.b64encode(secrets.token_bytes(32)).decode()}),
       'JWT_ACTIVE_KID': 'test', 'CONFIG_MASTER_KEY_B64': base64.b64encode(secrets.token_bytes(32)).decode(),
       'CONFIG_MASTER_KEY_ID': 'test', 'BOOTSTRAP_ADMIN_USERNAME': 'socket-admin',
       'BOOTSTRAP_ADMIN_PASSWORD': secrets.token_urlsafe(24)}


def call(method, path, body=None, token=None):
    headers = {}
    if body is not None:
        headers['Content-Type'] = 'application/json'
    if token:
        headers['Authorization'] = 'Bearer ' + token
    req = urllib.request.Request(f'http://127.0.0.1:{http}' + path,
                                 data=json.dumps(body).encode() if body is not None else None,
                                 method=method, headers=headers)
    try:
        with urllib.request.urlopen(req, timeout=3) as response:
            return response.status, json.loads(response.read())
    except urllib.error.HTTPError as response:
        return response.code, json.loads(response.read())


def start():
    global process
    assert hashlib.sha256(BINARY.read_bytes()).hexdigest() == BINARY_HASH, 'binary changed during verification'
    path = OUT / f'active-socket-process-{len(handles)+1}.log'
    handle = path.open('w')
    handles.append(handle)
    process = subprocess.Popen([str(BINARY)], cwd=ROOT, env=env, stdout=handle, stderr=subprocess.STDOUT)
    wait(lambda: call('GET', '/health/ready')[0] == 200)
    status, login = call('POST', '/auth/login', {'username': env['BOOTSTRAP_ADMIN_USERNAME'], 'password': env['BOOTSTRAP_ADMIN_PASSWORD']})
    assert status == 200
    return login['access_token']


def stop():
    global process
    started = time.monotonic()
    process.send_signal(signal.SIGTERM)
    code = process.wait(timeout=32)
    process = None
    assert code == 0, code
    return round(time.monotonic() - started, 3)


def snapshot(job):
    return json.loads(sql(f"SELECT json_build_object('status',status,'claims',claim_count,'token',lease_token,'error',error_code,'history',(SELECT count(*) FROM check_history WHERE job_id=j.job_id),'ledger',(SELECT count(*) FROM check_commit_ledger WHERE job_id=j.job_id)) FROM jobs j WHERE job_id='{job}'"))

try:
    # Derive an address actually assigned to this host; never trust arbitrary targets.
    interfaces = run(['ifconfig'])
    assert interfaces.returncode == 0
    addresses = re.findall(r'\binet ([0-9.]+)', interfaces.stdout)
    rfc1918 = [ipaddress.ip_network(c) for c in ('10.0.0.0/8', '172.16.0.0/12', '192.168.0.0/16')]
    owned = [ip for ip in addresses if any(ipaddress.ip_address(ip) in net for net in rfc1918)]
    assert owned, 'no owned RFC1918 interface address'
    target = owned[0]
    assert run(['docker', 'image', 'inspect', IMAGE]).returncode == 0, 'required image unavailable; do not pull'
    p = run(['docker', 'run', '-d', '--name', FIXTURE, '--label', 'appmon.g5.fixture=' + FIXTURE_ID, '-p', f'{target}:443:443', IMAGE, 'python', '-u', '-c', fixture_program])
    if p.returncode:
        owned_fixture = run(['docker', 'inspect', '--format', '{{index .Config.Labels "appmon.g5.fixture"}}', FIXTURE])
        created_fixture = owned_fixture.returncode == 0 and owned_fixture.stdout.strip() == FIXTURE_ID
        result = {'status': 'BLOCKED', 'operation': 'exclusive Docker local RFC1918 port443 fixture publish', 'target': target,
                  'error': p.stderr.strip(), 'no_existing_service_contacted': True}
        (OUT/'active-socket-results.json').write_text(json.dumps(result, indent=2)+'\n')
        print(json.dumps(result, indent=2))
        raise SystemExit(2)
    created_fixture = True
    binding = json.loads(run(['docker', 'inspect', '--format', '{{json .HostConfig.PortBindings}}', FIXTURE]).stdout)
    assert binding == {'443/tcp': [{'HostIp': target, 'HostPort': '443'}]}, binding
    wait(lambda: 'LISTENING' in fixture_logs())
    checks['fixture_exclusively_published_on_owned_rfc1918_ip_443'] = True
    sql(f'CREATE DATABASE {DB}', database='postgres')
    created_db = True
    for command in ('migrate', 'bootstrap-admin'):
        p = run([str(BINARY), command], env=env, cwd=ROOT)
        assert p.returncode == 0, p.stderr
    policy = json.dumps({'private_target_allowlist': [{'host': target, 'cidrs': [target+'/32'], 'ports': [443], 'schemes': ['https']}]})
    sql("INSERT INTO app_config(key,value) VALUES('network_policy','"+policy+"') ON CONFLICT(key) DO UPDATE SET value=EXCLUDED.value;")
    token = start()
    assert call('POST', '/monitor/domains', {'domains': [target]}, token)[0] == 200
    job = wait(lambda: sql(f"SELECT job_id FROM jobs WHERE domain='{target}' ORDER BY submitted_at LIMIT 1"))
    wait(lambda: 'HANDSHAKE_BYTES' in fixture_logs())
    before = snapshot(job)
    assert before['status'] == 'running' and before['history'] == 0 and before['ledger'] == 0, before
    checks['real_backend_has_active_tls_clienthello_to_owned_stall_fixture'] = True
    elapsed = stop()
    wait(lambda: 'EOF' in fixture_logs() or 'CLOSED' in fixture_logs(), seconds=5)
    cancelled = snapshot(job)
    assert cancelled['status'] == 'running' and cancelled['history'] == 0 and cancelled['ledger'] == 0, cancelled
    checks['sigterm_exits_cleanly_and_closes_active_tls_socket'] = True
    checks['cancelled_network_has_no_committed_history_or_ledger'] = True
    fixture_output = fixture_logs()
    assert 'HANDSHAKE_BYTES' in fixture_output and 'FIRST 22' in fixture_output, fixture_output
    (OUT/'active-socket-fixture.log').write_text(fixture_output)
    p = run(['docker', 'rm', '-f', FIXTURE])
    assert p.returncode == 0, p.stderr
    created_fixture = False
    # Reconcile an operator pause while backend is stopped. No listener remains.
    sql(f"UPDATE monitored_domains SET in_use=false,generation=generation+1 WHERE domain='{target}';UPDATE jobs SET lease_until=clock_timestamp()-interval '1 second',network_not_after=clock_timestamp()-interval '10 seconds' WHERE job_id='{job}';UPDATE monitor_domain_state SET active_lease_until=clock_timestamp()-interval '1 second';")
    start()
    wait(lambda: snapshot(job)['status'] == 'cancelled')
    after = snapshot(job)
    assert after['history'] == 0 and after['ledger'] == 0 and after['claims'] == 1, after
    checks['restart_reconciles_paused_generation_without_duplicate_or_redial'] = True
    stop()
    for handle in handles:
        handle.flush()
    checks['both_processes_logged_shutdown_complete'] = all('shutdown complete' in Path(handle.name).read_text() for handle in handles)
    assert checks['both_processes_logged_shutdown_complete']
    assert hashlib.sha256(BINARY.read_bytes()).hexdigest() == BINARY_HASH, 'binary changed during verification'
    result = {'status': 'PASS', 'target': target+':443', 'fixture_image': IMAGE, 'database': DB,
              'binary_sha256': BINARY_HASH, 'checks': checks,
              'before_sigterm': before, 'after_sigterm': cancelled, 'after_restart': after,
              'sigterm_elapsed_seconds': elapsed,
              'limits': ['Fixture stalls a real TLS ClientHello and never completes HTTP/TLS.',
                         'Lease timestamps advanced only in the owned disposable database; lifecycle pause applied while backend stopped.',
                         'This verifies cancellation and durable reconciliation; normal recovery-to-commit is covered by process-recovery.py.',
                         'No production targets, Telegram credentials, public IP targets, routing changes, or production data.']}
    (OUT/'active-socket-results.json').write_text(json.dumps(result, indent=2)+'\n')
    print(json.dumps(result, indent=2))
finally:
    if process is not None and process.poll() is None:
        process.kill()
        process.wait(timeout=5)
    for handle in handles:
        handle.close()
    # Delete only a fixture whose creation or ownership label this run established.
    if created_fixture:
        run(['docker', 'rm', '-f', FIXTURE])
    if created_db:
        sql(f"SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname='{DB}';", database='postgres')
        sql(f'DROP DATABASE IF EXISTS {DB}', database='postgres')
