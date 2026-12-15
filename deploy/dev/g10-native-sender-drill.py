#!/usr/bin/env python3
"""Run the candidate's sender recovery tests in a disposable, offline native DB."""
import datetime
import hashlib
import json
import os
from pathlib import Path
import secrets
import subprocess
import time

DB_IMAGE = 'sha256:8b12100d9633f34465d87d96516757f35966087b10b8e97d9ebafdd7ebd1407e'
PILOT_IMAGE = 'sha256:5c25c8c616169995ba7c5b46c5c53ae066bfaf1adf071a87f8ad976e0fc29202'


def command(args, timeout=120):
    result = subprocess.run(args, capture_output=True, text=True, timeout=timeout)
    if result.returncode:
        raise RuntimeError('DRILL_COMMAND_FAILED: ' + ' '.join(args[:3]))
    return result.stdout


def main():
    os.umask(0o077)
    ident = 'appmon-dev-ops-' + datetime.datetime.now(datetime.timezone.utc).strftime('%Y%m%d%H%M%S')
    root = Path.home() / 'appmon-ops-evidence' / ident
    root.mkdir(parents=True, mode=0o700)
    env = root / 'fixture.env'
    password = secrets.token_hex(24)
    env.write_text('POSTGRES_USER=appmon\nPOSTGRES_DB=phase3_ops\nPOSTGRES_PASSWORD=' + password +
                   '\nTEST_DATABASE_URL=postgres://appmon:' + password + '@127.0.0.1:5432/phase3_ops\n')
    label = 'appmon.ops.drill=' + ident
    db, tests, volume = ident + '-db', ident + '-sender', ident + '-data'
    before = command(['docker', 'ps', '--format', '{{.Names}} {{.ID}}']).splitlines()
    report = {'id': ident, 'status': 'FAIL', 'started_at': datetime.datetime.now(datetime.timezone.utc).isoformat(),
              'pilot_image': PILOT_IMAGE, 'database_image': DB_IMAGE,
              'live_telegram': False, 'fixture_egress': 'network none; tests share DB loopback namespace',
              'production_changed': False, 'phase11_authorized': False, 'cleanup_pass': False}
    try:
        command(['docker', 'volume', 'create', '--label', label, volume])
        command(['docker', 'run', '-d', '--pull', 'never', '--name', db, '--label', label,
                 '--network', 'none', '--cpus', '1', '--memory', '1g', '--pids-limit', '128',
                 '--env-file', str(env), '-v', volume + ':/var/lib/postgresql/data', DB_IMAGE])
        for _ in range(90):
            ready = subprocess.run(['docker', 'exec', db, 'pg_isready', '-h', '127.0.0.1', '-U', 'appmon'],
                                   capture_output=True, timeout=5)
            if ready.returncode == 0:
                break
            time.sleep(1)
        else:
            raise RuntimeError('FIXTURE_DB_NOT_READY')
        started = time.monotonic()
        result = subprocess.run(['docker', 'run', '--pull', 'never', '--name', tests, '--label', label,
                                 '--network', 'container:' + db, '--read-only', '--cap-drop', 'ALL',
                                 '--security-opt', 'no-new-privileges', '--cpus', '1', '--memory', '1g',
                                 '--pids-limit', '64', '--tmpfs', '/tmp:rw,nosuid,noexec,size=64m,mode=1777',
                                 '--env-file', str(env), '--entrypoint', '/usr/local/bin/appmon-pilot',
                                 PILOT_IMAGE, 'alert_delivery::tests::', '--ignored', '--nocapture', '--test-threads=1'],
                                capture_output=True, text=True, timeout=240)
        safe = (result.stdout + result.stderr).replace(password, '[REDACTED]')
        (root / 'sender-tests.log').write_text(safe)
        report.update(test_seconds=time.monotonic() - started, test_exit=result.returncode,
                      log_sha256=hashlib.sha256(safe.encode()).hexdigest())
        if result.returncode or '2 passed; 0 failed' not in safe:
            raise RuntimeError('NATIVE_SENDER_TESTS_FAILED')
        report['status'] = 'PASS_NATIVE_SENDER_DRILL'
    except (OSError, RuntimeError, subprocess.SubprocessError) as error:
        report['error_type'] = type(error).__name__
    finally:
        for name in (tests, db):
            subprocess.run(['docker', 'rm', '-f', '-v', name], capture_output=True, timeout=60)
        subprocess.run(['docker', 'volume', 'rm', volume], capture_output=True, timeout=60)
        env.unlink(missing_ok=True)
        remaining = command(['docker', 'ps', '-aq', '--filter', 'label=' + label]).strip()
        volumes = command(['docker', 'volume', 'ls', '-q', '--filter', 'label=' + label]).strip()
        report['cleanup_pass'] = not remaining and not volumes and not env.exists()
        after = command(['docker', 'ps', '--format', '{{.Names}} {{.ID}}']).splitlines()
        report['existing_containers_unchanged'] = sorted(before) == sorted(after)
        if not report['cleanup_pass'] or not report['existing_containers_unchanged']:
            report['status'] = 'FAIL'
        report['finished_at'] = datetime.datetime.now(datetime.timezone.utc).isoformat()
        (root / 'report.json').write_text(json.dumps(report, indent=2) + '\n')
        print(json.dumps(report), flush=True)


if __name__ == '__main__':
    main()
