#!/usr/bin/env python3
"""Fase 10: update dev images and explicitly enable BNPB monitoring; preserve data and keys."""
import argparse
import base64
import datetime
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess

OLD_IMAGES = {
    'backend': {'sha256:e64b08499d3e86a960bbf366a13ddb9c1a2e20e9bb7468e2e4fc2a33aa986973',
                'sha256:41b1b5e0c4c53b181348124656dcbc9a6130064393782d5b021f419116b58cf3'},
    'frontend': {'sha256:1be3c1c2fbf74cc7bf912b61ab8ed661bae6a9e8e3aad4bcaebc3c474cb22218',
                 'sha256:9c195e4e26bdfc1f160e2e5c02a3e5045b3c262e73a7c88fa07ff067d934ad67'},
}


def digest(path):
    h = hashlib.sha256()
    with path.open('rb') as stream:
        for block in iter(lambda: stream.read(1048576), b''):
            h.update(block)
    return h.hexdigest()


def main():
    os.umask(0o077)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--directory', type=Path, default=Path.home() / 'appmon-dev')
    parser.add_argument('--check-only', action='store_true')
    parser.add_argument('--rollback', type=Path, help='private before-bnpb directory printed by update')
    args = parser.parse_args()
    root = args.directory.expanduser().resolve()
    bundle = Path(__file__).resolve().parent
    manifest = json.loads((bundle / 'update-manifest.json').read_text())
    for name, expected in manifest['files'].items():
        file = bundle / name
        if Path(name).name != name or file.is_symlink() or not file.is_file() or digest(file) != expected:
            raise SystemExit('Missing, unsafe or checksum-mismatched update member: ' + name)
    for name in ['private/installed.json', 'private/runtime.env', 'compose.yaml', 'manifest.json', 'dev.py']:
        file = root / name
        if file.is_symlink() or not file.is_file():
            raise SystemExit('Existing regular dev installation required: ' + name)
    config = json.loads((root / 'compose.yaml').read_text())
    for service, images in OLD_IMAGES.items():
        if config['services'][service]['image'] not in images | {manifest['images'][service]}:
            raise SystemExit('Unexpected installed image: ' + service)
    base = ['docker', 'compose', '--env-file', str(root / 'private/runtime.env'), '-p',
            'appmon-dev', '-f', str(root / 'compose.yaml')]

    def run(command, capture=False):
        result = subprocess.run(command, cwd=root, check=True, text=True,
                                stdout=subprocess.PIPE if capture else None)
        return result.stdout if capture else None

    def offline(*command):
        output = run(base + ['run', '--rm', '--no-deps', '-T', '-e', 'APPMON_MAINTENANCE=1',
                             'backend', 'dev-network-policy', *map(str, command)], True)
        return json.loads(output.strip().splitlines()[-1])

    def write_config(value):
        (root / 'compose.yaml').write_text(json.dumps(value, indent=2) + '\n')
        installed = json.loads((root / 'manifest.json').read_text())
        installed['files']['compose.yaml'] = digest(root / 'compose.yaml')
        (root / 'manifest.json').write_text(json.dumps(installed, indent=2) + '\n')

    active = run(['docker', 'ps', '-q', '--filter', 'label=appmon.validation.run'], True)
    if active.strip():
        raise SystemExit('Stop the active validation workload before updating dev')
    if args.rollback:
        saved = args.rollback.expanduser().resolve()
        if saved.parent != root / 'private' or not saved.name.startswith('before-bnpb-'):
            raise SystemExit('Rollback directory must be private/before-bnpb-* in this installation')
        before = json.loads((saved / 'policy-before.json').read_text())
        after = json.loads((saved / 'policy-after.json').read_text())
        previous = json.loads((saved / 'compose.yaml').read_text())
        for service, images in OLD_IMAGES.items():
            if previous['services'][service]['image'] not in images | {manifest['images'][service]}:
                raise SystemExit('Unexpected rollback image')
        if any(config['services'][s]['image'] != manifest['images'][s] for s in OLD_IMAGES):
            raise SystemExit('Rollback requires current BNPB images; restore policy before reverting images')
        if args.check_only:
            print('Rollback prerequisites verified; configuration revision is checked at apply time')
            return
        run(base + ['stop', 'frontend', 'backend'])
        current = offline('snapshot')
        if current != after:
            raise SystemExit('Configuration changed since update; stopped safely. Review policy before rollback.')
        encoded = base64.b64encode(json.dumps(before['network_policy']).encode()).decode()
        restored = offline('restore', current['revision'], encoded)
        (saved / 'policy-rollback.json').write_text(json.dumps(restored, indent=2) + '\n')
        write_config(previous)
        run(['python3', str(root / 'dev.py'), 'start'])
        print(json.dumps({'status': 'ROLLED_BACK', 'config': restored, 'database_restored': False}))
        return
    print('Checks passed. Apply enables bnpb.go.id/subdomains, including internal DNS IPs, on HTTP 80/HTTPS 443.')
    if args.check_only:
        return
    run(['python3', str(root / 'dev.py'), 'backup'])
    saved = root / 'private' / ('before-bnpb-' + datetime.datetime.now(datetime.timezone.utc).strftime('%Y%m%dT%H%M%S%fZ'))
    saved.mkdir(mode=0o700)
    for name in ['compose.yaml', 'manifest.json']:
        shutil.copy2(root / name, saved / name)
    run(base + ['stop', 'frontend', 'backend'])
    try:
        run(['docker', 'load', '-i', str(bundle / 'images-bnpb.tar')])
        for service, image in manifest['images'].items():
            config['services'][service]['image'] = image
        write_config(config)
        before = offline('snapshot')
        (saved / 'policy-before.json').write_text(json.dumps(before, indent=2) + '\n')
        after = offline('enable', before['revision'])
        (saved / 'policy-after.json').write_text(json.dumps(after, indent=2) + '\n')
        run(['python3', str(root / 'dev.py'), 'start'])
    except (subprocess.CalledProcessError, ValueError, OSError):
        raise SystemExit('Update incomplete; data and keys retained. Workers may be stopped. Preserve ' + str(saved) + ' and inspect logs before retry/rollback.')
    print(json.dumps({'status': 'UPDATED', 'phase': 10, 'config_backup': str(saved),
                      'revision_before': before['revision'], 'revision_after': after['revision'],
                      'images': manifest['images'], 'database_reimported': False,
                      'network_policy': after['network_policy']}))


if __name__ == '__main__':
    main()
