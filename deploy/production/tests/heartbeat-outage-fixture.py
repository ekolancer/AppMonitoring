"""Exercise AppMon HTTPS heartbeat and a watchdog outside the AppMon service group."""
import importlib.util
import json
from pathlib import Path
import ssl
import subprocess
import sys
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.request import Request, urlopen


CHECKER = "watchdog.fixture.test"
PING_PATH = "/ping/fixture-heartbeat-capability"
TIMEOUT_SECONDS = 12
PYTHON_IMAGE = "python:3.12-slim-bookworm"


def serve_checker():
    lock = threading.Lock()
    state = {"last_ping": None, "pings": 0, "down": False, "notifications": []}

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *_args):
            pass

        def do_GET(self):
            if self.server.server_port != 9001 or self.path != "/status":
                self.send_error(404)
                return
            with lock:
                payload = json.dumps(state).encode()
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(payload)))
            self.end_headers()
            self.wfile.write(payload)

        def do_POST(self):
            if self.server.server_port == 8443 and self.path == PING_PATH:
                if self.headers.get("Content-Length") != "0":
                    self.send_error(400)
                    return
                with lock:
                    state["last_ping"] = time.monotonic()
                    state["pings"] += 1
            elif self.server.server_port == 9001 and self.path == "/webhook":
                notice = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
                with lock:
                    state["notifications"].append(notice)
            else:
                self.send_error(404)
                return
            self.send_response(204)
            self.end_headers()

    ping = ThreadingHTTPServer(("0.0.0.0", 8443), Handler)
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain("/fixture/leaf.pem", "/fixture/leaf.key")
    ping.socket = context.wrap_socket(ping.socket, server_side=True)
    webhook = ThreadingHTTPServer(("127.0.0.1", 9001), Handler)
    threading.Thread(target=ping.serve_forever, daemon=True).start()
    threading.Thread(target=webhook.serve_forever, daemon=True).start()

    while True:
        time.sleep(0.1)
        with lock:
            if state["last_ping"] is None:
                continue
            elapsed = time.monotonic() - state["last_ping"]
            down = elapsed >= TIMEOUT_SECONDS
            if down == state["down"]:
                continue
        request = Request(
            "http://127.0.0.1:9001/webhook",
            json.dumps({"status": "down" if down else "up", "seconds_since_ping": elapsed}).encode(),
            {"Content-Type": "application/json"},
        )
        with urlopen(request, timeout=2) as response:
            assert response.status == 204
        with lock:
            state["down"] = down


def fixture_certificates(directory):
    def openssl(*args):
        subprocess.run(["openssl", *args], cwd=directory, capture_output=True, check=True)

    config = directory / "fixture.cnf"
    config.write_text("""
[req]
distinguished_name=subject
prompt=no
[subject]
CN=AppMon fixture CA
[ca]
basicConstraints=critical,CA:TRUE
keyUsage=critical,keyCertSign,cRLSign
[leaf]
basicConstraints=critical,CA:FALSE
keyUsage=critical,digitalSignature,keyEncipherment
extendedKeyUsage=serverAuth
subjectAltName=DNS:watchdog.fixture.test
""")
    openssl("req", "-new", "-newkey", "rsa:2048", "-nodes", "-x509", "-days", "2",
            "-config", config.name, "-extensions", "ca", "-keyout", "ca.key", "-out", "ca.pem")
    openssl("req", "-new", "-newkey", "rsa:2048", "-nodes", "-subj", f"/CN={CHECKER}",
            "-keyout", "leaf.key", "-out", "leaf.csr")
    openssl("x509", "-req", "-in", "leaf.csr", "-CA", "ca.pem", "-CAkey", "ca.key", "-CAcreateserial",
            "-days", "2", "-extfile", config.name, "-extensions", "leaf", "-out", "leaf.pem")
    openssl("x509", "-in", "ca.pem", "-outform", "DER", "-out", "ca.der")


