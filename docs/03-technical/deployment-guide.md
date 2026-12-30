# Run and deploy AppMon

> Document type • Deployment guide | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `d565ad4`
>
> Related documents • [Documentation](../README.md) · [Glossary](../glossary.md) · [Index](README.md) · [Release procedure](sop/SOP-deployment-procedure.md) · [Troubleshooting](sop/SOP-diagnosis.md) · [Backups](sop/SOP-recovery.md)

## Fresh production installation

This walkthrough uses a fresh Ubuntu Server 24.04 LTS VM with 6 vCPUs, 12 GB RAM, 150 GB of storage, and a standard rootful Docker Engine. Build directly on the VM. The [base Compose file](../../compose.yaml) targets Linux AMD64. The VM size is an example deployment profile. Actual capacity depends on check frequency, endpoint count, retention, and backup activity.

| Long-running service | CPU limit | Memory limit |
|---|---:|---:|
| PostgreSQL 16 and TimescaleDB | 1.5 | 3 GiB |
| Rust backend | 2 | 1,536 MiB |
| Nginx and React frontend | 0.25 | 128 MiB |

Use a trusted deployment account with sudo access. Replace `yodhi`, `192.168.1.100`, `appmon.example.com`, and `admin@example.com` throughout. Run commands on the server unless a step specifies your workstation. Stop at any failed check. For an existing installation, use the [release procedure](sop/SOP-deployment-procedure.md) and preserve its project name and volumes.

### 1. Check the VM and install host tools

From your workstation, connect to the server.

```sh
ssh yodhi@192.168.1.100
```

Check the OS, CPU, memory, filesystem, and occupied ports.

```sh
cat /etc/os-release
uname -m
nproc
free -h
lsblk
df -h /
sudo ss -ltnp
```

Expect `x86_64` and six virtual CPUs for this example. Confirm the filesystem that will hold Docker data has the expected capacity after any VM disk expansion. Reserve port 3223 on loopback. The public HTTPS example also uses TCP 80 for certificate validation and TCP 443 for AppMon.

```sh
sudo apt update
sudo apt upgrade -y
sudo apt install -y ca-certificates curl git openssl htop jq unzip ufw certbot dnsutils
if [ -f /var/run/reboot-required ]; then cat /var/run/reboot-required; fi
```

If a reboot is required, run `sudo reboot` and reconnect over SSH. Set the example timezone and verify clock synchronization before MFA enrollment.

```sh
sudo timedatectl set-timezone Asia/Jakarta
sudo timedatectl set-ntp true
timedatectl status
```

### 2. Install Docker Engine and the Compose plugin

On a fresh host, add Docker's Ubuntu package repository and install the plugins. Use a current Compose release that supports the `!override` tag in the HTTPS overlay.

```sh
sudo install -m 0755 -d /etc/apt/keyrings
sudo curl -fsSL https://download.docker.com/linux/ubuntu/gpg -o /etc/apt/keyrings/docker.asc
sudo chmod a+r /etc/apt/keyrings/docker.asc
sudo tee /etc/apt/sources.list.d/docker.sources >/dev/null <<EOF
Types: deb
URIs: https://download.docker.com/linux/ubuntu
Suites: $(. /etc/os-release && echo "$VERSION_CODENAME")
Components: stable
Architectures: $(dpkg --print-architecture)
Signed-By: /etc/apt/keyrings/docker.asc
EOF
sudo apt update
sudo apt install -y docker-ce docker-ce-cli containerd.io docker-buildx-plugin docker-compose-plugin
sudo systemctl enable --now docker
sudo docker version
sudo docker compose version
sudo docker run --rm hello-world
sudo docker info --format '{{.DockerRootDir}}'
sudo df -h "$(sudo docker info --format '{{.DockerRootDir}}')"
```

Confirm Docker can pull and run the test image.

### 3. Check out the verified release

Use an empty directory. The example pins the revision that passed both GitHub Actions workflows. For a private repository, use an authorized Git credential helper or substitute `git@github.com:ekolancer/AppMonitoring.git` with an authorized deploy key.

```sh
sudo install -d -m 0750 -o "$USER" -g "$(id -gn)" /opt/appmon
cd /opt/appmon
git clone https://github.com/ekolancer/AppMonitoring.git .
git checkout --detach d565ad4d3dedd65def40b3900e153c34a343a561
git log -1 --oneline
git status --short
ls -l compose.yaml compose.https.yaml Dockerfile frontend/Dockerfile deploy/production/Dockerfile.db
sudo docker compose ls -a
sudo docker volume ls --filter label=com.docker.compose.project=appmon
```

