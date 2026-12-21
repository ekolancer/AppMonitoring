"""Test trusted TLS, AppMon API, NetWatch upload, and unbuffered SSE in Docker."""
import http.client
import importlib.util
import json
import os
from pathlib import Path
import shutil
import ssl
import sys
import tempfile
import time


HOST = "appmon.fixture.test"
FRONTEND_IMAGE = os.environ.get("APPMON_HTTPS_FIXTURE_IMAGE", "appmon-repo-frontend:local")
PYTHON_IMAGE = "python:3.12-slim-bookworm"
DOMAIN = "sse.fixture.test"


def module_from(filename):
    path = Path(__file__).with_name(filename)
    spec = importlib.util.spec_from_file_location(path.stem, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def call(method, path, *, tls=None, host=HOST, port=8443, body=None, headers=None):
    connection = (http.client.HTTPSConnection(host, port, timeout=8, context=tls)
                  if tls else http.client.HTTPConnection(host, port, timeout=8))
    try:
        connection.request(method, path, body=body, headers=headers or {})
        response = connection.getresponse()
        return response.status, dict(response.getheaders()), response.read()
    finally:
        connection.close()


def sse(response):
    fields = {}
    while True:
        line = response.readline()
        assert line, "stream closed before event"
        if line in (b"\n", b"\r\n"):
            if "id" in fields:
                return fields
            fields = {}
        elif b": " in line:
            key, value = line.decode().strip().split(": ", 1)
            fields[key] = value


def check_client():
    root = Path("/fixture")
    trusted = ssl.create_default_context(cafile=str(root / "ca.pem"))
    status, redirect, _ = call("GET", "/?from=http", port=8080, headers={"Host": "other.fixture.test"})
    assert status == 308 and redirect["Location"] == f"https://{HOST}:8443/?from=http", redirect
    status, _, _ = call("POST", "/api/auth/login", port=8080, body=b"{}")
    assert status == 426
    assert call("GET", "/api/health/ready", host="legacy-http", port=8080)[0] == 200

    for context, name in ((ssl.create_default_context(), HOST), (trusted, "wrong.fixture.test")):
        try:
            call("GET", "/", tls=context, host=name)
        except ssl.SSLCertVerificationError:
            pass
        else:
            raise AssertionError("TLS accepted an untrusted certificate or mismatched name")

    status, _, page = call("GET", "/", tls=trusted)
    assert status == 200 and b"/assets/" in page
    assert call("GET", "/", tls=trusted, headers={"Host": "wrong.fixture.test"})[0] == 421
    assert call("GET", "/api/health/ready", tls=trusted)[0] == 200
    assert call("GET", "/api/monitor/results/summary", tls=trusted)[0] == 401

    password = (root / "password").read_text()
    status, _, raw = call("POST", "/api/auth/login", tls=trusted,
                          body=json.dumps({"username": "fixture-native", "password": password}),
                          headers={"Content-Type": "application/json"})
    assert status == 403 and json.loads(raw)["code"] == "MFA_CODE_REQUIRED"
    code = (root / "mfa_code").read_text()
    status, _, raw = call("POST", "/api/auth/login", tls=trusted,
                          body=json.dumps({"username": "fixture-native", "password": password, "mfa_code": code}),
                          headers={"Content-Type": "application/json"})
    assert status == 200, (status, raw)
    auth = {"Authorization": "Bearer " + json.loads(raw)["access_token"]}
    status, _, raw = call("GET", "/api/monitor/results/summary", tls=trusted, headers=auth)
    cursor = json.loads(raw)["revision"]
    assert status == 200

    connection = http.client.HTTPSConnection(HOST, 8443, timeout=8, context=trusted)
    try:
        connection.request("GET", "/api/monitor/results/events",
                           headers={**auth, "Last-Event-ID": cursor, "Accept": "text/event-stream"})
        response = connection.getresponse()
        assert response.status == 200
        assert response.getheader("content-type") == "text/event-stream"
        assert sse(response)["id"] == cursor
        status, _, _ = call("DELETE", f"/api/monitor/domains/{DOMAIN}", tls=trusted, headers=auth)
        assert status == 200
        event = sse(response)
        assert event["event"] == "revision" and event["id"] != cursor
    finally:
        connection.close()
    status, _, raw = call("GET", f"/api/monitor/results/summary?since={cursor}", tls=trusted, headers=auth)
    assert status == 200 and json.loads(raw)["removed_domains"] == [DOMAIN]

    status, _, raw = call(
        "POST", "/api/backup/netwatch", tls=trusted, body=(root / "netwatch.dump").read_bytes(),
        headers={**auth, "Content-Type": "application/octet-stream",
                 "X-Backup-Trusted": "true", "X-Backup-Filename": "netwatch-backup-20250102-120000.dump"},
    )
    assert status == 202, (status, raw)
    job = json.loads(raw)["job_id"]
    deadline = time.monotonic() + 40
    while time.monotonic() < deadline:
        status, _, raw = call("GET", f"/api/backup/netwatch/{job}", tls=trusted, headers=auth)
        assert status == 200
        staged = json.loads(raw)
        assert staged["phase"] != "failed", staged.get("error_code")
        if staged["phase"] == "ready":
            assert staged["result"]["history_content_verified"]
            assert staged["result"]["history_rows"] == 2
            break
        time.sleep(0.2)
    else:
        raise AssertionError("NetWatch upload was not verified")

    print(json.dumps({"trusted_https": True, "untrusted_and_wrong_name_rejected": True,
                      "canonical_redirect": True, "http_post_blocked": True,
                      "legacy_http_retained": True, "login_and_api": True,
                      "realtime_revision_and_delta": True, "netwatch_rows_verified": 2}))


def drill(root):
    fixtures = module_from("restore-roundtrip-fixture.py")
    certs = module_from("heartbeat-outage-fixture.py")
    fixture = fixtures.Fixture(root, label="sec01")
    frontend = fixture.prefix + "-tls"
    legacy = fixture.prefix + "-http"
    private = root / "tls"
    client = root / "https-client"
    private.mkdir()
    client.mkdir()
    certs.fixture_certificates(private, HOST)
    shutil.copyfile(private / "leaf.pem", private / "fullchain.pem")
    shutil.copyfile(private / "leaf.key", private / "privkey.pem")
    # Synthetic key is scoped to this read-only fixture bind mount.
    (private / "privkey.pem").chmod(0o444)
    shutil.copyfile(private / "ca.pem", client / "ca.pem")
    (client / "password").write_text(fixture.login_password)

    docker = fixtures.docker

    def frontend_args(name):
        return ["--pull", "never", "-d", "--platform", "linux/amd64", "--name", name,
                "--network", fixture.network, "--read-only", "--cap-drop", "ALL",
                "--security-opt", "no-new-privileges:true", "--tmpfs", "/tmp:rw,size=32m,mode=1777"]

    try:
        fixture.start()
        fixture.cli("migrate")
        fixture.cli("bootstrap-admin")
        fixture.sql(f"INSERT INTO monitored_domains(domain,added_at,in_use) VALUES('{DOMAIN}',now(),false)")
        (client / "netwatch.dump").write_bytes(fixture.source_dump())
        fixture.start_backend(network_alias="backend")
        docker("run", *frontend_args(legacy), "--network-alias", "legacy-http", FRONTEND_IMAGE)
        docker("run", *frontend_args(frontend), "--network-alias", HOST,
               "--network-alias", "wrong.fixture.test", "-e", f"APPMON_TLS_HOST={HOST}",
               "-e", "APPMON_HTTPS_PORT=8443", "--mount", f"type=bind,src={private},dst=/run/appmon-tls,readonly",
               "--entrypoint", "/bin/sh", FRONTEND_IMAGE, "/etc/nginx/appmon/https-entrypoint.sh")
        fixtures.until(
            lambda: docker("exec", frontend, "wget", "-q", "-O", "/dev/null",
                           "http://127.0.0.1:8082/api/health/ready", check=False).returncode == 0,
            "isolated frontend readiness",
        )
        setup = json.loads(fixture.cli("mfa-enroll", "fixture-native").splitlines()[-1])
        (client / "mfa_code").write_text(fixtures.fixture_totp(setup["setup_key"]))
        result = docker("run", "--pull", "never", "--rm", "--network", fixture.network,
                        "--mount", f"type=bind,src={client},dst=/fixture,readonly",
                        "--mount", f"type=bind,src={Path(__file__).resolve()},dst=/https-fixture.py,readonly",
                        PYTHON_IMAGE, "python3", "-B", "/https-fixture.py", "client")
        print(result.stdout.decode().strip())
        logs = docker("logs", frontend).stdout
        assert fixture.login_password.encode() not in logs
    finally:
        docker("rm", "-f", frontend, legacy, check=False)
        fixture.clean()


if __name__ == "__main__":
    if sys.argv[1:] == ["client"]:
        check_client()
    else:
        with tempfile.TemporaryDirectory(prefix="appmon-sec01-") as temporary:
            drill(Path(temporary))
