"""Verify real worker process shutdown, lease expiry, and durable result uniqueness."""
import importlib.util
import json
from pathlib import Path
import re
import tempfile
import uuid


spec = importlib.util.spec_from_file_location(
    "restore_fixture", Path(__file__).with_name("restore-roundtrip-fixture.py")
)
fixture_tools = importlib.util.module_from_spec(spec)
spec.loader.exec_module(fixture_tools)
Fixture = fixture_tools.Fixture
docker = fixture_tools.docker
until = fixture_tools.until
HOST = fixture_tools.NATIVE

PROBE_CONFIG = """
pid /tmp/fixture-nginx.pid;
events {}
http {
    server {
        listen 80;
        location = /fixture-connections { stub_status; }
        location / {
            set $fixture_rate 0;
            if (-f /fixture/slow) { set $fixture_rate 1; }
            limit_rate $fixture_rate;
            return 200 'slow fixture response with enough bytes to keep the network check in flight';
        }
    }
}
"""


def job_snapshot(fixture, job):
    return json.loads(fixture.sql(f"""
        SELECT json_build_object(
            'status', j.status, 'claim_count', j.claim_count,
            'recovery_count', j.recovery_count, 'fence', j.lease_token,
            'lease_epoch', EXTRACT(EPOCH FROM j.lease_until),
            'finish_epoch', EXTRACT(EPOCH FROM j.finished_at),
            'unexpired', j.lease_until > clock_timestamp(),
            'domain_fence_matches', s.active_job_id=j.job_id AND s.active_lease_token=j.lease_token,
            'history_rows', (SELECT count(*) FROM check_history WHERE job_id=j.job_id),
            'ledger_rows', (SELECT count(*) FROM check_commit_ledger WHERE job_id=j.job_id)
        )
        FROM jobs j JOIN monitor_domain_state s USING (domain_id)
        WHERE j.job_id='{job}'
    """))


def target_is_serving_probe(fixture):
    # The status request itself is one connection. A second connection is the held probe.
    reply = docker("exec", "-i", fixture.server, "timeout", "5", "bash", "-c",
                   f"exec 3<>/dev/tcp/{HOST}/80 && cat >&3 && cat <&3",
                   data=b"GET /fixture-connections HTTP/1.1\r\nHost: fixture\r\nConnection: close\r\n\r\n")
    connections = re.search(rb"Active connections: (\d+)", reply.stdout)
    return connections is not None and int(connections[1]) >= 2


def assert_committed(fixture, job, first_fence, first_expiry):
    state = job_snapshot(fixture, job)
    assert state["status"] == "completed", state
    assert state["claim_count"] == 2 and state["recovery_count"] == 1, state
    assert state["history_rows"] == state["ledger_rows"] == 1, state
    assert state["finish_epoch"] >= first_expiry, state
    attempts = json.loads(fixture.sql(f"""
        SELECT json_agg(json_build_object(
            'fence', lease_token, 'outcome', outcome, 'ended', ended_at IS NOT NULL
        ) ORDER BY lease_token)
        FROM monitor_job_attempts WHERE job_id='{job}'
    """))
    assert len(attempts) == 2 and all(attempt["ended"] for attempt in attempts), attempts
    assert [attempt["outcome"] for attempt in attempts] == ["pending", "committed"], attempts
    assert attempts[0]["fence"] == first_fence < attempts[1]["fence"], attempts
    assert fixture.sql(f"""
        SELECT count(*) FROM check_history h
        JOIN check_commit_ledger l ON l.job_id=h.job_id AND l.history_id=h.id AND l.checked_at=h.checked_at
        JOIN monitor_job_attempts a ON a.job_id=l.job_id AND a.lease_token=l.lease_token
        JOIN monitor_domain_state s ON s.domain_id=l.domain_id
        WHERE h.job_id='{job}' AND a.outcome='committed' AND h.http_status_code=200 AND h.http_online
          AND s.active_job_id IS NULL AND s.active_lease_owner IS NULL
    """) == "1"


