"""Run the existing test suite in a disposable copy, with socket egress denied."""
import json
import os
from pathlib import Path
import sys

run_root = Path('/private/tmp/netwatch-phase0-baseline')
evidence = Path(__file__).resolve().parent
backend = run_root / 'backend'
# No production environment/config is inherited by application imports.
keep = {k: v for k, v in os.environ.items() if k in {'PATH', 'TMPDIR', 'LANG', 'LC_ALL', 'SYSTEMROOT'}}
os.environ.clear()
os.environ.update(keep)
os.environ.update({
    'DATABASE_URL': 'sqlite:///test_netwatch.db',
    'BACKUP_DIR': str(run_root / 'backups'),
    'SECRET_KEY': 'phase0-synthetic-signing-key-not-for-deployment',
    'ADMIN_USERNAME': 'phase0-admin',
    'ADMIN_PASSWORD': 'phase0-synthetic-password',
    'TOKEN_EXPIRE_HOURS': '1',
    'PYTEST_DISABLE_PLUGIN_AUTOLOAD': '1',
    'TZ': 'UTC',
})
(run_root / 'backups').mkdir(exist_ok=True)
os.chdir(backend)
sys.path.insert(0, str(backend))
blocked = []

def deny_network(event, args):
    if event in {'socket.connect', 'socket.getaddrinfo', 'socket.gethostbyname', 'socket.gethostbyaddr', 'socket.sendto'}:
        blocked.append(event)
        raise OSError('phase0 harness: real network disabled; use test mocks')

sys.addaudithook(deny_network)
import pytest
code = pytest.main(['-p', 'pytest_asyncio.plugin', '-q', '-ra', '--tb=short', '--junitxml=' + str(evidence / 'pytest-results.xml')])
(evidence / 'network-guard.json').write_text(json.dumps({'policy':'deny real socket egress and DNS; mocked calls still allowed','blocked_events':blocked,'pytest_exit_code':int(code)},indent=2)+'\n')
raise SystemExit(code)