Expect a clean checkout at `d565ad4`. If the project or its volumes already exist, establish ownership before proceeding. Compose reuses volumes with the same project name. The build also uses fixed local image tags, so check for other AppMon installations on the same Docker host.

### 4. Configure a private first start

Run all Compose commands from `/opt/appmon`, including after reconnecting. Compose loads the local `.env` automatically. This file selects the project and the base configuration. The [configuration initializer](../../backend/src/production.rs) generates database credentials, application keys, and the initial administrator password in the configuration volume.

```sh
cd /opt/appmon
umask 077
cat > .env <<'EOF'
COMPOSE_PROJECT_NAME=appmon
COMPOSE_FILE=compose.yaml
APPMON_BIND_IP=127.0.0.1
APPMON_HTTP_PORT=3223
EOF
chmod 600 .env
sudo docker compose config -q
sudo docker compose config --services
sudo docker compose config --images
sudo docker compose config --format json | jq '.services | map_values({cpus, mem_limit, ports})'
```

Confirm that only the frontend publishes a host port and that it binds to `127.0.0.1:3223`. This procedure uses the default resource limits. Keep the project name `appmon` throughout the installation.

### 5. Build and start the stack

Build sequentially to limit peak resource use. The backend image also supplies the initialization, setup, and maintenance commands. The first build downloads dependencies and compiles Rust. Monitor the VM with `htop` in another SSH session if needed.

```sh
sudo docker compose build db
sudo docker compose build backend
sudo docker compose build frontend
sudo docker image inspect appmon-repo-db:local appmon-repo-backend:local appmon-repo-frontend:local \
  --format '{{.RepoTags}} {{.Architecture}} {{.Id}}'
sudo docker compose up -d --no-build
sudo docker compose ps -a
sudo docker compose logs --tail=100 config-init setup backend
```

Expect three AMD64 images. Wait for `config-init` and `setup` to exit with code 0 and for `db`, `backend`, and `frontend` to become healthy. Follow startup with `sudo docker compose logs -f --tail=100`. Ctrl+C ends log viewing. If setup reports `BOOTSTRAP_REQUIRES_EMPTY_DATABASE`, stop and investigate the volumes. Setup creates `admin` only when both the user and domain tables are empty.

### 6. Verify readiness, storage, and memory

```sh
curl -fsS http://127.0.0.1:3223/api/health/ready | jq -e '.status == "ready"'
curl -I http://127.0.0.1:3223/
sudo docker stats --no-stream
sudo docker inspect $(sudo docker compose ps -aq) --format '{{.Name}} OOMKilled={{.State.OOMKilled}}'
sudo docker volume ls --filter label=com.docker.compose.project=appmon
sudo docker system df
free -h
df -h /
```

Expect `true` from the readiness check, HTTP 200 from the frontend, and `OOMKilled=false` for every container. Verify the three persistent volumes.

| Volume | Contents |
|---|---|
| `appmon_database` | PostgreSQL data, history, incidents, and SLA records |
| `appmon_configuration` | Database credentials, application keys, and bootstrap credentials |
| `appmon_backups` | Backup archives and manifests |

### 7. Enroll the administrator before opening network access

On your workstation, open a second terminal and keep the SSH tunnel running.

```sh
ssh -N -L 13223:127.0.0.1:3223 yodhi@192.168.1.100
```

Open `http://127.0.0.1:13223` on the workstation. On the server, use a private terminal for the next two commands. Keep their output out of logs, screenshots, and support tickets.

```sh
cd /opt/appmon
sudo docker compose exec backend app-mon-backend initial-admin-password
sudo docker compose --profile maintenance run --rm --no-deps maintenance configured mfa-enroll admin
```

1. Save the generated password in a password manager. The password command reads the original bootstrap file. Follow your organization's credential rotation procedure.
2. Add the returned `setup_key` to a time-based authenticator. The [CLI enrollment](../../backend/src/admin_mfa.rs) expires after 30 minutes. Check `expires_at` in the response.
3. Sign in as `admin` with the generated password and the current MFA code. Store the recovery codes shown by the [login page](../../frontend/src/pages/LoginPage.jsx) in a separate secure location.
4. Confirm dashboard and settings access. Sign out and sign in again with a fresh code. If an enrollment is still pending, use the original key. An expired, incomplete enrollment can be provisioned again. Reserve `--reset` for authorized recovery.

### 8. Prepare DNS, firewall rules, and a certificate

