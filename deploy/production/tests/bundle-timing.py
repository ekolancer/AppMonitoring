"""Compare two production builds on the same disposable Docker stack."""
import json
import runpy
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

here = Path(__file__).resolve().parent
Fixture = runpy.run_path(str(here / 'compose-isolation-fixture.py'))['ComposeFixture']
with tempfile.TemporaryDirectory(prefix="appmon-bundle-") as directory:
    root = Path(directory)
    app = Fixture(root, roles=False, previous=None)
    web = root / "web"
    for name, source in zip(["before", "after"], sys.argv[1:], strict=True):
        source = Path(source)
        shutil.copytree(source, web, dirs_exist_ok=True)
        shutil.copyfile(source / "index.html", web / (name + ".html"))
    app.overlay.write_text(app.overlay.read_text().replace("    ports: !override",
        f'    volumes:\n      - "{web}:/usr/share/nginx/html:ro"\n    ports: !override'))
    try:
        app.up()
        app.sql("""INSERT INTO monitored_domains(domain,added_at,is_active,in_use)
            SELECT 'bench-' || n || '.invalid',now(),true,false FROM generate_series(1,50) n;
            INSERT INTO check_history(domain,domain_id,generation,checked_at,http_online,http_status_code,http_latency_ms)
            SELECT domain,domain_id,generation,now(),true,200,75 FROM monitored_domains WHERE domain LIKE 'bench-%.invalid';""")
        assert app.sql("SELECT count(*) FROM check_history WHERE domain LIKE 'bench-%.invalid'") == "50"
        password = app.compose("run", "--rm", "--no-deps", "-T", "config-init",
                               "initial-admin-password").stdout.decode().strip()
        subprocess.run(["node", str(here / "bundle-timing.cjs"), str(web)], text=True, check=True,
                       input=json.dumps(dict(origin=f"http://127.0.0.1:{app.port}", password=password)),
                       timeout=220)
    finally:
        app.compose("down", "--volumes", "--remove-orphans")
