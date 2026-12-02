#!/usr/bin/env python3
"""Run verification image against the built Linux binary with explicit budgets."""
import argparse
import json
import pathlib
import subprocess

root = pathlib.Path(__file__).resolve().parents[4]
evidence = pathlib.Path(__file__).resolve().parent
parser = argparse.ArgumentParser()
parser.add_argument('--agent-image', default='appmon-agent:phase10-release-amd64')
args = parser.parse_args()
commands = []
def call(args, timeout=300):
    commands.append(args)
    result = subprocess.run(args, cwd=root, text=True, capture_output=True, timeout=timeout)
    if result.returncode:
        raise RuntimeError(json.dumps({'command': args, 'exit_code': result.returncode, 'stdout': result.stdout[-10000:], 'stderr': result.stderr[-10000:]}))
    return result

build = call(['docker', 'build', '--platform', 'linux/amd64', '-f', 'agent/Dockerfile.verify', '--build-arg', 'VERIFY_AGENT_IMAGE=' + args.agent_image, '-t', 'appmon-agent-verify:phase10-amd64', '.'], timeout=600)
(evidence / 'linux-package-build.log').write_text(build.stdout + build.stderr)
identity = call(['docker', 'image', 'inspect', args.agent_image, 'appmon-agent-verify:phase10-amd64', '--format', '{{.Id}} {{.Architecture}}']).stdout.strip().splitlines()
versions = call(['docker', 'run', '--rm', '--network', 'none', 'appmon-agent-verify:phase10-amd64', 'systemd-analyze', '--version']).stdout.strip()
# Offline unit validation parses directives/dependencies and resolves ExecStart; it does not start systemd.
unit = call(['docker', 'run', '--rm', '--network', 'none', '--read-only', '--tmpfs', '/tmp:rw,nosuid,noexec,size=32m', 'appmon-agent-verify:phase10-amd64', 'systemd-analyze', 'verify', '/work/agent/deploy/appmon-agent.service'])
packaging = call(['docker', 'run', '--rm', '--network', 'none', '--read-only', '--tmpfs', '/tmp:rw,nosuid,noexec,size=32m', 'appmon-agent-verify:phase10-amd64', 'python3', '/work/docs/migration/phase-9/evidence/packaging-check.py', '--binary', '/usr/local/bin/appmon-agent'])
(evidence / 'packaging-linux-results.json').write_text(packaging.stdout)
resource = call(['docker', 'run', '--rm', '--network', 'none', '--cpus', '.25', '--memory', '256m', '--memory-swap', '256m', '--pids-limit', '32', '--ulimit', 'nofile=256:256', '--read-only', '--tmpfs', '/tmp:rw,nosuid,noexec,size=128m', 'appmon-agent-verify:phase10-amd64', 'python3', '/work/docs/migration/phase-9/evidence/resource-check.py', '--binary', '/usr/local/bin/appmon-agent'], timeout=240)
(evidence / 'resource-linux-results.json').write_text(resource.stdout)
result = {'status': 'PASS', 'image_identities': identity, 'systemd_version': versions, 'unit_verify': {'exit_code': unit.returncode, 'stdout': unit.stdout, 'stderr': unit.stderr, 'scope': 'offline systemd-analyze verify; systemd not booted'}, 'resource_scope': 'Linux container .25CPU/256MiB, no network, read-only filesystem, tmpfs128MiB, PIDs32, FD256', 'commands': commands}
(evidence / 'linux-package-results.json').write_text(json.dumps(result, indent=2) + '\n')
print(json.dumps(result, indent=2))
