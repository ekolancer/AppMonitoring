"""Replay synthetic classifier fixtures without HTTP/DNS, app startup or production data."""
import asyncio
from datetime import datetime, timedelta, timezone
import json
import os
from pathlib import Path
import sys
from unittest.mock import AsyncMock, MagicMock, patch

root = Path(__file__).resolve().parents[1]
run = Path('/private/tmp/netwatch-phase0-baseline')
os.environ.clear()
os.environ.update({'DATABASE_URL': 'sqlite:///' + str(run / 'fixture-probe.db'), 'BACKUP_DIR': str(run / 'backups'), 'SECRET_KEY': 'synthetic-probe-only', 'ADMIN_USERNAME': 'fixture-admin', 'ADMIN_PASSWORD': 'synthetic-probe-only'})
sys.path.insert(0, str(run / 'backend'))

def deny_network(event, args):
    if event in {'socket.connect', 'socket.getaddrinfo', 'socket.sendto'}:
        raise RuntimeError('fixture probe forbids real network')

sys.addaudithook(deny_network)
import httpx
from checker import HTTPChecker, SSLChecker
from models import AppConfig, Base, CheckHistoryDB, IncidentDB, engine, get_session
import sla
import webshield

anchor = datetime(2026, 11, 26, tzinfo=timezone.utc)
class FixedDateTime(datetime):
    @classmethod
    def now(cls, tz=None):
        return anchor if tz else anchor.replace(tzinfo=None)

observations = []
def record(case_id, actual, expected):
    assert all(actual.get(key) == value for key, value in expected.items()), (case_id, actual, expected)
    observations.append({'case_id': case_id, 'actual': actual, 'expected_asserted': expected, 'result': 'pass'})

for case in json.loads((root / 'fixtures/http.json').read_text())['cases']:
    if 'status_code' not in case:
        continue
    response = httpx.Response(case['status_code'], content=case['body'].encode(), request=httpx.Request('GET', case['url']))
    result = HTTPChecker._build(response, 50.0, case['body'].encode())
    record(case['id'], {'online': result.online, 'status_code': result.status_code}, case['expected_current'])

with patch('checker.datetime', FixedDateTime):
    for case in json.loads((root / 'fixtures/tls.json').read_text())['cases']:
        cert = {'subject': ((('commonName','monitor.example.test'),),), 'issuer': ((('commonName','Synthetic CA'),),), 'subjectAltName': [('DNS','monitor.example.test')]}
        if case.get('days_after_anchor') is not None:
            cert['notAfter'] = (anchor + timedelta(days=case['days_after_anchor'])).strftime('%b %d %H:%M:%S %Y GMT')
        result = SSLChecker._build(cert, ('TLS_AES_256_GCM_SHA384','TLSv1.3',256), 'TLSv1.3', 'monitor.example.test', case['verified'], None, AppConfig())
        actual = {'valid': result.valid, 'verified': result.verified}
        if result.error:
            actual['error'] = result.error
        record(case['id'], actual, case['expected_current'])

async def probe_blackbox():
    for case in json.loads((root / 'fixtures/webshield.json').read_text())['cases']:
        if 'html' not in case:
            continue
        response = httpx.Response(200, content=case['html'].encode(), request=httpx.Request('GET','https://monitor.example.test/'))
        stream = AsyncMock()
        stream.__aenter__.return_value = response
        client = MagicMock()
        client.stream.return_value = stream
        outer = AsyncMock()
        outer.__aenter__.return_value = client
        with patch('webshield._assert_public_http_url', new=AsyncMock()), patch('webshield.httpx.AsyncClient', return_value=outer):
            result = await webshield.trigger_blackbox_scan(webshield.BlackboxScanReq(url='https://monitor.example.test/'), _=None)
        actual = {'findings_count': result['findings_count'], 'risk_level': result['risk_level']}
        if result['findings']:
            actual['finding_type'] = result['findings'][0]['type']
        record(case['id'], actual, case['expected_current'])

asyncio.run(probe_blackbox())
# A separate disposable database, never the application's active data.
Base.metadata.drop_all(engine)
Base.metadata.create_all(engine)
with get_session() as session, patch('sla.datetime', FixedDateTime):
    start = anchor.replace(day=1)
    end = anchor
    result = sla.calculate_sla(session, 'empty.example.test', start, end)
    record('SLA-NO-DATA', {'total_checks': result.total_checks, 'uptime_pct': result.uptime_pct}, {'total_checks':0,'uptime_pct':0.0})
    for i, online in enumerate([True,True,False,True]):
        session.add(CheckHistoryDB(domain='monitor.example.test',checked_at=start+timedelta(minutes=i),http_online=online))
    session.commit()
    result = sla.calculate_sla(session, 'monitor.example.test', start, end)
    record('SLA-SAMPLE-COUNTS', {'total_checks': result.total_checks, 'online_checks': result.online_checks,'uptime_pct': result.uptime_pct}, {'total_checks':4,'online_checks':3,'uptime_pct':75.0})
    session.add(IncidentDB(domain='cross.example.test',started_at=start-timedelta(minutes=1),resolved_at=start+timedelta(minutes=1),duration_secs=120,resolved=True))
    session.commit()
    result = sla.calculate_sla(session, 'cross.example.test', start, end)
    record('SLA-CROSS-PERIOD', {'incident_count':result.incident_count,'downtime_secs':result.downtime_secs}, {'incident_count':0,'downtime_secs':0})

(root / 'evidence/fixture-observations.json').write_text(json.dumps({'evidence_kind':'executed-source-fixture-replay','source_copy':str(run / 'backend'),'observations':observations,'limitations':['HTTP/TLS result builders replayed, not live handshake','Blackbox URL guard bypassed under mock: tests classifier only','SLA uses SQLite fallback, not PostgreSQL CAGG','No report PDF rendering or agent runtime tested','Target expectations not asserted as current behavior']},indent=2)+'\n')
print(f'{len(observations)} fixture observations passed (legacy behavior, not target acceptance)')
