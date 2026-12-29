"""Regression checks for the isolated, source-only WebShield validator."""
import json
import subprocess
import sys

image = sys.argv[1]
base = ["docker", "run", "--rm", "-i", "--platform", "linux/amd64",
        "--network", "none", "--read-only", "--cap-drop", "ALL",
        "--security-opt", "no-new-privileges", "--entrypoint",
        "/usr/local/bin/appmon-rule-check", image]


def check(label, batch, valid):
    payload = batch if isinstance(batch, bytes) else json.dumps(batch).encode()
    result = subprocess.run(base, input=payload, capture_output=True, timeout=20)
    if result.returncode != (0 if valid else 1) or result.stdout or result.stderr:
        raise RuntimeError(f"{label}: unexpected validator result {result.returncode}")
    print("PASS", label)


def source(index, size=64):
    return f"rule probe_{index} {{ condition: filesize < 1024 }}".ljust(size)


check("256 sources", [source(i) for i in range(256)], True)
check("257 sources", [source(i) for i in range(257)], False)
full = [source(i, 65536) for i in range(16)]
check("1 MiB batch", full, True)
check("over 1 MiB", full + [source(16)], False)
check("over 64 KiB per source", [source(0, 65537)], False)
check("duplicate symbols", [source(1), source(1)], False)
check("include", ['include "external.yar"'], False)
check("NUL", [source(1) + chr(0)], False)
check("non-text", bytes([255, 0, 1]), False)
check("no binary input schema", {"compiled": "placeholder"}, False)
