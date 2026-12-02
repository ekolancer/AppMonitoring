#!/usr/bin/env python3
"""Check the shipped example and unit; optional real binary config parser."""
import argparse
import configparser
import json
import pathlib
import subprocess
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[4]
parser = argparse.ArgumentParser()
parser.add_argument('--binary', type=pathlib.Path)
args = parser.parse_args()
config_path = ROOT / 'agent/deploy/config.example.json'
config = json.loads(config_path.read_text())
unit = configparser.ConfigParser(interpolation=None, strict=False)
unit.optionxform = str
unit.read(ROOT / 'agent/deploy/appmon-agent.service')
s = unit['Service']
assert s['User'] == 'appmon-agent' and s['Group'] == 'appmon-agent'
assert s['CapabilityBoundingSet'] == '' and s['NoNewPrivileges'] == 'yes'
assert s['ProtectSystem'] == 'strict' and s['ReadWritePaths'] == config['state_dir']
assert s['StateDirectoryMode'] == '0700' and s['UMask'] == '0077'
assert s['MemoryMax'] == '256M' and s['CPUQuota'] == '25%'
assert s['LimitNOFILE'] == '256' and s['TasksMax'] == '32'
assert s['ExecStart'] == '/opt/appmon-agent/current/appmon-agent run --config /etc/appmon-agent/config.json'
assert config['allow_insecure_loopback'] is False
assert config['max_file_bytes'] == 2097152
assert config['queue_capacity'] == 1024
assert config['spool_max_bytes'] == 67108864 and config['spool_max_items'] == 10000
result = {'status': 'PASS_STATIC', 'example_fields': sorted(config), 'systemd_runtime': 'not exercised by this check'}
if args.binary:
    with tempfile.TemporaryDirectory(prefix='appmon-package-') as directory:
        base = pathlib.Path(directory).resolve()
        (base / 'watch').mkdir()
        (base / 'api-key').write_text('fixture-' + 'a' * 64)
        (base / 'api-key').chmod(0o600)
        fixture = dict(config, watch_roots=[str(base / 'watch')], exclusions=[], state_dir=str(base / 'state'), credential_file=str(base / 'api-key'))
        fixture_path = base / 'config.json'
        fixture_path.write_text(json.dumps(fixture))
        completed = subprocess.run([str(args.binary.resolve()), 'check-config', '--config', str(fixture_path)], capture_output=True, text=True, timeout=15)
        result['binary_exit_code'] = completed.returncode
        result['binary_output'] = completed.stdout.strip()
        if completed.returncode:
            raise SystemExit(completed.stderr)
        result['status'] = 'PASS_STATIC_AND_BINARY_CONFIG'
print(json.dumps(result, indent=2))