def drill(root):
    fixture_path = Path(__file__).with_name("restore-roundtrip-fixture.py")
    spec = importlib.util.spec_from_file_location("restore_fixture", fixture_path)
    tools = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(tools)
    docker = tools.docker
    fixture = tools.Fixture(root, label="be23")
    checker_name = fixture.prefix + "-checker"
    checker_root = root / "checker"
    checker_root.mkdir()
    fixture_certificates(checker_root)
    (root / "heartbeat-url").write_text(f"https://{CHECKER}:8443{PING_PATH}\n")
    fixture.env.update({
        "APPMON_HEARTBEAT_URL_FILE": "/archive/heartbeat-url",
        "APPMON_HEARTBEAT_INTERVAL_SECONDS": "5",
    })

    def checker_status():
        result = docker("exec", checker_name, "python3", "-c",
                        "from urllib.request import urlopen; print(urlopen('http://127.0.0.1:9001/status').read().decode())",
                        check=False)
        return json.loads(result.stdout) if result.returncode == 0 else None

    try:
        fixture.start()
        docker("run", "--pull", "never", "-d", "--name", checker_name,
               "--network", fixture.network, "--network-alias", CHECKER,
               "--mount", f"type=bind,src={checker_root},dst=/fixture,readonly",
               "--mount", f"type=bind,src={Path(__file__).resolve()},dst=/checker.py,readonly",
               PYTHON_IMAGE, "python3", "-B", "/checker.py", "checker")
        tools.until(checker_status, "independent checker started")
        fixture.cli("migrate")
        fixture.start_backend()
        tools.until(lambda: b"heartbeat_send_failed" in docker("logs", fixture.server).stdout,
                    "heartbeat rejects the untrusted certificate")
        assert checker_status()["pings"] == 0
        fixture.stop_backend()

        fixture.env["APPMON_HEARTBEAT_CA_DER_FILE"] = "/archive/checker/ca.der"
        fixture.start_backend()
        healthy = tools.until(lambda: (s if (s := checker_status()) and s["pings"] >= 2 else None),
                              "two authenticated TLS pings")
        assert not healthy["down"] and not healthy["notifications"]
        running_logs = docker("logs", fixture.server).stdout
        assert PING_PATH.encode() not in running_logs

        stack = [fixture.server, fixture.database, fixture.probe]
        docker("kill", "--signal", "KILL", *stack)
        for service in stack:
            assert docker("inspect", "-f", "{{.State.Running}}", service).stdout.strip() == b"false"
        assert docker("inspect", "-f", "{{.State.Running}}", checker_name).stdout.strip() == b"true"
        alerted = tools.until(lambda: (s if (s := checker_status()) and s["notifications"] else None),
                              "independent watchdog delivered outage webhook", timeout=25)
        assert alerted["notifications"][0]["status"] == "down"
        assert alerted["notifications"][0]["seconds_since_ping"] >= TIMEOUT_SECONDS
        time.sleep(2)
        stopped = checker_status()
        assert stopped["pings"] == alerted["pings"] and len(stopped["notifications"]) == 1

        docker("start", fixture.database, fixture.probe)
        tools.until(lambda: docker("exec", fixture.database, "pg_isready", "-h", "127.0.0.1", "-U",
                                   "fixture", check=False).returncode == 0, "database restarted")
        fixture.cli("migrate")
        docker("rm", fixture.server)
        fixture.start_backend()
        recovered = tools.until(
            lambda: (s if (s := checker_status()) and len(s["notifications"]) == 2 else None),
            "independent watchdog delivered recovery webhook",
        )
        assert [notice["status"] for notice in recovered["notifications"]] == ["down", "up"]
        assert recovered["pings"] > stopped["pings"]
        print(json.dumps({"heartbeat_tls_verified": True, "untrusted_certificate_rejected": True,
                          "all_fixture_services_stopped": True, "checker_remained_running": True,
                          "outage_notifications": 1, "recovery_notifications": 1,
                          "seconds_since_ping_at_alert": alerted["notifications"][0]["seconds_since_ping"]}))
    finally:
        docker("rm", "-f", checker_name, check=False)
        fixture.clean()


if __name__ == "__main__":
    if sys.argv[1:] == ["checker"]:
        serve_checker()
    else:
        with tempfile.TemporaryDirectory(prefix="appmon-be23-") as temporary:
            drill(Path(temporary))