For a private installation, keep access on the SSH tunnel or use an approved internal HTTPS endpoint. For public DNS with Let's Encrypt, point the hostname to the server or its NAT gateway. Replace every example hostname below with the same lowercase DNS name. Check both A and AAAA records. Every published address must reach the correct host for certificate validation.

```sh
dig +short A appmon.example.com
dig +short AAAA appmon.example.com
sudo ss -ltnp
sudo ufw status verbose
```

The following example assumes SSH on TCP 22 and a fresh firewall. Allow your actual SSH port before enabling UFW and keep an existing SSH session open until a second login succeeds. Restrict SSH and HTTPS to approved sources at the network firewall. Docker-published ports can bypass UFW. Keep database and backend ports private.

```sh
sudo ufw allow 22/tcp
sudo ufw allow 80/tcp
sudo ufw allow 443/tcp
sudo ufw enable
sudo ufw status verbose
sudo certbot certonly --standalone --email admin@example.com --agree-tos -d appmon.example.com
sudo certbot certificates
```

The standalone HTTP-01 challenge requires inbound TCP 80 and a free local port 80 during issuance and renewal. Confirm the certificate paths printed by Certbot. For an internal CA, supply the corresponding full chain and key and use your CA's renewal process.

### 9. Enable the built-in HTTPS listener

The [frontend image](../../frontend/Dockerfile) runs as UID and GID 101. Give only trusted accounts access to group 101. These permissions assume rootful Docker without user namespace remapping.

```sh
sudo install -d -m 0750 -o root -g 101 /etc/appmon/tls
sudo install -m 0644 /etc/letsencrypt/live/appmon.example.com/fullchain.pem /etc/appmon/tls/fullchain.pem
sudo install -m 0640 -o root -g 101 /etc/letsencrypt/live/appmon.example.com/privkey.pem /etc/appmon/tls/privkey.pem
```

The [HTTPS overlay](../../compose.https.yaml) uses a shared bind address for both ports. Apply a final server-local override to keep HTTP on loopback and publish HTTPS on all IPv4 interfaces. Replace `0.0.0.0` with the VM's private interface address if access should be internal only.

```sh
cd /opt/appmon
cat > compose.production.yaml <<'EOF'
services:
  frontend:
    ports: !override
      - "127.0.0.1:3223:8080"
      - "0.0.0.0:443:8443"
EOF
printf '%s\n' '/compose.production.yaml' >> .git/info/exclude
cp .env .env.loopback
cat > .env <<'EOF'
COMPOSE_PROJECT_NAME=appmon
COMPOSE_FILE=compose.yaml:compose.https.yaml:compose.production.yaml
APPMON_BIND_IP=127.0.0.1
APPMON_HTTP_PORT=3223
APPMON_TLS_HOST=appmon.example.com
APPMON_TLS_CERT_DIR=/etc/appmon/tls
APPMON_HTTPS_PORT=443
APPMON_HSTS_MODE=off
EOF
chmod 600 .env .env.loopback
sudo docker compose config -q
sudo docker compose config --format json | jq '.services.frontend.ports'
sudo docker compose up -d --no-build
sudo docker compose ps -a
```

Check that 3223 binds only to loopback and 443 maps to container port 8443. The [HTTPS entrypoint](../../frontend/https-entrypoint.sh) accepts HSTS modes `off`, `on`, or `clear`. Keep HSTS off during initial verification.

```sh
curl --resolve appmon.example.com:443:127.0.0.1 -fsS https://appmon.example.com/api/health/ready | jq -e '.status == "ready"'
curl -I http://127.0.0.1:3223/
```

Expect readiness to return `true` and HTTP HEAD to return 308. The [HTTPS template](../../frontend/nginx-https.conf.template) redirects HTTP GET and HEAD to the configured hostname. Use HTTPS for API writes. From an authorized client, open `https://appmon.example.com`, check the certificate, and repeat the login and dashboard checks before closing the SSH tunnel.

If HTTPS fails, inspect `sudo docker compose logs --tail=100 frontend`. Restore the private first-start configuration with `cp .env.loopback .env` and `sudo docker compose up -d --no-build`. Keep the same project and volumes.

### 10. Automate certificate renewal

For the Certbot layout above, install a root-owned deploy hook. Match the exact certificate lineage reported in step 8. The hook updates both files and restarts only the frontend, briefly interrupting browser connections. Confirm the container name with `sudo docker compose ps`.

