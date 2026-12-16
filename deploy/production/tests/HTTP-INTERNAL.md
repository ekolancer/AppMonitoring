# Local HTTP internal smoke

Evidence: docs/migration/http-internal-real-backend-20261215/review.md. No server or customer data is needed.

The scripts use an owned local fixture namespace appmon-prod. Require no existing appmon-prod containers/volumes, Docker production images loaded, Node, playwright-core and a matching headless Chromium. They are developer checks, not steps to run on an existing production installation.

1. Set APPMON_UI_TEST_ROOT and APPMON_HTTP_TEST_ROOT to the same disposable local directory. Run setup-ui-fixture.py from this directory. The helper installs the fixture on 127.0.0.1:39223 and records a random fixture login in install/private/browser-login.json.
2. Generate a disposable self-signed certificate and key as cert.pem/key.pem in a separate directory containing http-smoke-target.py. The target container needs read permission on these synthetic files. Mount it as /fixture:ro and run Python3 /fixture/http-smoke-target.py from a separate Python test image (for example python:3.11-alpine), never the backend production image which has no Python, network appmon-prod_default, container name appmon-http-smoke-target, aliases smoke-http.internal and smoke-two.internal. No target ports are published to the host.
3. Set PLAYWRIGHT_MODULE to the installed playwright-core module path and PLAYWRIGHT_BROWSERS_PATH as appropriate. Run node http-internal-smoke.cjs. It uses Chromium hostname resolution to exercise the actual frontend at the insecure origin http://appmon.internal.test:39223. API/login are real; no response mocking. The script grants the fixture host/IP /32 allowlist only, registers two domains, clicks all three actions, polls jobs and checks SQL persistence.
4. Run node http-clipboard-smoke.cjs to exercise the source helper on a separate HTTP click harness; its module response is supplied by the harness, not the production API.
5. Retain only public JSON reports/screenshots, never runtime.env or browser-login.json. Remove the owned target container, then compose down --volumes using the fixture env/project; delete fixture private credentials and TLS keys. Do not use these cleanup commands against an existing installation.

The intentional untrusted TLS certificate must produce a partial scan, not a fabricated successful TLS observation. No TLS bypass is enabled. The browser/SQL counts apply to the current job IDs, with aggregate prior harness attempts reported separately.
