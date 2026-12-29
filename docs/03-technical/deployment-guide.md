# Run and deploy AppMon

> Document type • Deployment guide | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../README.md) · [Glossary](../glossary.md) · [Index](README.md) · [Release procedure](sop/SOP-deployment-procedure.md) · [Troubleshooting](sop/SOP-diagnosis.md) · [Backups](sop/SOP-recovery.md)

## Local installation with Docker Compose

Start from the repository root in a checkout separate from production. Use Docker Compose with support for the project files and Linux AMD64 builds. Enable emulation on ARM hosts. The default stack name is appmon-repo. Use a unique project name so the lab does not share volumes with another installation.

```sh
docker compose -p appmon-lab config -q
docker compose -p appmon-lab up -d --build
docker compose -p appmon-lab ps -a
```

Wait for config-init and setup to exit with code 0 and for db, backend, and frontend to report healthy. Run `curl -fsS http://127.0.0.1:3223/api/health/ready` and confirm the status is `ready`. If the port is occupied, set APPMON_HTTP_PORT before starting Compose and adjust the URL. The [base configuration](../../compose.yaml) mounts the database, configuration, and backups volumes. Run `docker compose -p appmon-lab stop` to stop the lab and retain the data.

On first installation, [setup](../../backend/src/production.rs) runs migrations and creates the admin account if both the user and domain tables are empty. If users are absent but domains exist, setup stops with BOOTSTRAP_REQUIRES_EMPTY_DATABASE. Check volume provenance before proceeding. Fresh installations disable Telegram alerts and both automatic backup settings.

On a new installation, run `docker compose -p appmon-lab exec backend app-mon-backend initial-admin-password` in a private terminal. Keep its output out of tickets and logs. Sign in as admin and follow your organization’s credential rotation procedure. The initial password file does not reflect subsequent password changes.

## Development

[CI](../../.github/workflows/ci.yml) uses Node.js 20.20.2 and [Rust 1.100.0](../../rust-toolchain.toml). Run these checks from the repository root.

```sh
(cd frontend && npm ci --ignore-scripts && npm run lint:pilot && npm test && npm run build)
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

Ignored Rust tests have extra prerequisites. CI uses four disposable databases for general integration tests, imports, schema readiness, and scheduled backups. The backup test uses two separate tmpfs mounts. Scheduler tests use a temporary wildcard certificate and WebShield tests use the locally built rule checker. Never point tests at operational data.

To run the backend directly, prepare PostgreSQL 16 with TimescaleDB as in the [database Dockerfile](../../deploy/production/Dockerfile.db). Export settings from [.env.example](../../.env.example) to the process. DATABASE_URL must include a password of at least 16 bytes. Use independent keys for JWT_SIGNING_KEYS_JSON and CONFIG_MASTER_KEY_B64. Set matching JWT_ACTIVE_KID and CONFIG_MASTER_KEY_ID values. Supply BOOTSTRAP_ADMIN_USERNAME and BOOTSTRAP_ADMIN_PASSWORD only for bootstrapping.

```sh
cargo run --locked -p app-mon-backend -- migrate
cargo run --locked -p app-mon-backend -- bootstrap-admin
unset BOOTSTRAP_ADMIN_USERNAME BOOTSTRAP_ADMIN_PASSWORD
cargo run --locked -p app-mon-backend
```

In a second terminal, after npm ci and with port 3223 available, run the following commands.

```sh
cd frontend
APPMON_DEV_PROXY_TARGET=http://127.0.0.1:8000 npm run dev
```

**Port settings.** [Vite](../../frontend/vite.config.js) and Compose both use port 3223. Vite targets 8223 by default, while [Rust](../../backend/src/config.rs) listens on 8000 by default. The command above aligns the two. Base Compose publishes only the frontend port.

## Server deployment and HTTPS

Use the same stack on Ubuntu hosts with Docker and Compose installed. Ubuntu version, production address, host sizing, organizational firewall rules, and rolling deployment strategy are [TBD — confirm with team]. The [frontend image](../../frontend/Dockerfile) includes Nginx. Check connectivity on the approved bind address. The default 127.0.0.1 accepts local connections only.

- For the [HTTPS overlay](../../compose.https.yaml), set APPMON_TLS_HOST to a lowercase DNS name and APPMON_TLS_CERT_DIR to the directory containing fullchain.pem and privkey.pem. Host port 443 maps to 8443 by default. The [entrypoint](../../frontend/https-entrypoint.sh) accepts APPMON_HSTS_MODE values off, on, or clear.
- For [database role separation](../../compose.database-roles.yaml), prepare APPMON_DB_ROLE_DIR with postgres-password, migration-url, and recovery-url. Set APPMON_ROLE_CONFIG_VOLUME for runtime configuration. Review the [provisioning SQL](../../deploy/production/database/provision-roles.sql) and [recovery template](../../deploy/production/database/provision-restore-template.sql) with the database administrator before enabling the overlay.
- After setting the variables, validate HTTPS with `docker compose -f compose.yaml -f compose.https.yaml config -q`. Use the same file combination for subsequent operations. Keep private keys, volume contents, and credentials out of Git.

## Operations

Use the release procedure for preflight and post-deployment checks. Compose does not guarantee uninterrupted service. Retain the previous release artifacts and a verifiable backup before migration. Check service logs, API readiness, and internal metrics when diagnosing failures.