```sh
sudo install -d -m 0755 /etc/letsencrypt/renewal-hooks/deploy
sudo tee /etc/letsencrypt/renewal-hooks/deploy/appmon.sh >/dev/null <<'EOF'
#!/bin/sh
set -eu
[ "$RENEWED_LINEAGE" = "/etc/letsencrypt/live/appmon.example.com" ] || exit 0
install -m 0644 "$RENEWED_LINEAGE/fullchain.pem" /etc/appmon/tls/fullchain.pem
install -m 0640 -o root -g 101 "$RENEWED_LINEAGE/privkey.pem" /etc/appmon/tls/privkey.pem
/usr/bin/docker restart appmon-frontend-1
EOF
sudo chmod 0750 /etc/letsencrypt/renewal-hooks/deploy/appmon.sh
sudo systemctl enable --now certbot.timer
sudo certbot renew --dry-run
```

A dry run tests renewal. To exercise the deploy hook with the current live certificate during a maintenance window, run `sudo certbot renew --dry-run --run-deploy-hooks` and repeat the HTTPS readiness check.

### 11. Start monitoring and verify the first backup

1. Add a few domains you are authorized to monitor. Keep default concurrency initially. A five-minute interval is an example starting point. Verify manual checks, DNS, HTTP, TLS, response time, and history over at least three scheduled cycles.
2. Check the incident timeline and SLA views. Use a controlled test target for outage and recovery checks. Configure Telegram if required and confirm test delivery. Telegram alerts and automatic backups start disabled.
3. Create a backup on the running stack. Use the exact `file` value from the result when prompted. This example assumes the default unencrypted local backup configuration. For encrypted archives, follow the [recovery procedure](sop/SOP-recovery.md) for identity file mounts.

```sh
cd /opt/appmon
sudo docker compose --profile maintenance run --rm --no-deps maintenance configured backup-create
printf 'Enter the archive filename from the file field\n'
read -r ARCHIVE
sudo docker compose --profile maintenance run --rm --no-deps maintenance configured backup-verify "$ARCHIVE"
```

Confirm `valid` is true and record the checksum and schema version. Verify restoration separately in an isolated environment. Enable scheduled backups in administrator settings and confirm the next scheduled run succeeds. Choose retention based on actual growth. Keep encrypted off-host copies of archives, manifests, and the configuration volume, with recovery keys protected separately.

The [storage check](../../backend/src/storage_capacity.rs) requires at least 20% free space after a positive reservation. [Backup creation](../../backend/src/backup.rs) reserves 2 GiB for the dump. Check the filesystem backing the backup volume and allow additional room for TimescaleDB growth, Docker build cache, and restore operations.

### 12. Complete the production handover

- [ ] Record the revision, image IDs, project name, volume names, and active Compose files.
- [ ] Confirm Docker starts at boot, the three long-running services are healthy, and both initialization tasks exited successfully.
- [ ] Verify synchronized time, approved port exposure, HTTPS trust and renewal where applicable, administrator MFA, and recovery code storage.
- [ ] Confirm scheduled observations, incident recovery, and configured notification delivery.
- [ ] Verify the backup, off-host copies, and recovery procedure. Record the last successful restore drill.
- [ ] Review CPU, memory, disk growth, and scheduler lag after 24–48 hours before increasing the monitoring workload.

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

See the [production walkthrough](#fresh-production-installation) for initial setup, HTTPS, and renewal.

- For [database role separation](../../compose.database-roles.yaml), prepare APPMON_DB_ROLE_DIR with postgres-password, migration-url, and recovery-url. Set APPMON_ROLE_CONFIG_VOLUME for runtime configuration. Review the [provisioning SQL](../../deploy/production/database/provision-roles.sql) and [recovery template](../../deploy/production/database/provision-restore-template.sql) with the database administrator before enabling the overlay.

## Operations

Run these commands from `/opt/appmon` with the same project and environment used during installation.

| Task | Command |
|---|---|
| Check all services | `sudo docker compose ps -a` |
| Inspect resource usage | `sudo docker stats --no-stream` |
| Follow application logs | `sudo docker compose logs -f --tail=100 backend frontend db` |
| Restart one service | `sudo docker compose restart backend` |
| Stop the stack | `sudo docker compose stop` |
| Start from local images | `sudo docker compose up -d --no-build` |
| Check Docker storage | `sudo docker system df` |

**Never use `docker compose down -v` on production.** It removes the project's persistent volumes. Use the [release procedure](sop/SOP-deployment-procedure.md) for upgrades. Retain previous images and a verified backup before migration. Plan for downtime and check readiness, authentication, and observation continuity after deployment.
