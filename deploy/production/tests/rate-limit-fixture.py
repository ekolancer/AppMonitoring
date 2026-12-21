"""Exercise authenticated limits, proxy login limits, polling, and scheduled work in Docker."""
import http.client
import importlib.util
import json
import os
from pathlib import Path
import sys
import tempfile
import uuid


def fixture_module():
    path = Path(__file__).with_name("restore-roundtrip-fixture.py")
    spec = importlib.util.spec_from_file_location("restore_fixture", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def edge_client(mode):
    def request(method, path, body=None, headers=None):
        connection = http.client.HTTPConnection("frontend", 8080, timeout=5)
        try:
            connection.request(method, path, body, headers or {})
            response = connection.getresponse()
            return response.status, dict(response.getheaders()), response.read()
        finally:
            connection.close()

    token = Path("/fixture/session").read_text()
    if mode == "saturate":
        for attempt in range(10):
            status, _, body = request("POST", "/api/auth/login", b"{}", {
                "Content-Type": "application/json", "X-Real-IP": f"198.51.100.{attempt + 1}",
                "X-Forwarded-For": f"203.0.113.{attempt + 1}",
            })
            assert status == 422 and json.loads(body)["code"] == "VALIDATION_FAILED", status
        status, headers, body = request("POST", "/api/auth/reauthenticate", b"{}", {
            "Content-Type": "application/json", "X-Forwarded-For": "203.0.113.200",
        })
        assert status == 429 and json.loads(body)["code"] == "RATE_LIMITED"
        assert int(headers["Retry-After"]) > 0
    else:
        status, _, body = request("POST", "/api/auth/login", b"{}", {"Content-Type": "application/json"})
        assert status == 422 and json.loads(body)["code"] == "VALIDATION_FAILED", status
    auth = {"Authorization": f"Bearer {token}"}
    for path in ("/api/monitor/results/summary", "/api/monitor/status", "/api/auth/me"):
        assert request("GET", path, headers=auth)[0] == 200, path


def drill(restore, fixture):
    fixture.start()
    fixture.env["APPMON_BACKUPS_ENABLED"] = "true"
    fixture.cli("migrate")
    fixture.cli("bootstrap-admin")
    policy = {
        "private_target_allowlist": [
            {"host": restore.NATIVE, "cidrs": ["172.16.0.0/12", "192.168.0.0/16", "10.0.0.0/8"],
             "ports": [80, 443], "schemes": ["http", "https"]}
        ],
    }
    fixture.sql(f"""
INSERT INTO app_config(key,value) VALUES('network_policy','{json.dumps(policy)}');
INSERT INTO monitored_domains(domain,added_at,in_use,allow_http_fallback)
VALUES('{restore.NATIVE}',now(),false,true),('{restore.LEGACY}',now(),false,true);
""")
    fixture.start_backend(network_alias="backend")
    token = fixture.login()
    payload = {"domains": [restore.NATIVE], "override_pause": True}
    key = {"Idempotency-Key": uuid.uuid4().hex}
    job = fixture.api("/jobs/monitoring", token, payload, key, expected=202)["job_id"]
    restore.until(lambda: fixture.completed_job(token, job), "manual job completion")

    def request_limit(path, payload=None, headers=None, method=None, expected="OPERATION_RATE_LIMIT"):
        code, response_headers, body = fixture.request(path, token, payload, headers, method=method)
        assert code == 429 and json.loads(body)["code"] == expected, (path, code)
        retry = int(next(v for k, v in response_headers.items() if k.lower() == "retry-after"))
        assert 1 <= retry <= 60
        assert json.loads(body)["request_id"]

    for _ in range(19):
        denied = fixture.api("/jobs/monitoring", token, {"domains": [restore.LEGACY], "override_pause": True},
                             {"Idempotency-Key": uuid.uuid4().hex}, expected=403)
        assert denied["code"] == "TARGET_NOT_ALLOWED"
    request_limit("/check/" + restore.NATIVE)
    assert fixture.api("/jobs/monitoring", token, payload, key, expected=202)["job_id"] == job
    assert fixture.api("/jobs/" + job, token)["status"] == "completed"

    status, _, _ = fixture.request("/monitor/domains/" + restore.NATIVE, token, {"in_use": True}, method="PUT")
    assert status == 200
    restore.until(lambda: int(fixture.sql(f"""
SELECT count(*) FROM check_history h JOIN jobs j ON j.job_id=h.job_id
WHERE h.domain='{restore.NATIVE}' AND h.http_online AND j.source_kind='scheduled'
""")) > 0, "scheduled observation while manual monitoring is limited", timeout=25)
    request_limit("/check/" + restore.NATIVE)

    for _ in range(4):
        denied = fixture.api("/jobs/security", token, {"domains": ["missing.fixture.test"]}, expected=409)
        assert denied["code"] == "TARGET_NOT_AUTHORIZED"
    request_limit("/security/missing.fixture.test")
    assert fixture.api("/security/batch-status", token)["running"] is False

    for _ in range(8):
        status, headers, _ = fixture.request("/report/pdf", token)
        assert status == 200 and any(k.lower() == "content-type" and v == "application/pdf" for k, v in headers.items())
    fixture.api("/report/pdf?limit=0", token, expected=422)
    request_limit("/report/ssl-critical/pdf", method="GET")

    for _ in range(8):
        fixture.api("/backup/upload", token, {"fixture": "invalid manifest"}, expected=422)
    request_limit("/backup/netwatch", b"invalid", {
        "X-Backup-Trusted": "true", "X-Backup-Filename": "fixture.dump",
    })
    for path in ("/backup/status", "/monitor/results/summary", "/monitor/status",
                 "/history", "/config", "/health/ready"):
        fixture.api(path, token)

    fixture.stop_backend()
    fixture.start_backend(network_alias="backend")
    for attempt in range(10):
        fixture.api("/auth/login", payload={"username": f"absent-{attempt}", "password": "fixture-password"},
                    headers={"X-Real-IP": f"198.51.100.{attempt + 1}"}, expected=401)
    request_limit("/auth/login", {"username": "absent-last", "password": "fixture-password"},
                  {"X-Real-IP": "198.51.100.99"}, expected="RATE_LIMITED")
    fixture.api("/monitor/results/summary", token)

    fixture.stop_backend()
    fixture.env["APPMON_LOGIN_PEER_BUDGET"] = "120"
    fixture.start_backend(network_alias="backend")
    frontend = fixture.prefix + "-frontend"
    clients = [fixture.prefix + suffix for suffix in ("-edge-first", "-edge-second")]
    image = os.environ.get("APPMON_RATE_FRONTEND_IMAGE", "appmon-sec08-frontend:local")
    client_image = "python:3.12-slim-bookworm"
    client_root = fixture.root / "rate-client"
    client_root.mkdir(mode=0o700)
    session_path = client_root / "session"
    session_path.touch(mode=0o600)
    session_path.write_text(token)
    try:
        restore.docker("run", "--pull", "never", "-d", "--platform", "linux/amd64",
                       "--network", fixture.network, "--network-alias", "frontend", "--name", frontend, image)

        def edge_ready():
            return restore.docker("exec", frontend, "wget", "-qO", "/dev/null",
                                  "http://127.0.0.1:8080/api/health/ready", check=False).returncode == 0
        restore.until(edge_ready, "Nginx edge readiness")
        # Hold both network endpoints together so Docker cannot recycle the first client's IP.
        for name in clients:
            restore.docker("run", "--pull", "never", "-d", "--name", name,
                           "--network", fixture.network,
                           "--mount", f"type=bind,src={client_root},dst=/fixture,readonly",
                           "--mount", f"type=bind,src={Path(__file__).resolve()},dst=/rate-limit-fixture.py,readonly",
                           client_image, "sleep", "120")
        for name, mode in zip(clients, ("saturate", "different-client")):
            restore.docker("exec", name, "python3", "-B", "/rate-limit-fixture.py", mode)
    finally:
        restore.docker("rm", "-f", frontend, *clients, check=False)

    print(json.dumps({"manual_limit": True, "idempotent_replay": True, "diagnostic_limit": True,
                      "pdf_and_archive_limits": True, "direct_login_limit": True,
                      "proxy_per_client_limit": True, "polling_and_scheduled_observation": True}))


if __name__ == "__main__":
    if len(sys.argv) > 1:
        edge_client(sys.argv[1])
    else:
        restore = fixture_module()
        with tempfile.TemporaryDirectory(prefix="appmon-sec08-") as root:
            fixture = restore.Fixture(Path(root), label="sec08")
            try:
                drill(restore, fixture)
            finally:
                fixture.clean()