def interrupt(fixture, *, graceful):
    token = fixture.login()
    slow = fixture.root / "probe" / "slow"
    slow.touch()
    payload = {"domains": [HOST], "timeout_seconds": 20, "override_pause": True}
    headers = {"Idempotency-Key": uuid.uuid4().hex}
    job = str(uuid.UUID(fixture.api("/jobs/monitoring", token, payload, headers, expected=202)["job_id"]))
    until(lambda: job_snapshot(fixture, job)["domain_fence_matches"], "active job owns its lease")
    until(lambda: target_is_serving_probe(fixture), "target is serving the throttled request", timeout=10)
    active = job_snapshot(fixture, job)
    assert active["status"] == "running" and active["unexpired"]
    assert active["history_rows"] == active["ledger_rows"] == 0

    if graceful:
        docker("stop", "-t", "15", fixture.server)
    else:
        docker("kill", "--signal", "KILL", fixture.server)
    exit_code = int(docker("wait", fixture.server).stdout)
    assert exit_code == (0 if graceful else 137), exit_code
    logs = docker("logs", fixture.server).stdout
    assert (b"shutdown complete" in logs) == graceful
    docker("rm", fixture.server)

    stranded = job_snapshot(fixture, job)
    assert stranded["status"] == "running" and stranded["unexpired"], stranded
    assert stranded["fence"] == active["fence"] and stranded["domain_fence_matches"], stranded
    assert stranded["history_rows"] == stranded["ledger_rows"] == 0, stranded
    slow.unlink()

    # Let PostgreSQL's real clock expire the original lease. No SQL rewrites the lease.
    fixture.start_backend()
    resumed = job_snapshot(fixture, job)
    assert resumed["unexpired"] and resumed["fence"] == stranded["fence"], resumed
    assert resumed["status"] == "running" and resumed["claim_count"] == 1, resumed
    assert resumed["history_rows"] == resumed["ledger_rows"] == 0, resumed
    token = fixture.login()
    until(lambda: fixture.completed_job(token, job), "recovered job commits after lease expiry", timeout=65)
    assert_committed(fixture, job, active["fence"], stranded["lease_epoch"])
    replay = fixture.api("/jobs/monitoring", token, payload, headers, expected=202)
    assert replay["job_id"] == job
    print(json.dumps({"signal": "SIGTERM" if graceful else "SIGKILL", "exit_code": exit_code,
                      "claims": 2, "recoveries": 1, "history_rows": 1, "ledger_rows": 1,
                      "replayed_job_id_matches": True}), flush=True)
    return job, active["fence"], stranded["lease_epoch"]


def drill(fixture):
    fixture.cli("migrate")
    fixture.cli("bootstrap-admin")
    policy = {
        "private_target_allowlist": [{
            "host": HOST, "cidrs": ["172.16.0.0/12", "192.168.0.0/16", "10.0.0.0/8"],
            "ports": [80, 443], "schemes": ["http", "https"],
        }],
        "domain_suffix_allowlist": [{"root": "fixture.test"}],
    }
    fixture.sql(f"""
        INSERT INTO app_config(key,value) VALUES('network_policy','{json.dumps(policy)}');
        INSERT INTO monitored_domains(domain,added_at,in_use,allow_http_fallback)
        VALUES('{HOST}',now(),false,true);
    """)
    fixture.start_backend()
    graceful = interrupt(fixture, graceful=True)
    abrupt = interrupt(fixture, graceful=False)
    fixture.stop_backend()
    fixture.start_backend()
    for job in (graceful, abrupt):
        assert_committed(fixture, *job)
    assert fixture.history(fixture.login(), HOST)["total"] == 2
    print("Both commits persisted across a further restart; history contains exactly two observations.")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="appmon-be21-") as temporary:
        fixture = Fixture(Path(temporary), label="be21")
        try:
            fixture.start(PROBE_CONFIG)
            drill(fixture)
        finally:
            fixture.clean()
