<p align="center">
  <img src="frontend/public/AppMonLogo.png" width="96" alt="AppMon logo">
</p>

# AppMon

AppMon is a self-hosted domain monitoring and incident management application. Use the dashboard to spot unavailable services, check response times, and see which TLS certificates are about to expire.

When a service goes down, open its check history to see when the problem started. Acknowledge the incident, record what you found, and review the impact on availability once the service recovers.

[User guide](docs/03-technical/user-guide/monitoring.md) · [Installation](docs/03-technical/deployment-guide.md) · [API reference](docs/03-technical/api-documentation.md) · [All documentation](docs/README.md)

## Features

- **Domain monitoring** — Schedule checks or run them on demand. Track HTTP status, latency, DNS changes, and certificate expiry.
- **Incidents and alerts** — Receive Telegram alerts, acknowledge incidents, add notes, and record root causes and corrective actions.
- **Availability and SLAs** — Compare domains and reporting periods. Check observation coverage to distinguish missing data from healthy service time.
- **Security** — Review domain scan results. Install the separate WebShield agent to monitor file changes on Linux servers.
- **PDF reports** — Download monitoring, SLA, performance, certificate, and WebShield reports.
- **Backup and recovery** — Create and verify AppMon backups. A separate NetWatch import lets you review historical data before activating it.

## Run locally

Install Docker with Docker Compose and support for Linux AMD64 images. From the repository root, run the following commands.

```sh
docker compose -p appmon-lab up -d --build
docker compose -p appmon-lab ps -a
```

On a fresh installation, AppMon creates its configuration, runs database migrations, and sets up the `admin` account. Wait for `config-init` and `setup` to exit with code 0 and for `db`, `backend`, and `frontend` to report `healthy`.

Open [AppMon on localhost](http://127.0.0.1:3223). Retrieve the initial password in a private terminal.

```sh
docker compose -p appmon-lab exec backend app-mon-backend initial-admin-password
```

Keep the output private. After signing in, open **Domain Management**, add a domain you manage, and check **All domains** for results. Enable Telegram delivery and automatic backups separately.

To stop the local services and keep your data, run `docker compose -p appmon-lab stop`.

## Development

The [frontend](frontend) uses React and Vite. Nginx serves the built application. The [backend](backend/src) uses Rust, Axum, and Tokio to serve the API and run background checks. PostgreSQL and TimescaleDB store configuration and observation history.

- [Run visual regression tests on desktop, tablet and mobile](frontend/visual/README.md)
- [Set up a development environment](docs/03-technical/deployment-guide.md#development)
- [Follow a check from the dashboard to the database](docs/03-technical/system-architecture.md)
- [Explore the architecture and data model](docs/02-architecture/README.md)
- [Troubleshoot installation and service issues](docs/03-technical/sop/SOP-diagnosis.md)
