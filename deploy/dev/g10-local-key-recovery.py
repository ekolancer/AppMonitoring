#!/usr/bin/env python3
"""Validate locally recovered keys against an already isolated, verified restore DB."""
import base64
import datetime
import hashlib
import json
import os
from pathlib import Path
import secrets
import subprocess
import urllib.parse

IMAGE = 'sha256:d6f389e30c7b236f410425eaa32736dffeb3bacdec9cec340ea63ee5149b0640'
RESTORE = 'appmon_restore_g10_fixed_20261209'


def parse(path):
    return dict(line.split('=', 1) for line in path.read_text().splitlines() if '=' in line)


def main():
    os.umask(0o077)
    home = Path.home()
    active = home/'appmon-dev/private/runtime.env'
    key_meta = json.loads((home/'appmon-recovery/latest.json').read_text())
    recovered = Path(key_meta['key_file'])
    assert recovered.parent == home/'appmon-recovery' and not recovered.is_symlink()
    assert recovered.stat().st_mode & 0o777 == 0o600
    current, keys = parse(active), parse(recovered)
    names = ('JWT_SIGNING_KEYS_JSON', 'JWT_ACTIVE_KID', 'CONFIG_MASTER_KEY_B64', 'CONFIG_MASTER_KEY_ID')
    assert set(keys) == set(names) and all(keys[k] == current[k] for k in names)
    original_hash = hashlib.sha256(active.read_bytes()).hexdigest()
    url = urllib.parse.urlsplit(current['DATABASE_URL'])
    assert RESTORE.startswith('appmon_restore_')
    db_url = urllib.parse.urlunsplit((url.scheme, url.netloc.rsplit('@', 1)[0]+'@127.0.0.1:5432', '/'+RESTORE, '', ''))
    root = home/'appmon-ops-evidence'/('key-recovery-'+datetime.datetime.now(datetime.timezone.utc).strftime('%Y%m%dT%H%M%SZ'))
    root.mkdir(parents=True, mode=0o700)
    env = root/'offline.env'
    report = {'status': 'FAIL', 'key_file': str(recovered), 'restore_database': RESTORE,
              'image': IMAGE, 'same_host': True, 'independent_failure_domain': False,
              'normal_server_started': False, 'production_changed': False, 'phase11_authorized': False,
              'key_ring_matches_active': True}
    try:
        def check(master):
            settings = dict(keys, CONFIG_MASTER_KEY_B64=master, DATABASE_URL=db_url,
                            APPMON_MAINTENANCE='1', PASSWORD_HASH_POLICY='bcrypt', ROLLBACK_WINDOW_CLOSED='false')
            env.write_text(''.join(k+'='+v+'\n' for k,v in settings.items()))
            env.chmod(0o600)
            return subprocess.run(['docker', 'run', '--rm', '--pull', 'never',
                                   '--network', 'container:appmon-dev-db-1', '--read-only',
                                   '--cap-drop', 'ALL', '--security-opt', 'no-new-privileges',
                                   '--cpus', '1', '--memory', '256m', '--env-file', str(env),
                                   IMAGE, 'dev-network-policy', 'snapshot'],
                                  capture_output=True, text=True, timeout=60)
        positive = check(keys['CONFIG_MASTER_KEY_B64'])
        assert positive.returncode == 0
        assert 'revision' in json.loads(positive.stdout.strip().splitlines()[-1])
        negative = check(base64.b64encode(secrets.token_bytes(32)).decode())
        assert negative.returncode != 0
        report.update(status='PASS_LOCAL_KEY_RECOVERY', recovered_configuration_decrypts=True,
                      wrong_master_key_rejected=True, signing_key_configuration_validated=True)
    finally:
        env.unlink(missing_ok=True)
        report['temporary_credentials_removed'] = not env.exists()
        report['active_runtime_env_unchanged'] = hashlib.sha256(active.read_bytes()).hexdigest() == original_hash
        (root/'report.json').write_text(json.dumps(report, indent=2)+'\n')
        print(json.dumps(report), flush=True)


if __name__ == '__main__':
    main()
