"""Check request, queue, observation, incident, and metric correlation on the real backend."""
import importlib.util
import json
from pathlib import Path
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
PRIMARY = fixture_tools.NATIVE
SECONDARY = fixture_tools.LEGACY
PROBE = """
pid /tmp/fixture-nginx.pid;
events {}
http {
    server {
        listen 80;
        location / {
            if (-f /fixture/offline) { return 503 'offline fixture'; }
            return 200 'online fixture';
        }
    }
}
"""


def events(fixture):
    logs = docker("logs", fixture.server).stdout
    return logs, [json.loads(line)["fields"] for line in logs.splitlines()]


def submit(fixture, token, domains, key):
    payload = {"domains": domains, "override_pause": True}
    status, headers, body = fixture.request("/jobs/monitoring", token, payload, {"Idempotency-Key": key})
    assert status == 202, (status, body)
    data = json.loads(body)
    assert headers["x-request-id"] == data["request_id"]
    return str(uuid.UUID(data["job_id"])), str(uuid.UUID(data["request_id"]))


def drill(fixture):
    fixture.cli("migrate")
    fixture.cli("bootstrap-admin")
    policy = {
        "private_target_allowlist": [{
            "host": host, "cidrs": ["172.16.0.0/12", "192.168.0.0/16", "10.0.0.0/8"],
            "ports": [80, 443], "schemes": ["http", "https"],
        } for host in (PRIMARY, SECONDARY)],
        "domain_suffix_allowlist": [{"root": "fixture.test"}],
    }
    fixture.sql(f"""
        INSERT INTO app_config(key,value) VALUES
        ('network_policy','{json.dumps(policy)}'),
        ('alert_failure_threshold','1'), ('scheduler_interval','86400'), ('scheduler_interval_label','"24h"')
        ON CONFLICT(key) DO UPDATE SET value=excluded.value;
        INSERT INTO monitored_domains(domain,added_at,in_use,allow_http_fallback)
        VALUES('{PRIMARY}',now(),false,true),('{SECONDARY}',now(),false,true);
    """)
    fixture.start_backend()
    token = fixture.login()
    fixture.api("/health/live?private=fixture-query-sentinel")
    fixture.api("/auth/me", "fixture-auth-sentinel", expected=401)

    offline = fixture.root / "probe" / "offline"
    offline.touch()
    key = "fixture-idempotency-sentinel"
    opening_job, opening_request = submit(fixture, token, [PRIMARY], key)
    opened_result = until(lambda: fixture.completed_job(token, opening_job), "opening observation")
    assert opened_result["result"]["http"]["status_code"] == 503
    replay_job, replay_request = submit(fixture, token, [PRIMARY], key)
    assert replay_job == opening_job and replay_request != opening_request
    offline.unlink()

    closing_job, closing_request = submit(fixture, token, [PRIMARY], uuid.uuid4().hex)
    closed_result = until(lambda: fixture.completed_job(token, closing_job), "closing observation")
    assert closed_result["result"]["http"]["status_code"] == 200
    batch_job, batch_request = submit(fixture, token, [PRIMARY, SECONDARY], uuid.uuid4().hex)
    until(lambda: fixture.completed_job(token, batch_job), "batch completed")
    children = fixture.sql(f"SELECT job_id FROM jobs WHERE parent_job_id='{batch_job}' ORDER BY job_id").splitlines()
    assert len(children) == 2
    fixture.sql(f"UPDATE monitored_domains SET in_use=true WHERE domain='{SECONDARY}'")
    until(lambda: fixture.sql(f"""
        SELECT s.enabled FROM monitor_schedules s JOIN monitored_domains d USING(domain_id)
        WHERE d.domain='{SECONDARY}'
    """) == "t", "scheduler reconciles active domain")
    fixture.sql(f"""
        UPDATE monitor_schedules s SET next_due_at=clock_timestamp()-interval '1 second'
        FROM monitored_domains d WHERE d.domain='{SECONDARY}' AND d.domain_id=s.domain_id;
    """)
    scheduled = until(lambda: fixture.sql("""
        SELECT job_id FROM jobs WHERE job_type='monitoring' AND source_kind='scheduled'
        AND status='completed' LIMIT 1
    """), "scheduled observation completed")

    def recorded():
        logs, records = events(fixture)
        observations = [record for record in records if record.get("event") == "monitoring_observation_committed"]
        return (logs, records) if len(observations) == 5 else None

    logs, records = until(recorded, "all five commit events emitted")

    def event(name, **fields):
        found = [record for record in records if record.get("event") == name
                 and all(record.get(key) == value for key, value in fields.items())]
        assert len(found) == 1, (name, fields, found)
        return found[0]

    def trace_job(job, request, outcome, **fields):
        assert fixture.sql(f"SELECT submission_request_id FROM jobs WHERE job_id='{job}'") == (request or "")
        claim = event("monitoring_job_claimed", job_id=job, **fields)
        observation = event("monitoring_observation_committed", job_id=job, outcome=outcome, **fields)
        assert claim.get("request_id") == observation.get("request_id") == request
        history_id = int(observation["history_id"])
        assert fixture.sql(f"""
            SELECT count(*) FROM check_history h JOIN check_commit_ledger l
              ON l.job_id=h.job_id AND l.history_id=h.id AND l.checked_at=h.checked_at
            WHERE h.job_id='{job}' AND h.id={history_id}
        """) == "1"
        assert observation["domain_id"] == claim["domain_id"]
        return observation

    for job, request_id in (
        (opening_job, opening_request), (closing_job, closing_request), (batch_job, batch_request),
    ):
        event("http_request_completed", request_id=request_id, route="/jobs/monitoring", status=202)
        event("monitoring_job_submitted", job_id=job, request_id=request_id)
    event("monitoring_job_replayed", job_id=opening_job, request_id=replay_request,
          original_request_id=opening_request)
    opened = trace_job(opening_job, opening_request, "offline")
    closed = trace_job(closing_job, closing_request, "online")
    for child in children:
        trace_job(child, batch_request, "online", parent_job_id=batch_job)
    trace_job(scheduled, None, "online")
    incident = fixture.sql("SELECT incident_id FROM monitor_incidents WHERE resolved")
    assert uuid.UUID(incident)
    for observation, transition in ((opened, "opened"), (closed, "resolved")):
        event("monitoring_incident_transition", incident_id=incident, transition=transition,
              job_id=observation["job_id"], request_id=observation["request_id"],
              history_id=observation["history_id"], checked_at=observation["checked_at"])
    for sentinel in (b"fixture-auth-sentinel", b"fixture-query-sentinel",
                     b"fixture-idempotency-sentinel", token.encode(), fixture.login_password.encode()):
        assert sentinel not in logs

    status, _, metrics = fixture.request("/metrics", port=9000)
    assert status == 200
    samples = dict(line.split() for line in metrics.decode().splitlines() if line and not line.startswith("#"))
    assert int(samples["app_mon_requests_total"]) >= 3
    expected = {
        'app_mon_monitor_job_events_total{event="submitted"}': "3",
        'app_mon_monitor_job_events_total{event="replayed"}': "1",
        'app_mon_monitor_job_events_total{event="claimed"}': "5",
        'app_mon_monitor_observations_total{status="online"}': "4",
        'app_mon_monitor_observations_total{status="offline"}': "1",
        'app_mon_monitor_incident_transitions_total{transition="opened"}': "1",
        'app_mon_monitor_incident_transitions_total{transition="resolved"}': "1",
    }
    assert {key: samples.get(key) for key in expected} == expected
    for value in (opening_request, opening_job, batch_request, batch_job, incident):
        assert value.encode() not in metrics
    print(json.dumps({"requests": 3, "observations": 5, "incident_open_and_resolve": True,
                      "batch_children_correlated": 2, "scheduled_without_http_id": True,
                      "idempotent_replay": True, "fixed_metric_labels": True, "redaction_checked": True}))


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="appmon-be22-") as temporary:
        fixture = Fixture(Path(temporary), label="be22")
        try:
            fixture.start(PROBE)
            drill(fixture)
        finally:
            fixture.clean()
