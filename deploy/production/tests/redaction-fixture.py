"""Test exported and persisted redaction with synthetic markers in disposable services."""
from datetime import datetime, timezone
from hashlib import sha256
import importlib.util
import json
import os
from pathlib import Path
import tempfile
import uuid


def load_fixture():
    path = Path(__file__).with_name("restore-roundtrip-fixture.py")
    spec = importlib.util.spec_from_file_location("restore_fixture", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


restore = load_fixture()
FRONTEND_IMAGE = os.environ.get("APPMON_REDACTION_FRONTEND", "appmon-repo-frontend:local")
MARKERS = [
    "fixture-private-uri", "fixture-query-secret", "fixture-header-credential",
    "fixture-audit-opaque", "fixture-proof-value", "fixture-private-directory",
    "fixture-incident-pass", "fixture-legacy-dbpass", "fixture-legacy-urlpath",
    "fixture-agent-api-key", "fixture-finding-raw", "fixture-pg-statement",
]


def clean(data):
    for marker in MARKERS:
        assert marker.encode() not in data, marker


def drill(root):
    fixture = restore.Fixture(root, label="sec14")
    proxy = fixture.prefix + "-frontend"
    result = uuid.uuid4()
    incident = uuid.uuid4()
    agent_key = "fixture-agent-api-key-000000000000000000"
    key_hash = sha256(agent_key.encode()).hexdigest()
    try:
        fixture.start()
        fixture.cli("migrate")
        fixture.cli("bootstrap-admin")
        fixture.sql(f"""
          INSERT INTO agents(name,api_key_hash) VALUES('fixture agent','{key_hash}');
          INSERT INTO monitored_domains(domain,added_at,in_use) VALUES('evidence.fixture.test',now(),false);
          INSERT INTO monitor_incidents(incident_id,domain_id,domain,opening_generation,opening_seq,opened_at,trigger_reason)
          SELECT '{incident}',domain_id,domain,1,1,now(),'HTTP unavailable password=fixture-incident-pass'
          FROM monitored_domains WHERE domain='evidence.fixture.test';
          INSERT INTO check_history(domain,checked_at,http_online,http_status_code,http_final_url)
          VALUES('evidence.fixture.test',now(),false,503,
                 'https://fixture:fixture-legacy-dbpass@evidence.fixture.test/fixture-legacy-urlpath?opaque=fixture-query-secret');
          INSERT INTO scan_results(id,file_path,risk_score,risk_level,metadata_json,status)
          VALUES('{result}','/fixture-private-directory/admin.php',80,'high',
                 '{{"analysis":{{"findings":[{{"type":"hidden_iframe","byte_offset":12,"evidence":"fixture-proof-value"}}]}}}}',
                 'pending');
        """)
        fixture.start_backend(network_alias="backend")
        token = fixture.login()
        found = fixture.api(f"/v1/webshield/results/{result}", token)
        clean(json.dumps(found).encode())
        assert found["metadata"]["analysis"]["findings"][0]["byte_offset"] == 12
        assert found["metadata"]["analysis"]["findings"][0]["evidence"] == "[redacted]"

        status, _, raw = fixture.request(
            "/v2/webshield/results",
            payload={"event_id": str(uuid.uuid4()), "observed_at": datetime.now(timezone.utc).isoformat(),
                     "event_type": "file_content", "file_size": 12, "file_hash": "a" * 64,
                     "file_path": "/fixture-private-directory/new.php", "risk_level": "low",
                     "risk_score": 10, "yara_matches": [{"rule": "fixture_rule", "sample": "fixture-finding-raw"}]},
            headers={"X-API-Key": agent_key},
        )
        assert status in (200, 201, 202), status
        recorded = str(uuid.UUID(json.loads(raw)["result_id"]))
        stored = fixture.sql(f"SELECT to_jsonb(r) FROM scan_results r WHERE id='{recorded}'")
        clean(stored.encode())
        assert json.loads(stored)["yara_matches"] == [{"rule": "fixture_rule"}]

        code, _, _ = fixture.request(
            f"/v1/webshield/results/{result}/action", token,
            {"action": "acknowledge", "reason": "fixture-audit-opaque"},
            method="PATCH",
        )
        assert code == 200
        events = [event for event in fixture.audits() if event["object_id"] == str(result)]
        assert len(events) == 1
        assert events[0]["actor"] == "fixture-native"
        assert events[0]["details"]["reason_supplied"] is True
        clean(json.dumps(events).encode())

        incidents = fixture.api("/incidents?domain=evidence.fixture.test", token)
        clean(json.dumps(incidents).encode())
        assert incidents["incidents"][0]["incident_id"] == str(incident)
        assert "HTTP unavailable" in incidents["incidents"][0]["trigger_reason"]
        history = fixture.history(token, "evidence.fixture.test")
        clean(json.dumps(history).encode())
        assert history["results"][0]["http"]["final_url"] == "https://evidence.fixture.test/"
        assert history["results"][0]["http"]["status_code"] == 503

        code, _, report = fixture.request("/webshield/report/generate", token, method="POST")
        assert code == 200 and report.startswith(b"%PDF")
        clean(report)
        assert str(result).encode() in report

        restore.docker("run", "--pull", "never", "-d", "--platform", "linux/amd64",
                       "--name", proxy, "--network", fixture.network,
                       "--read-only", "--tmpfs", "/tmp:rw,size=32m,mode=1777", FRONTEND_IMAGE)
        restore.until(lambda: restore.docker("exec", proxy, "wget", "-qO", "/dev/null",
                                              "http://127.0.0.1:8080/api/health/ready",
                                              check=False).returncode == 0, "Nginx ready")
        denied = restore.docker("exec", proxy, "wget", "-S", "-O", "/dev/null",
                                "--header=Authorization: Bearer fixture-header-credential",
                                "http://127.0.0.1:8080/api/fixture-private-uri?opaque=fixture-query-secret",
                                check=False)
        assert denied.returncode != 0 and b"404" in denied.stderr
        log = restore.docker("logs", proxy)
        clean(log.stdout + log.stderr)
        assert b"api 404 " in log.stdout
        log = restore.docker("logs", fixture.server)
        clean(log.stdout + log.stderr)
        assert token.encode() not in log.stdout + log.stderr
        assert fixture.login_password.encode() not in log.stdout + log.stderr
        assert b"http_request_completed" in log.stdout

        fixture.sql("""
          ALTER SYSTEM SET log_error_verbosity='terse';
          ALTER SYSTEM SET log_min_error_statement='panic';
          ALTER SYSTEM SET log_parameter_max_length_on_error='0';
          SELECT pg_reload_conf();
        """)
        restore.until(lambda: fixture.sql("SHOW log_min_error_statement") == "panic",
                      "PostgreSQL redaction logging settings")
        probe = restore.docker("exec", fixture.database, "psql", "-X", "-U", "fixture",
                               "-d", "phase3_be20_original", "-c",
                               "SELECT 1/0 /* fixture-pg-statement */", check=False)
        assert probe.returncode != 0
        log = restore.docker("logs", fixture.database)
        clean(log.stdout + log.stderr)
        assert b"division by zero" in log.stderr
        print(json.dumps({"log": True, "audit": True, "pdf": True, "incident_and_history": True,
                          "legacy_evidence": True, "new_evidence": True,
                          "postgres_logs": True, "operational_ids_preserved": True}))
    finally:
        restore.docker("rm", "-f", proxy, check=False)
        fixture.clean()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="appmon-sec14-") as root:
        drill(Path(root))
