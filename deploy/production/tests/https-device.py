"""Read-only HTTPS preflight from the client device, without browser pinning."""
import argparse
import http.client
import io
import os
import re
import socket
import ssl
import subprocess
import sys


def check_device(host, https_port, http_port, mode, *, fixture=None):
    if not re.fullmatch(r"(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z][a-z0-9-]{0,62}", host):
        raise ValueError("Use a DNS hostname, not an IP address, URL or port")
    if not 0 < https_port <= 65535 or not 0 < http_port <= 65535 or https_port == http_port:
        raise ValueError("Expected distinct HTTPS and HTTP ports in 1..65535")
    authority = host if https_port == 443 else f"{host}:{https_port}"
    expected = {"off": [], "on": ["max-age=300"], "clear": ["max-age=0"]}[mode]
    curl = "/usr/bin/curl" if sys.platform == "darwin" else "curl"
    env = {k: v for k, v in os.environ.items() if k not in
           ("CURL_CA_BUNDLE", "SSL_CERT_FILE", "SSL_CERT_DIR", "SSLKEYLOGFILE")}

    def request(url, *options, reject=False):
        cmd = [curl, "-q", "--noproxy", "*", "--max-time", "12", "--silent", "--show-error",
               "--http1.1", "--dump-header", "-", "--output", os.devnull, *options, url]
        result = subprocess.run(cmd, env=env, capture_output=True)
        if reject:
            if result.returncode != 60:
                raise RuntimeError(f"Expected rejection of fixture CA, got curl {result.returncode}")
            return
        if result.returncode:
            raise RuntimeError(result.stderr.decode(errors="replace").strip())
        stream = io.BytesIO(result.stdout)
        status = int(stream.readline().split()[1])
        headers = http.client.parse_headers(stream)
        if (headers.get_all("Strict-Transport-Security") or []) != (expected if url.startswith("https:") else []):
            raise RuntimeError(f"Unexpected HSTS on {url}")
        return status, headers

    https = f"https://{authority}"
    secure, plain = [], []
    if fixture:
        # Only used by the disposable drill. Never substitute DNS or a CA in the CLI.
        ca, tls_bind, http_bind = fixture
        secure = ["--connect-to", f"{host}:{https_port}:127.0.0.1:{tls_bind}"]
        plain = ["--connect-to", f"{host}:{http_port}:127.0.0.1:{http_bind}"]
        request(https + "/", *secure, reject=True)
        secure += ["--cacert", str(ca)]

        # macOS curl may negotiate TLS but reject explicit version selection.
        # Use OpenSSL for the two version-specific handshakes, keeping CA and SAN checks.
        context = ssl.create_default_context(cafile=str(ca))
        context.hostname_checks_common_name = False
        for version in (ssl.TLSVersion.TLSv1_2, ssl.TLSVersion.TLSv1_3):
            context.maximum_version = version
            context.minimum_version = version
            with socket.create_connection(("127.0.0.1", tls_bind), timeout=8) as sock:
                with context.wrap_socket(sock, server_hostname=host) as tls:
                    print(f"Verified fixture SAN and CA with {tls.version()}", flush=True)

    for path, wanted in (("/", 200), ("/api/health/ready", 200), ("/api/monitor/results/summary", 401)):
        status, _ = request(https + path, *secure)
        if status != wanted:
            raise RuntimeError(f"{path} returned {status}, expected {wanted}")
    path = "/?from=http"
    for method in ([], ["--head"]):
        status, headers = request(f"http://{host}:{http_port}{path}", *plain, *method)
        if status != 308 or headers.get_all("Location") != [https + path]:
            raise RuntimeError("Expected canonical HTTP 308 preserving path and query")
    print(f"PASS curl ({'loopback + fixture CA' if fixture else 'device DNS and default trust'}): "
          f"HTTPS, readiness, 401, GET/HEAD 308, HSTS {mode}", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("hostname")
    parser.add_argument("--https-port", type=int, default=443)
    parser.add_argument("--http-port", type=int, default=3223)
    parser.add_argument("--expect-hsts", choices=("off", "on", "clear"), default="off")
    args = parser.parse_args()
    try:
        check_device(args.hostname, args.https_port, args.http_port, args.expect_hsts)
    except (OSError, RuntimeError, ValueError) as error:
        parser.exit(1, f"Device check failed: {error}\n")
