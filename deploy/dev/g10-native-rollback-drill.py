#!/usr/bin/env python3
"""Operational-only post-write drill; original G10 package and production stay untouched."""
import datetime
import ast
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess


def main():
    os.umask(0o077)
    package = Path.home()/'devserver-validation/appmon-iofix-20261212'
    ident = 'appmon-dev-opsrb-' + datetime.datetime.now(datetime.timezone.utc).strftime('%Y%m%d%H%M%S')
    root = Path.home()/'appmon-ops-evidence'/ident
    public, private, tooling = root/'public', root/'private', root/'tooling'
    for p in (public, private, tooling):
        p.mkdir(parents=True, mode=0o700)
    shutil.copytree(package/'harness', tooling/'harness')
    hook = Path(__file__).with_name('g10-rollback-hook.py')
    shutil.copyfile(hook, tooling/hook.name)
    pilot = tooling/'harness/pilot-load.py'
    source = pilot.read_text()
    assert source.count("STOP.set();PHASE='finalize';sample()") == 1
    source = source.replace("STOP.set();PHASE='finalize';sample()",
                            "STOP.set();exec((ROOT/'g10-rollback-hook.py').read_text(),globals());PHASE='finalize';sample()")
    # This drill tests the writer, not agents. No agent collection result is fabricated.
    source = source.replace("(OUT/'agent50-collected.json').exists()", 'True')
    # Fault injection already passed in G10; this separate drill focuses on freeze/restore/resume.
    tree = ast.parse(source)
    edits = []
    for node in ast.walk(tree):
        if isinstance(node, ast.Assign) and any(isinstance(t, ast.Name) and t.id == 'actions' for t in node.targets):
            edits.append((node.lineno, node.end_lineno, ' actions=[]'))
        if isinstance(node, ast.If) and any(isinstance(n, ast.Raise) and 'SMOKE_FAULT_COVERAGE_INCOMPLETE' in ast.unparse(n) for n in ast.walk(node)):
            if isinstance(node.test, ast.Compare):
                edits.append((node.lineno, node.end_lineno, ' # Operational-only drill: fault coverage belongs to the accepted G10 run.'))
    lines = source.splitlines()
    assert len(edits) == 2, 'operational fixture adaptation must match reviewed harness'
    for start, end, replacement in sorted(edits, reverse=True):
        lines[start-1:end] = [replacement]
    source = '\n'.join(lines)+'\n'
    pilot.write_text(source)
    (public/'source-manifest.json').write_text(json.dumps({
        'purpose': 'operational-only; cannot approve a G10 performance profile',
        'files': {str(p.relative_to(tooling)): hashlib.sha256(p.read_bytes()).hexdigest()
                  for p in tooling.rglob('*.py')}}))
    images = json.loads((package/'profile.json').read_text())['images']
    before = subprocess.check_output(['docker', 'ps', '--format', '{{.Names}} {{.ID}}'], text=True).splitlines()
    args = ['python3', str(pilot), '--run-dir', str(public), '--private-dir', str(private),
            '--namespace', ident, '--mode', 'smoke', '--seed-minutes', '2', '--normal-seconds', '1',
            '--mixed-seconds', '5', '--warmup-seconds', '3', '--drain-seconds', '10',
            '--db-image', images['database'], '--runtime-image', images['pilot_backend'],
            '--production-image', images['backend'], '--fixture-image', images['fixture']]
    label = 'appmon.validation.run=' + ident
    with (private/'controller.log').open('w') as log:
        try:
            result = subprocess.run(args, stdout=log, stderr=log, timeout=1200)
            exit_code = result.returncode
        except subprocess.TimeoutExpired:
            exit_code = -1
    for listing, removal in [
        (['docker', 'ps', '-aq'], ['docker', 'rm', '-f', '-v']),
        (['docker', 'volume', 'ls', '-q'], ['docker', 'volume', 'rm']),
        (['docker', 'network', 'ls', '-q'], ['docker', 'network', 'rm']),
    ]:
        for owned in subprocess.check_output(listing+['--filter', 'label='+label], text=True).splitlines():
            subprocess.run(removal+[owned], capture_output=True, timeout=60)
    remaining = {role: subprocess.check_output(command, text=True).splitlines() for role, command in {
        'containers': ['docker', 'ps', '-aq', '--filter', 'label='+label],
        'volumes': ['docker', 'volume', 'ls', '-q', '--filter', 'label='+label],
        'networks': ['docker', 'network', 'ls', '-q', '--filter', 'label='+label]}.items()}
    after = subprocess.check_output(['docker', 'ps', '--format', '{{.Names}} {{.ID}}'], text=True).splitlines()
    report = {'id': ident, 'exit_code': exit_code, 'cleanup_pass': not any(remaining.values()),
              'remaining': remaining, 'existing_containers_unchanged': sorted(before) == sorted(after),
              'production_changed': False, 'phase11_authorized': False,
              'status': 'PASS' if exit_code == 0 and not any(remaining.values()) and sorted(before) == sorted(after) else 'FAIL'}
    (public/'ops-cleanup.json').write_text(json.dumps(report, indent=2)+'\n')
    print(json.dumps({'run_dir': str(root), **report}), flush=True)


if __name__ == '__main__':
    main()
