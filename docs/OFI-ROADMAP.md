# AppMon OFI roadmap and checklist

> A self-contained monitoring and incident management platform that is lightweight, secure, and easy to operate.

Planning document for the application team • December 19, 2026 • Initial code baseline `5b6f76f`

> References marked **archive** are available in commit `f510f2e` before the cleanup. Paths are relative to `docs/`. For example, run `git show f510f2e:docs/TESTING.md` from the repository root to read the testing guide. Text following `#` identifies a section in the original document.

## Principles for all phases

For each improvement in phases 1–6, start with the running implementation and choose the smallest change that meets the success criteria.

1. **Preserve what works.** Check existing behavior and regression tests. Protect historical data, SLA accuracy, settings, active API contracts, and NetWatch restore compatibility. Where the implementation already meets the criteria, record verification evidence.
2. **Optimize based on evidence.** Identify a reproducible bottleneck or failure. Fix the affected component and compare results under the same conditions.
3. **Extend through modular changes.** Reuse existing components. Add functions or modules for unmet needs. Prefer additive schema migrations that preserve existing data and maintain compatible defaults.

If a rewrite or compatibility change is necessary, document the technical rationale, scope, impact on users and data, migration steps, and recovery path. Avoid unrelated changes.

## How to use this roadmap

Each ID represents one *Opportunity for Improvement* (OFI) and appears once in the checklist for the responsible phase. **P1** identifies the highest priority in that phase. **P2** covers follow-up improvements. IDs follow the agreed list, including five additions, APP-95–APP-99. Technical dependencies determine the order of work within a phase. Priorities for the five additions are proposed.

An unchecked box means the item still needs verification against the roadmap criteria. Some capabilities may already exist in part or in full. Check running behavior and regression tests first. If the criteria are met, attach evidence without rebuilding the feature. Check off an item after implementation or verification, successful relevant tests, and evidence collection. Explicitly identify deferred P2 items in release notes.

## Product boundaries

- Domains are the primary objects. Additional endpoints are user-selected paths on registered domains. Default profiles work without an IP address, port, or agent.
- Results reflect what AppMon observes. Failed content validation, high latency, and IP correlation do not establish an internal cause. HTTP responses alone cannot fully describe pages that require JavaScript execution.
- Preserve Rust, PostgreSQL/TimescaleDB, React, Docker Compose, NetWatch restore compatibility, history, SLA calculations, and existing Security, WebShield, and agent functions. Evaluate new dependencies using measurements.
- System health covers AppMon itself. Agent development, target server metrics, internal service checks, and multi-location monitoring are outside these phases.
- The scope excludes dependency and infrastructure maps, service discovery, assignment of responsible individuals, cross-team management, approvals, and ticketing.

## Delivery plan

| Phase | Main outcome | P1 | P2 | Total |
|---|---|---:|---:|---:|
| [1](#fase-1) | Backend reliability and performance | 19 | 5 | 24 |
| [2](#fase-2) | Access and data security | 12 | 2 | 14 |
| [3](#fase-3) | Domain monitoring accuracy | 23 | 9 | 32 |
| [4](#fase-4) | Incidents and notifications | 20 | 5 | 25 |
| [5](#fase-5) | Analytics, SLAs, and reports | 11 | 17 | 28 |
| [6](#fase-6) | Dashboard and operational usability | 9 | 5 | 14 |
| **Total** | **24 backend, 14 security, 99 application** | 94 | 43 | 137 |

Phase 1 and urgent security work can proceed together. Start subsequent phases after testing their dependencies. Record team capacity and baseline results before setting release dates.

## Initial targets to validate

These figures are proposals from the initial discussion. Assess feasibility on representative hardware and workloads before adopting them as release criteria.

| Indicator | Initial target | Evaluation |
|---|---|---|
| Capacity | 1,000 active domains | Record intervals, endpoint count, response time distribution, timeouts, and test duration. Check queue growth. |
| Dashboard API latency | P95 below 500 ms | Compare each endpoint with the same active user count and dataset. |
| Scheduler lag | P95 below 10% of the interval | Calculate the delay ratio per check. Report missed slots separately. |
| Dashboard traffic | At least 60% lower | Compare requests per active tab per minute against baseline. Also measure transfer bytes and data age. |
| Data freshness | At least 99% | Measure the share of active domains with observations inside the profile-specific limit. |
| Worker recovery | Zero duplicate results on retry | Reconcile job identities and persisted results after lease expiration. |
| AppMon availability | 99.9% monthly | Use an independent observer outside the AppMon process. |
| Backup and recovery | Verify 100% of backups and run monthly drills | Initial recovery point objective (RPO) of 24 hours and recovery time objective (RTO) of 60 minutes. |
| Administrative access | Account-level MFA choice, reauthentication and logging for sensitive operations | Match active accounts and administrative actions to audit evidence. |

<a id="fase-1"></a>

## Phase 1 — Backend reliability and performance

Start with BE-01. Record initial results before changing queries or concurrency. Follow with instrumentation, worker isolation, scheduler and API optimization, then data recovery.

Start with the [worker and scheduler](../backend/src/monitoring.rs), [status](../backend/src/monitor_status.rs), [UI polling](../frontend/src/App.jsx), and [backup](../backend/src/backup.rs).

### Phase 1 · P1

- [x] **BE-01** Measure baselines for 100, 500, and 1,000 domains under normal responses, slow responses, and simultaneous timeouts. Save machine specifications, intervals, latency, and resource usage.
- [x] **BE-02** Spread scheduled due times, prioritize critical domains without starving others, and reconcile configuration changes with periodic checks.
- [x] **BE-03** Make concurrency configurable within safe limits. Reserve capacity for scheduled checks during heavy manual demand.
- [x] **BE-04** Compare query plans and lock waits for scheduling, history, and the dashboard. Verify indexes against representative data.
- [x] **BE-05** Calculate queue capacity per batch and insert jobs atomically. Test competing transactions, queue limits, and duplication.
- [x] **BE-06** Tune pool sizes, acquisition timeouts, and reserved connections for the API and workers using measurements.
- [x] **BE-07** Set polling intervals by data type, pause hidden tabs, and prevent overlapping requests.
- [x] **BE-08** Fetch result changes since the last revision, including domain removal. Reload all results after a revision gap.
- [x] **BE-09** Use revisions or ETags for configuration, domains, and intervals. Test invalidation after edits, restores, and session changes.
- [x] **BE-13** Isolate SSL digest and auxiliary task failures from job acquisition. Keep mandatory consistency checks before execution.
- [x] **BE-14** Show monitoring health per worker, the latest cycle, last successful observation, failures, and pool usage.
- [x] **BE-15** Measure actual start times against schedules, including P95 delay, missed schedules, and coalesced slots.
- [x] **BE-16** Track queue depth, oldest job age, worker utilization, and rejections at capacity.
- [x] **BE-17** Compare observation age to the interval plus tolerance. Distinguish stale results, missing data, and UI refresh failures.
- [x] **BE-18** Verify persistent outbox delivery, deduplication, retry backoff, attempt limits, and visibility of failed deliveries after restart.
- [x] **BE-19** Schedule backups, set retention, and maintain a separate copy. Verify each archive, display the age of the last valid backup, and alert on failure.
- [x] **BE-20** Test native and NetWatch recovery in isolated databases, including interruptions, activation, history, new observations, and rollback.
- [x] **BE-21** Test graceful shutdown and abrupt restart during active jobs. Reclaim expired leases without duplicating results.
- [x] **BE-22** Link requests, jobs, observations, and incidents through structured logs, metrics, and trace identifiers.

### Phase 1 · P2

- [x] **BE-10** Evaluate TimescaleDB compression and retention. Simulate the impact before enabling deletion and protect historical data.
- [x] **BE-11** Build historical aggregates for long-term reports. Compare results with raw data at period boundaries, during outages, and across data gaps.
- [x] **BE-12** Add SSE result updates. Test authorization, reconnection, resynchronization, and fallback polling.
- [x] **BE-23** Send heartbeats to an independent checker. Test alerts when the entire AppMon host goes offline.
- [x] **BE-24** Project database and backup growth and remaining disk space from trends. Show uncertainty when samples are insufficient.

### Phase 1 verification

- **BE-24** The Storage dialog projects 30 days of PostgreSQL size, native backup storage, and filesystem free space visible to the backend, with ranges based on observed rates. Fewer than three samples or less than 48 hours of coverage produces an insufficient-samples state. A PostgreSQL fixture verified actual sampling, one slot per day, restart behavior, distinct series identities, and old sample cleanup. All 73 Rust tests, 40 frontend tests, the BE-20 restore regression, and Chrome display checks passed. See the projection rules (archive `DEVELOPMENT.md#proyeksi-kapasitas-penyimpanan`) and verification drill (archive `TESTING.md#drill-proyeksi-penyimpanan-be-24`).
- **BE-23** The backend sends an HTTPS heartbeat to an independent checker while ready. A Docker drill stopped every fixture service. The checker in another container sent exactly one outage webhook 12.07 seconds after the last ping and one recovery webhook when readiness returned. It rejected certificates without a trusted CA. All 70 Rust library tests and the BE-22 regression passed. See heartbeat settings (archive `DEPLOYMENT.md#heartbeat-di-pemeriksa-independen`) and the outage drill (archive `TESTING.md#drill-heartbeat-be-23`).
- **BE-22** JSON logs connect HTTP requests, jobs, batches, committed observations, and incident transitions through operational IDs. Prometheus counts events with bounded label categories. An isolated drill verified five observations, opening and closing one incident, two child jobs, idempotent replay, a scheduled job without an HTTP request, and exclusion of sensitive values from logs. All 69 Rust library tests and the BE-20 restore and BE-21 lease recovery regressions passed. See the tracing contract (archive `DEVELOPMENT.md#penelusuran-hasil-monitoring`) and verification runner (archive `TESTING.md#drill-log-dan-metrik-be-22`).
- **BE-21** An isolated Docker drill stopped the backend during an HTTP response while a manual job held a lease. `SIGTERM` exited with 0 and `SIGKILL` with 137. After restart, the worker waited for the 45-second lease to expire naturally. In each scenario the same job was claimed twice with distinct tokens, recovered once, and produced exactly one history row and one ledger entry. Idempotent resubmission and another restart preserved both. The BE-20 restore regression also passed. See the lease recovery drill (archive `TESTING.md#drill-shutdown-dan-pemulihan-lease-be-21`).
- **BE-20** An isolated PostgreSQL/TimescaleDB drill verified native restore by checking table contents and sequences. NetWatch recovery included two synthetic history rows, one from a compressed chunk. Interrupting native restore left a separate target. Backend restart cleaned up interrupted NetWatch staging. Both paths stored a new HTTP 200 observation after activation. Rollback restored the original history, while the new observations remained available in their respective restored databases. See the synthetic restore runner (archive `TESTING.md#drill-restore-sintetis-be-20`).
- **BE-19** Concurrent interval triggers produced one job. PostgreSQL 16 tests on two temporary filesystems verified archives and manifests, rejection of truncated archives with readable tables of contents, checkpoint retention when a copy was corrupt, valid backup age when the latest archive was missing, and persistent deduplicated failure events. All 69 Rust library tests, 6 integration tests, and 40 frontend tests passed. Chrome checks covered age, copy settings, and failure messages. See backup operations and configuration (archive `DEPLOYMENT.md#jadwal-salinan-terpisah-dan-kesehatan-backup`).
- **BE-17** Dashboard and Details distinguish stale data, domains without observations, and refresh failures. The age limit is the effective domain interval plus 30 seconds. Tests covered the exact boundary and values beyond it, interval overrides, unknown HTTP status, aging during failed refreshes, and recovery on success. All 40 frontend tests, lint, build, and Chrome checks of both pages with an API fixture passed. See freshness rules (archive `DEVELOPMENT.md#kesegaran-hasil-monitoring`).
- **BE-14** The dashboard shows scheduler, check, and SSL digest health, the last cycle, latest stored and online observations, failures, and API and worker pool usage. TimescaleDB tests covered startup diagnostics, a busy worker connection, continued checks after digest failure, and persisted offline DNS results. All 69 Rust library tests, 10 TimescaleDB integration tests, and 37 frontend tests passed. Chrome displayed the panel at widths of 390 and 1,440 px with no domains. See the monitoring health contract (archive `DEVELOPMENT.md#kesehatan-mesin-monitoring`).
- **BE-12** The dashboard receives revision signals over SSE with bearer authentication. Reconnection resumes from the last applied summary revision. Deltas recover missed changes and full snapshots replace invalid cursors. Results polling resumes every 5 seconds when streaming fails. Tests covered access denial, revocation during a connection, reconnection, reset, instance changes, and fallback for failed or stalled streams. All 68 Rust library tests, 7 TimescaleDB integration tests, and 37 frontend tests passed. See the SSE and polling contract (archive `DEVELOPMENT.md#sse-dan-fallback-polling`).
- **BE-11** The aggregate endpoint supports up to 400 days of daily buckets. Aggregate and raw results matched in an 89-day fixture covering Jakarta reporting boundaries, observations exactly on UTC boundaries, downtime, unknown states, empty days, and historical backfill followed by refresh. All 68 Rust library tests and 6 TimescaleDB integration tests for analytics, reports, and history passed. See the daily aggregation contract (archive `DEVELOPMENT.md#agregasi-history-jangka-panjang`).
- **BE-10** For 518,400 observations across 1,000 domains, compressing 15 chunks reduced history from 255.14 to 104.95 MiB. Age-based retention removed all 14,400 NetWatch rows in the test. A cutoff before the first NetWatch chunk preserved them all and reduced storage to 96.11 MiB. The simulation used a temporary database with automatic retention still disabled. See the simulation and query measurements (archive `OFI-BE-10-TIMESCALE-STORAGE.md`).
- **BE-09** Configuration, intervals, domain lists, and domain details use session- and instance-specific ETags. The backend returns `304` without a body when metadata still matches. Tests covered validator changes after edits, domain deletion, different or revoked sessions, and switching to a restored database with an older configuration revision. All 68 Rust library tests, 14 TimescaleDB and import integration tests, and 34 frontend tests passed. See metadata revalidation (archive `DEVELOPMENT.md#validasi-ulang-metadata-dashboard`).
- **BE-08** The dashboard requests changes since the last applied cursor. The API returns changed domains and removals, or a full snapshot when the cursor cannot resume. Tests covered commit order, rollback, deletion and re-addition, result reset, restart, and cursors outside the 4,096-revision window. All 67 Rust library tests, 10 TimescaleDB and import integration tests, one scheduler and API load regression, and 29 frontend tests passed. See result synchronization (archive `DEVELOPMENT.md#sinkronisasi-hasil-monitoring`).
- **BE-06** Separate API and worker pools each use 6 connections, with respective acquisition limits of 1,200 ms and 800 ms. Under a repeated workload with the Compose database quota, scheduler results increased from 77 to 120 and successful API responses changed from 4,987 to 4,676. Neither run sampled an acquisition timeout. Saturation tests verified timeouts and connection reserves in both directions. See the BE-06 pool profile (archive `OFI-BE-06-DB-POOL.md`).
- **BE-05** The scheduler reads capacity once under the queue lock and inserts jobs and updates slots in one SQL statement. With 1,000 domains and 91 pending scheduled jobs, `EXPLAIN ANALYZE` recorded one capacity scan, five inserts, and five slot updates. With no candidates, it skipped the scan. Integration tests exercised two schedulers competing with manual submissions, limits of 100 total and 96 scheduled jobs, duplicate-free retries, and rollback on schedule update failure. All 67 library tests, seven integration tests, and six BE-03 load regressions passed.
- **BE-04** With 1,000 domains and 496,000 observations, median scheduler capacity query time fell from 25.03 to 3.70 ms, generic-plan history page time from 20.20 to 5.25 ms, and latest dashboard results from 142.56 to 8.01 ms. Replay measured a drop in P95 scheduler guard acquisition from 406.90 to 132.77 ms. Controlled lock and regression tests passed. See the query and lock profile (archive `OFI-BE-04-QUERY-PROFILE.md`).
- **BE-03** The database enforces shared slot limits from persisted settings. Six scenarios with 4, 6, and 8 slots passed. During simultaneous timeouts, three manual checks stored results in each profile. Respectively 2, 4, and 6 scheduled probes kept running alongside two active manual probes. Regression tests verified reserved queue capacity for scheduled jobs when manual work reached its class limit. See the concurrency report (archive `OFI-BE-03-CONCURRENCY.md`).
- **BE-02** Regression tests verified initial schedule distribution, recurring phase offsets, bounded priority via `monitor-critical`, and reconciliation signals following configuration changes. All nine comparisons passed. Across 1,000 domains, 30-second coverage went from 224 to 1,000 for normal responses, 216 to 288 for slow responses, and remained 16 for timeouts. See the scheduler comparison (archive `OFI-BE-02-SCHEDULER.md`).
- **BE-15 and BE-16** Lag histograms populated in every scenario. Integration tests verified missed and merged slots, capacity, job age, utilization, and counter increments when queues filled. All 66 backend library tests and four TimescaleDB integration tests passed. See the scheduler notes for metric interpretation (archive `OFI-BE-02-SCHEDULER.md`).
- **BE-01** All nine baseline scenarios passed on isolated TimescaleDB. Of 1,000 domains, 224 returned normal results, 216 slow results, and 16 timeout results within 30 seconds in the respective runs. Prioritize scheduler cadence (BE-02) and BE-15 and BE-16 measurements before changing concurrency. See the baseline report for methodology, latency, queue, and resource details (archive `OFI-BE-01-BASELINE.md`).
- **BE-07** Results and status loaded every 5 seconds. Domain metadata, configuration, and intervals loaded at least 30 seconds after the preceding metadata refresh or on demand. Lint, 24 frontend tests, and build passed. Simulated API checks covered initial loading, metadata intervals, hidden-tab suspension, and prevention of overlapping requests.
- **BE-13** A temporary TimescaleDB integration test injected an early SSL digest failure. Scheduled and manual probes still stored results. Rust formatting and 66 library tests passed offline using the AppMon BuildKit cache.
- **BE-18** Four existing outbox integration tests passed on the same fixture. They covered deduplication, leases, delivery recovery, backoff, retry limits, and dead-letter visibility without raw errors. The existing delivery path was reused.

**Final verification** The comparison of 12 scenarios per version (archive `OFI-PHASE1-VERIFICATION.md`) used `5b6f76f` and `471b5ac`. With 1,000 domains over 30 seconds, normal coverage rose from 208 to 1,000, slow coverage from 216 to 273, and timeout coverage stayed at 16. After 60 seconds of target recovery, online coverage increased from 490 to 1,000. Each of the 5,131 completed jobs in the final version had one result and one ledger entry. The report includes P95, CPU, RAM, queue data, test limitations, and recovery results.

- [x] Repeat the same load profile before and after changes. Include manual check bursts, simultaneous timeouts, SSL digest failure, and restart during active jobs.

**Restore BE-20** Before the fix, native restore passed 6/6 and NetWatch 4/6. After the staging pool update, the NetWatch worker passed 12/12 and both paths passed four complete drills. The cause of the original 50-second timeout remains unknown. The release report (archive `OFI-PHASE1-RELEASE.md`) distinguishes that finding from the reproducible history discrepancy.

- [x] Verify the queue returns to normal after demand drops, with no duplicate results or stranded jobs. Report P95, resource usage, tested capacity, and both restore outcomes.

### General release checklist · Phase 1

Release evidence for BE-01–BE-24 (archive `OFI-PHASE1-RELEASE.md`) covers the cumulative implementation through Phase 6 and the workspace BE-20 fix. The results apply to isolated local testing.

- [x] Map preservation, optimization, extensions, rationale, compatibility, and evidence to each ID.
- [x] Record initial state, changes, expected results, and regressions on synthetic fixtures.
- [x] Check Rust, frontend lint, tests and build, and separate application and importer database tests. All 109 additional CI-selected tests passed across the combined local runs.
- [x] Test fresh installation and a Compose upgrade on existing volumes. Check history, configuration, users, and WebShield.
- [x] Test native and NetWatch restore, interruption, activation, new observations, and rollback. No private fixture was available.
- [x] Document how to disable the changes and test recovery of a three-volume snapshot on the old version.
- [x] Attach results, before-and-after metrics, limitations, and follow-up work without sensitive data.

<a id="fase-2"></a>


## Phase 2 — Access and data security

HTTPS, MFA, secret protection, and backups can start alongside Phase 1. Map existing permissions before migrating roles. Establish access boundaries and network policies before enabling new endpoints.

Start with [authentication](../backend/src/auth.rs), [network policy](../backend/src/network.rs), [audit](../backend/src/audit.rs), and deployment (archive `DEPLOYMENT.md`).

### Phase 2 · P1

- [x] **SEC-01** Set up internal HTTPS with trusted certificates and a transition from HTTP. Verify login, API access, restore uploads, and live updates.
- [x] **SEC-02** Offer optional per-account MFA through My sessions for all roles. New accounts start without MFA. Preserve active factors on upgrade and provide single-use recovery codes.
- [x] **SEC-03** Show active sessions and login history. Test expiration, revocation, and reauthentication with a password and any active second factor. Revoke all sessions when MFA changes.
- [x] **SEC-04** Map administrator and operator rights to legacy roles. Add a viewer if needed. Test API and UI permissions without expanding imported account privileges.
- [x] **SEC-05** Record actor, time, object, change, and outcome for administrative actions, including restore, account management, and network policy.
- [x] **SEC-06** Inventory secrets, separate them from source code, and document rotation and access recovery for older backups.
- [x] **SEC-07** Apply consistent destination policies to DNS resolution, redirects, additional endpoints, and diagnostics. Test explicit private network permissions.
- [x] **SEC-08** Rate-limit login, manual checks, diagnostics, and expensive operations. Keep routine polling available.
- [x] **SEC-09** Separate runtime, migration, and recovery database privileges. Test the minimum functions of each role.
- [x] **SEC-10** Apply UI-compatible HTTP security headers. Enable HSTS after verifying HTTPS readiness.
- [x] **SEC-13** Encrypt backups and verify integrity before activation. Store keys separately and test recovery with the corresponding key.
- [x] **SEC-14** Redact credentials, tokens, and sensitive data in logs, audits, notifications, exports, and incident evidence. Test with synthetic values.

### Phase 2 · P2

- [x] **SEC-11** Monitor Rust, npm, and image dependencies in CI. Record components, update priorities, and regression results.
- [x] **SEC-12** Restrict process privileges, writable volumes, and container resources. Verify Compose startup, updates, and restore.

### Phase 2 verification

- **SEC-01** The HTTPS Compose override uses an internal certificate, redirects HTTP GET and HEAD to a fixed HTTPS origin, and rejects HTTP POST. An isolated Nginx drill verified fixture CA and DNS identity, login, API authentication, a NetWatch upload with two verified staging rows, SSE revisions, and result deltas. Base HTTP mode, Compose configuration, 40 frontend tests, lint, and build also passed. See internal HTTPS (archive `DEPLOYMENT.md#https-internal`) and verification (archive `TESTING.md#drill-https-internal-sec-01`).
- **SEC-02** Revised December 29, 2026. Four authentication integration tests passed. Chrome verified initial login without MFA, QR enrollment, TOTP confirmation, recovery, disabling MFA, and subsequent login for a desktop administrator and a regular user on a narrow screen. An isolated upgrade preserved the existing administrator factor and session and rejected missing codes and reused recovery codes. See MFA guidance (archive `DEPLOYMENT.md#mfa-per-akun`) and SEC-02 tests (archive `TESTING.md#mfa-per-akun-sec-02`).
- **SEC-03** Reauthentication remains valid for five minutes in the same session. Factor changes require dedicated verification and revoke all account sessions. API and browser tests covered session isolation, expiration, incorrect codes, revocation, and history. Native and NetWatch restore drills passed, including activation and rollback. See session operations (archive `DEPLOYMENT.md#sesi-dan-riwayat-login`) and SEC-03 tests (archive `TESTING.md#sesi-dan-autentikasi-ulang-sec-03`). Local evidence was recorded in `artifacts/tests/mfa-20261229/`.
- **SEC-04** Administrator maps to legacy `admin` and Operator to `user`. The two roles met the required administrative and read access needs. API and Chrome checks confirmed Operator read access and restricted administrative controls. Import tests rejected privilege expansion and preserved disabled status. After restore, an imported Operator could read history but could not access administrative endpoints. Disabled accounts and unknown roles could not sign in. Backend and frontend tests, pilot lint, and build passed. See the permissions matrix (archive `DEPLOYMENT.md#hak-akses-administrator-dan-operator`) and drill (archive `TESTING.md#matriks-hak-akses-dan-impor-sec-04`).
- **SEC-05** Existing tables record actor, time, object, changes, and outcomes for accounts, network policy, and recovery. TimescaleDB tests verified rejection and rollback when a success audit write failed. Native and NetWatch drills covered successful and failed attempts, interruption, cancellation, activation, and repeat recovery without duplication. Fixture audits excluded synthetic passwords, hashes, tokens, archive names, upload contents, and CIDRs. All 75 backend and 7 integration tests passed. See audit retrieval (archive `DEPLOYMENT.md#audit-tindakan-administratif`) and verification (archive `TESTING.md#audit-administratif-sec-05`).
- **SEC-06** The inventory records runtime locations, rotation, and backup dependencies for each secret. Git and both Docker contexts exclude private files. An isolated drill verified mode 0600, configuration publication, master key rotation rollback and retry, continued MFA login, JWT key transition and revocation, and restoring a pre-rotation backup. The archive key opened the copy and the active master key could rewrap its secrets. The original archive passed verification with an unchanged checksum. Synthetic output checks, 75 backend tests, 7 integration tests, and both restore regressions passed. See the inventory and runbook (archive `SECRET-OPERATIONS.md`) and drill (archive `TESTING.md#rotasi-secret-dan-backup-lama-sec-06`).
- **SEC-07** DNS resolution, redirects, additional endpoints, and diagnostics check destination identity, scheme, port, and every DNS answer before using the approved address. Host rules precede suffix rules. Redirects to HTTP require destination permission. Local tests verified rejection before connection and certificate diagnostics without HTTP. A Docker DNS drill rejected unauthorized private targets, CIDRs outside the rule despite an allowed suffix, and unapproved additional ports. Correct permissions yielded new observations. All 80 backend tests, 7 integration tests, both restore regressions, and audit regression passed. See target rules (archive `DEPLOYMENT.md#network-policy-untuk-target-monitoring`) and verification (archive `TESTING.md#network-policy-sec-07`).
- **SEC-08** Account and peer address limits protect login and reauthentication. Nginx enforces per-client quotas on HTTP and HTTPS using peer addresses. Backend per-account and per-process limits cover weighted manual monitoring, diagnostics, reports, archives, manual aggregate refresh, manual alert delivery, and rule publication. The drill confirmed 429 and Retry-After, two isolated proxy IPs, idempotent replay, continued dashboard and job polling, and new scheduled observations when manual quotas ran out. All 82 backend and 11 integration tests passed, as did HTTPS, SSE, native and NetWatch restore drills. See operation limits (archive `DEPLOYMENT.md#rate-limit-operasi`) and verification (archive `TESTING.md#rate-limit-sec-08`).
- **SEC-09** The optional Compose configuration separates three PostgreSQL logins without superuser rights. Isolated tests covered monitoring, reports, aggregate refresh, backups, and column privileges for WebShield triage. Runtime could not run DDL, alter the migration ledger, or delete audit records. The migrator completed repeated setup and storage configuration. Recovery could not access the active database. Native restore passed table and sequence verification. NetWatch passed worker interruption, staging cancellation, compressed history verification, and new observations after activation. Single-credential deployment regression, 82 backend unit tests, and 18 authentication, configuration, and import tests passed. See the role runbook (archive `DATABASE-ROLES.md`) and drill (archive `TESTING.md#pemisahan-role-database-sec-09`).
- **SEC-10** Nginx applies CSP, Permissions-Policy, nosniff, referrer policy, and framing protection over HTTP and HTTPS. The drill covered pages, asset caching, API, SSE, NetWatch uploads, redirects, and errors including 429. Chromium completed MFA login, dashboard SSE, and PDF downloads without CSP violations. All 40 frontend tests passed. A trusted CA fixture verified HSTS off by default, HTTPS-only `max-age=300` after verification, and removal with `max-age=0`. Production HSTS depends on validation from user devices. See the deployment runbook (archive `DEPLOYMENT.md#header-keamanan-dan-hsts`) and drill (archive `TESTING.md#header-keamanan-http-dan-hsts-sec-10`).
- **SEC-13** Native backups support age encryption with a public recipient at runtime and a private identity in maintenance. An isolated PostgreSQL drill verified manual jobs, encryption of older native uploads, ciphertext copies on a separate volume, and restore with the right key. Missing, incorrect, or co-located keys were rejected before destination creation. Modified ciphertext failed even after recomputing manifest SHA-256. Altered table evidence prevented post-restore verification. Legacy backup, NetWatch, and database role regressions passed with 82 backend and 40 frontend tests. See encryption operations (archive `DEPLOYMENT.md#enkripsi-backup-native`) and verification (archive `TESTING.md#enkripsi-dan-pemulihan-backup-sec-13`).
- **SEC-14** Synthetic markers tested Nginx, backend, and PostgreSQL logs, audit rows, history, incidents, new and legacy WebShield evidence, and PDF exports. Correlation IDs, actors, statuses, origins, and finding IDs remained traceable. Notification tests verified redaction before delivery. All 85 backend tests and HTTPS, SSE, and NetWatch upload drills passed. Backup archives and migration exports remain private recovery artifacts. See operational output rules (archive `DEPLOYMENT.md#penyamaran-data-pada-keluaran-operasional`) and verification (archive `TESTING.md#penyamaran-keluaran-sec-14`).
- **SEC-11** Dependabot and the Dependency monitoring workflow cover Cargo, npm, and backend, frontend, database, and agent images. The workflow retains JSON and per-component priorities. Local verification used the same CI helpers for workflow syntax, two lockfile scans, four image scans, and four smoke tests. The baseline ranked the database image P0 because Alpine 3.21 was beyond regular support. All 85 backend and 40 frontend tests and HTTPS, SSE, and NetWatch upload drills passed. Hosted runs depend on workflow publication. See update priorities and regression results (archive `DEPENDENCY-MONITORING.md`). Preproduction SEC-11 verification (archive `DEPENDENCY-MONITORING.md#sec11-runtime`) recorded a reduction from 48 to 0 critical entries across three runtime images and recovery testing. P1 verification (archive `SEC11-P1-SCAN.md`) reduced HIGH entries from 124 to 0 across the three runtimes and recorded backup, rollback, and scan limitations. YARA and build-stage follow-up (archive `SEC11-BUILD-SCAN.md`) separated open vendor findings from image scan results. Mitigation of three YARA CVEs (archive `SEC11-YARA-MITIGATION.md`) replaced the WebShield validator with YARA-X, also used by the agent. P2 Cargo.lock remediation (archive `SEC11-RSA.md`) upgraded rsa to 0.10.0 and verified JWT handling.
- **SEC-12** Compose restricts capabilities, writable mounts, and PIDs per service. PostgreSQL uses a read-only root filesystem and runs the postmaster as a non-root user with no effective capabilities. Setup reads the backup volume. A read-only tmpfs replaces the anonymous data mount inherited by the Rust image. Base and role-separated Compose drills covered startup, cgroups, native restore, compressed NetWatch history activation, and recreation after activation. Upgrade from the old Compose stack renewed anonymous volumes and preserved data, credentials, and backups on named volumes. HTTPS readiness passed with a fixture CA. Both configurations were added to CI and verified locally. See Compose isolation and updates (archive `DEPLOYMENT.md#isolasi-container-compose`) and the drill (archive `TESTING.md#isolasi-container-dan-lifecycle-compose-sec-12`).
- **Phase 2 closing verification** Chromium with a real Compose stack verified Administrator and Operator controls, read access, administrative denial, failed reauthentication before revocation, revocation of two administrator sessions, and rejected recovery code replay. The Operator session stayed active. Audit recorded the rejection and both revocations. All 18 authentication, configuration, and import tests and 40 frontend tests passed. Drills verified imported accounts without privilege expansion, native and NetWatch restore with interruptions and rollback, recovery of pre-rotation native backups, incorrect age key rejection, HTTPS and SSE, and synthetic marker checks in audit, logs, and PDFs. See the closing drill (archive `TESTING.md#verifikasi-penutup-fase-2`).

**Phase 2 retest at `154b444`** Both checklist items below passed locally in Compose with synthetic data. All 26 Rust tests (3 authentication, 11 domain configuration, 12 importer), 117 frontend tests, and 5 Phase 2 closing drills (archive `TESTING.md#verifikasi-penutup-fase-2`) passed. Application and importer databases were separate. SQLx rejected macOS metadata in the initial copy. The repeat used a clean Git archive.

- **Preserve** Keep access rules and permission checks. Operators could read history but administrative operations returned 403. Disabled imported accounts and unknown roles received 401 at login. Both restore paths passed activation, audit, network policy, and rollback checks.
- **Optimize** The Chromium test (archive `../deploy/production/tests/phase2-browser.cjs`) initially timed out because it used a pre-APP-86 label. Using the current accessible names for the global search button and dialog fixed both roles. Incorrect reauthentication failed. Two administrator sessions were revoked, the Operator session survived, and the MFA recovery code could not be reused.
- **Extend** The guide now includes complete test commands. Rotation testing recovered a pre-rotation backup. Encryption testing rejected incorrect keys and altered archives. Synthetic secret markers were absent from the inspected audit output, Nginx, backend and PostgreSQL logs, history, incidents, WebShield evidence, and PDFs. Operational IDs remained available.

- [x] Test administrators and regular users through UI and API. Include revoked sessions, MFA recovery, denied access, imported accounts, and older backups.
- [x] Confirm existing privileges remain unchanged, administrator recovery works, and sensitive operations are logged without secrets. Inspect log and export artifacts.

### General release checklist · Phase 2

The SEC-01–SEC-14 release report (archive `OFI-PHASE2-RELEASE.md`) distinguishes retests from prior evidence for identical code and historical dependency baselines. This local verification excluded hosted CI and new scans.

- [x] Map preservation, optimization, extensions, compatibility, migration, and recovery to each ID.
- [x] Document the initial state, changes, intended results, and regression tests using synthetic data.
- [x] Verify Rust checks, frontend lint, tests and build, and separate application and importer databases.
- [x] Verify fresh installation and a Compose upgrade from schema 15 to 66 using existing volumes, including history, settings, users, and the WebShield API.
- [x] Test native, NetWatch, and pre-rotation restore, including rejection of incorrect keys and modified archives. No private fixture was available.
- [x] Document how to disable changes and test rolling three volumes back to the pre-Phase 2 version at schema 15.
- [x] Record before-and-after metrics, evidence limitations, and SEC-11 follow-up without disclosing secrets.

<a id="fase-3"></a>


## Phase 3 — Domain monitoring accuracy

Use Phase 1 metrics and Phase 2 policies. Implement profiles and overrides before validation. Define the observation format and persist profile revisions before adding endpoints, diagnostics, and change history.

Start with [domains](../backend/src/domains.rs), [network checks](../backend/src/network.rs), and [configuration](../backend/src/configuration.rs).

### Phase 3 · P1

- [x] **APP-01** Define accepted HTTP status codes per domain or endpoint and show the actual code on mismatch.
- [x] **APP-02** Check required response keywords with size limits and explicit truncation handling.
- [x] **APP-03** Detect forbidden keywords without logging page content.
- [x] **APP-04** Match HTML page titles after whitespace and encoding normalization.
- [x] **APP-05** Validate the final redirect destination, record a sanitized chain, and limit redirects.
- [x] **APP-08** Configure per-domain intervals, timeouts, latency limits, SSL expiry thresholds, and confirmation counts.
- [x] **APP-09** Provide Standard, Critical, API, Slow Response, Low Priority, and Custom profiles. Display effective values after overrides.
- [x] **APP-10** Distinguish Healthy, Degraded, Unstable, Down, Application Error, Maintenance, Unknown, and Stale. Keep SSL and security indicators separate.
- [x] **APP-11** Record DNS, TCP, TLS, time to first byte, download, and total duration. Mark unmeasured stages explicitly instead of assigning zero.
- [x] **APP-12** Provide Quick Diagnostics for registered domains with the same policy, timeout, and validation rules. Keep manual results separate from routine SLA calculations.
- [x] **APP-13** Add searchable, editable, filterable domain tags.
- [x] **APP-14** Group domains by category or environment such as production, staging, or internal.
- [x] **APP-15** Define criticality levels for check priority and default severity.
- [x] **APP-16** Support bulk configuration edits with preview, validation, and per-domain outcomes.
- [x] **APP-17** Apply profiles in bulk with an option to retain overrides and a summary of the impact.
- [x] **APP-20** Record configuration revisions, actors, and safe value differences.
- [x] **APP-49** Compare relevant DNS record sets independently of answer order and normal rotation.
- [x] **APP-50** Retain resolved IP sets with observation times and previous values.
- [x] **APP-51** Detect changes to certificate identity, issuer, and validity. Show them in the SSL inventory.
- [x] **APP-52** Record SSL renewals and update expiration reminders.
- [x] **APP-53** Detect changes to normalized, sanitized redirect destinations.
- [x] **APP-58** Display a domain change timeline with previous and new values, timestamps, and importance.
- [x] **APP-95** Add explicit domain paths such as /login and /api/health. Limit count and load, report per-path results, and define their contribution to domain status.

### Phase 3 · P2

- [x] **APP-06** Set minimum and maximum response sizes. Distinguish actual size from truncated measurements.
- [x] **APP-07** Validate content types and JSON field values. Distinguish malformed JSON, missing fields, and mismatches.
- [x] **APP-18** Copy configuration between domains without transferring identity, secrets, or history.
- [x] **APP-19** Store domain notes with the last editor and edit time.
- [x] **APP-21** Archive domains without deleting history. Test reactivation and separation of observation periods.
- [x] **APP-54** Detect title changes while excluding dynamic sections.
- [x] **APP-55** Flag significant response size changes against a baseline and skip incomplete samples.
- [x] **APP-56** Monitor selected stable content elements without archiving entire pages.
- [x] **APP-57** Record changes to an approved list of HTTP headers, including relevant security indicators.

### Phase 3 verification

- **APP-01** Administrators set HTTP codes in Domain Metadata or through `PUT /monitor/domains/{domain}` using `accepted_http_status_codes`. The list accepts codes 100–599, sorts them, and removes duplicates. A `null` value or empty UI field retains the original policy. Checks evaluate the final response after permitted redirects and preserve its actual code. Cards flag mismatches and Details shows the list applied to the observation. A TLS fixture verified HTTP 404 with the default policy and with lists accepting and rejecting 404. Four TimescaleDB integration tests passed, covering migrations, input validation, generation changes, and resets. All 86 backend tests, 40 frontend tests, and the frontend build passed.
- **APP-02** Administrators set one literal UTF-8 keyword per domain in Domain Metadata or through `required_http_keyword`. Matching is case-sensitive with a 256-byte limit. A `null` or empty value disables validation. The final response is limited to 1 MiB both before and after decompression. The search reads blocks and retains only the suffix that could continue a match in the next block. Details records `matched`, `missing`, or `incomplete` without storing response content. Even an early match returns `incomplete` if the response ends prematurely. A healthy result requires an accepted status and a match in a complete response. Fixtures covered HTTP 200 with incorrect content, a keyword across blocks, interrupted responses, and gzip exceeding the decompression limit. All 87 backend, 4 TimescaleDB integration, and 40 frontend tests and the frontend build passed. A restore cache integration test deadlocked during schema cleanup and passed on a fresh database.
- **APP-03** Administrators set one forbidden UTF-8 literal per domain using Domain Metadata or `forbidden_http_keyword`. Matching is case-sensitive, limited to 256 bytes, and disabled by `null` or an empty field. Validation shares the APP-02 reader and 1 MiB limit. A match produces `detected`. A complete response without a match produces `clear`. An interrupted read that cannot prove absence produces `incomplete`. Health requires `clear` and all other checks passing. Monitoring logs exclude page content and observations store only the outcome. Fixtures covered cross-block matches, combined required and forbidden keywords, truncation, decompression limits, and absence of fixture text in serialized observations. All 88 backend, 4 TimescaleDB integration, and 40 frontend tests and the frontend build passed. API tests covered validation, persistence, generation changes, and disabling the rule.
- **APP-04** Administrators configure the expected HTML title in Domain Metadata or through `expected_http_title`. The input limit is 512 bytes. A `null` or empty value disables validation. The check reads `<title>` from the final document head. Encoding precedence is BOM, HTTP charset, then meta declaration. With no recognized declaration, the reader tries valid UTF-8, then Windows-1252. The parser decodes HTML entities, trims and collapses whitespace, and normalizes to Unicode NFC before case-sensitive comparison. The reader shares the APP-02 and APP-03 limit of 1 MiB. Only domains with title rules temporarily buffer the complete response. Partial responses produce `incomplete`. Details records the match outcome without copying the actual title or page into the observation. Fixtures covered UTF-8, UTF-16 with BOM, Windows-1252, HTML entities, mismatched titles, non-HTML types, and truncation. All 91 backend, 4 TimescaleDB integration, and 40 frontend tests and the frontend build passed.
- **APP-05** Administrators set the expected final URL via Domain Metadata or `expected_http_final_url`. Configuration accepts HTTP or HTTPS URLs up to 2048 bytes without credentials, queries, or fragments. A `null` or empty field disables validation. Checks compare scheme, canonical host, effective port, and parsed path, ignoring actual queries. A mismatch lowers health while retaining the actual HTTP code. The recorded chain contains the origins of followed redirects. The final origin appears separately. Observations exclude paths, queries, fragments, and credentials from the chain. Each attempt permits three redirects, subject to destination policy, downgrade protection, and loop detection. Fixtures verified matches, mismatches, sanitized cross-host chains, and no network request for a fourth redirect. All 92 backend, 4 TimescaleDB integration, and 40 frontend tests and the build passed.
- **APP-08** Domain Metadata and the API support `scan_interval_override` (60–86,400 seconds), `check_timeout_override` (1–20 seconds), `latency_threshold_ms` (1–20,000 ms), `ssl_warn_days_override` and `ssl_critical_days_override` (0–36,500 days), and `failure_confirmations_override` (1–10,000 consecutive failures). Empty or `null` values inherit defaults. The domain timeout limits scheduled and manual network budgets while respecting shorter manual limits. Latency thresholds use existing alert rules without changing HTTP status or SLA. SSL thresholds apply to scheduled and manual digests. For partial overrides, inherited values adjust so the critical threshold never exceeds warning. Confirmation counts control incident opening, with existing recovery behavior preserved. TimescaleDB verification covered four domain configuration tests, four alert tests, three scheduler pipeline regressions, and one test each for scheduled and manual SSL digests. Fixtures verified a 120-second interval, 7-second scheduled budget, shorter 2-second manual request, 250 ms latency alert, incident opening after three consecutive failures, and changes in digest eligibility and severity from SSL overrides. All 92 backend tests, 40 frontend tests, and the production frontend build passed.
- **APP-09** Domain Metadata stores `monitoring_profile` and displays `effective_monitoring` after saving overrides. Legacy domains use Standard and inherit previous policy. Custom inherits defaults for empty fields. Switching profiles preserves APP-08 overrides. Shorter manual timeouts still apply. An empty latency threshold enables adaptive detection. Effective critical SSL thresholds cannot exceed warning levels.

  | Profile | Interval (seconds) | Timeout (seconds) | Latency (ms) | SSL warning / critical (days) | Failure confirmations |
  |---|---:|---:|---:|---:|---:|
  | Standard | Default | 20 | Adaptive | Default | Default |
  | Critical | 60 | 5 | 500 | 45 / 14 | 1 |
  | API | 60 | 5 | 800 | 30 / 7 | 2 |
  | Slow Response | 120 | 20 | 3,000 | 30 / 7 | 3 |
  | Low Priority | 300 | 10 | 2,000 | 14 / 3 | 3 |
  | Custom | Default | 20 | Adaptive | Default | Default |

  Verification covered all six profiles, override precedence, effective API values, application of the API profile to the monitoring pipeline, scheduling, and scheduled and manual SSL digests. All 92 backend unit tests, 9 TimescaleDB integration tests, 40 frontend tests, and the production frontend build passed.

- **APP-10** Cards and Details separate domain health from operational check status and uptime. **Maintenance** means an operator paused monitoring. **Stale** indicates an old observation. **Unknown** means missing or unreliable observations or failed refresh. For fresh active observations, **Unstable** reflects flapping in the current generation. **Application Error** indicates a response or validation failure, **Down** a failure preventing checks, and **Degraded** excessive or anomalous latency or a partially verifiable response. Good observations display **Healthy**. SSL remains separate. Details retrieves the latest security scan through the existing API, including partial and never-scanned states. Classification uses the same monitoring observations and preserves uptime and SLA calculations. Frontend fixtures verified all eight states and independent indicators. All 93 backend unit tests, three TimescaleDB pipeline regressions, 42 frontend tests, and the production frontend build passed.
- **APP-11** Observations store DNS, TCP, TLS, TTFB, download, and total milliseconds under `evidence.timings_ms`. DNS measures resolver calls, TCP measures connection, and TLS measures the HTTPS handshake. TTFB runs from the start of request transmission to the first response byte. Download covers body reads until completion or interruption. Measured HTTP stages accumulate across redirects, retries, and fallback. Total time includes waits and separate SSL diagnostics when run. Skipped or unmeasured stages are `null`. Details shows **Not measured** for those values and for older observations without stage timings. Legacy latency and total fields remain available. Fixtures verified skipped DNS for IP addresses, empty bodies, TLS failure, and history persistence. All 94 backend unit tests, three TimescaleDB pipeline regressions, 42 frontend tests, and the production frontend build passed.
- **APP-12** Administrators can run **Quick Diagnostics** from Details for active, monitored, registered domains. `POST /monitor/diagnostics/{domain}` accepts an idempotency key. Retrieve the result at `GET /jobs/{id}`. Diagnostics share the routine queue, concurrency limits, leases, network policy, effective timeout, HTTP and content validation, and timings. The job holds results for a dedicated panel. Routine history, latest results, schedules, alerts, incidents, and SLA continue to use monitoring observations. **Recheck** retains the existing manual behavior. Fixtures rejected unregistered domains and verified profile timeout, accepted status, latency threshold, timings, and unchanged routine data. All 94 backend unit tests, three TimescaleDB regressions, 43 frontend tests, and the production frontend build passed.
- **APP-13** Tags use existing comma-separated domain metadata, including the operational tag `monitor-critical`. Administrators manage tags in Domain Metadata. Domain Management supports substring search and multi-select whole-tag filters. Tag selections use OR and combine with other filters. The dashboard uses the same tags and retains environment categories for untagged domains. Tag identity ignores case, normalizes Unicode, and displays the first spelling. The existing API preserves domain generation and schedule revision on tag changes. Four TimescaleDB integration tests passed, including saving, reading, and clearing tags. All 45 frontend tests and the production build passed, covering case, Unicode, duplicates, and a tag named All.
- **APP-14** Domain Metadata offers Production, Staging, Internal, and Development environments and uses the existing `service_type` field for service categories. Empty environments stay unassigned. The dashboard can group by environment or category after status and tag filtering. Flat view remains the default. Domain Management supports searching and filtering both dimensions. The API and importer accept Internal without changing visibility, tags, generation, or schedule revision. Four TimescaleDB integration tests, 11 database-free importer tests, 47 frontend tests, and the production build passed. Fixtures covered ungrouped domains, categories spanning environments, and saving and clearing environments.
- **APP-15** Domain Metadata offers Critical, High, Normal, Low, or Default. Explicit settings take precedence over the legacy `monitor-critical` tag. The scheduler adjusts ordering for due domains by +5, +3, 0, and −3 seconds of priority respectively. Future due times, intervals, and FIFO order for queued jobs are unchanged. Without explicit settings, `monitor-critical` retains a 5-second bonus and all domains retain `critical` incident severity. Explicit choices assign `critical`, `high`, `medium`, or `low` to new incidents and offline alerts. Recovery, SSL, and latency alerts follow their own policies. Opening severity is stored and available through the API. Criticality changes preserve generation and schedule revision. Fixtures verified priority limits against longer waits, Critical without a tag, Low overriding the tag, High incident and offline alert severity, and informational recovery. All 94 backend unit tests, 12 TimescaleDB integration tests, 47 frontend tests, and the production build passed. A metadata cache restore test deadlocked during schema cleanup and passed on a fresh fixture.
- **APP-16** Administrators select up to 50 domains and fields in Domain Management. `POST /monitor/domains/bulk/preview` returns before-and-after metadata without writing. Single-edit validation applies, including SSL threshold relationships after merging changes into each domain. `POST /monitor/domains/bulk/apply` accepts eligible domains with preview versions bound to domain identity, row revision, instance, and change content. Intervening edits cause conflicts for affected domains. Each domain uses the single-edit transaction, audit, lifecycle, and scheduler reconciliation path. One failure leaves other successful changes intact. Fixtures covered read-only previews, denied regular users, domain-specific SSL validation, unchanged and missing domains, differing patches, metadata conflicts, and partial success with audit and lifecycle records. All 94 backend unit tests, 5 TimescaleDB integration tests, 48 frontend tests, and the production build passed.
- **APP-17** Administrators can apply one profile to up to 50 selected domains. Interval, timeout, latency, SSL, and confirmation overrides remain by default. Explicitly clearing them preserves tags, criticality, and application validation rules. Preview shows configuration and effective value changes per domain, counts of ready, unchanged, and failed domains, and overrides retained or cleared. Profile previews also bind the global configuration revision so changed defaults invalidate old previews. Application uses APP-16 transactions, audits, and lifecycle per domain. Fixtures covered keeping and clearing overrides, effective values before and after saving, and rejection after a global revision change. All 94 backend unit tests, 11 TimescaleDB integration tests, 48 frontend tests, and the production build passed.
- **APP-20** Global configuration audits record previous and new revisions, actor, time, and safe field changes. Single edits, bulk edits, and bulk profiles capture per-domain metadata revisions and the global revision at save time. Unchanged values do not increment metadata revision. Existing transactional audit preserves generation and schedule revision behavior. Before-and-after values are visible for numbers, booleans, enums, and allowed status codes. Free text, contacts, keywords, URLs, network rules, and secrets record change only. Administrators open **Configuration history** from Settings or Domain Metadata or use `GET /config/revisions` with optional domain filtering and cursor pagination. Fixtures verified actors, revision order, safe values, hidden changes, no-op edits, pagination, and denied regular users. Synthetic secrets, network values, contacts, keywords, and URL paths were absent from stored audits and history responses. All 94 backend unit tests, 7 TimescaleDB integration tests, 49 frontend tests, and the production build passed.
- **APP-49** Compare A and AAAA sets separately using the initial policy-approved hostname resolution. Ordering, duplicates, and IPv4-mapped representations do not affect results. Shared addresses indicate rotation. A disjoint set requires two consecutive identical valid DNS observations for confirmation. DNS failures, literal IPs, and Quick Diagnostics leave the baseline unchanged. Details shows status and address counts by record type. Baselines and candidates are internal per-generation state. Result history stores status and counts. The same resolver supplies data without additional queries. All 96 backend unit tests, 8 TimescaleDB integration tests, 49 frontend tests, and the production build passed.
- **APP-50** Internal DNS history records the first canonical IP set and each subsequent change per generation. Entries hold observation time, current addresses, and previous addresses when available. Rotations with different sets are recorded while retaining APP-49 classification. Ordering, duplicates, resolution failures, and Quick Diagnostics add no entries. Routine check transactions write history. Fixtures verified prior values, observation times, deduplication, and separation from monitoring results. All 96 backend unit tests and 8 TimescaleDB integration tests passed.
- **APP-51** The SSL inventory in Domain Management displays the last change type and time for TLS port 443. Routine checks compare the leaf certificate SHA-256 fingerprint, stated issuer identity, and validity bounds to the second. The first verified certificate in each domain generation establishes the baseline. Failed verification, alternate ports, and Quick Diagnostics leave it unchanged. Unchanged checks preserve the last change time. Detection reuses the existing handshake. Fixtures verified identity and issuer replacement, same-day validity changes, and propagation to the inventory summary API. All 96 backend unit tests, 9 TimescaleDB integration tests, 49 frontend tests, and the production build passed.
- **APP-52** Internal history records renewal when a verified TLS 443 certificate changes fingerprint, starts no earlier, and expires later. Entries include observation time and old and new fingerprints and validity periods. The check transaction deduplicates certificates within each generation. Scheduled and manual digests use the latest verified expiration while supporting legacy results. After renewal, queued reminders are reassessed at delivery. Content and severity update if thresholds still apply. Otherwise the reminder is cancelled. Daily schedules, domain thresholds, and delivered notifications remain intact. All 96 backend unit tests, 14 TimescaleDB integration tests, 49 frontend tests, and the production build passed.
- **APP-53** Compare final destinations across routine checks in each generation using scheme, canonical host, effective port, and normalized path. Equivalent unreserved character encodings cause no change. Queries are ignored and only a path fingerprint enters the internal baseline. APP-05 chain, redirect limit, credential, and fragment rules still apply. Incomplete chains and Quick Diagnostics leave the baseline unchanged. Details shows last change time and type, old and new origins, and a path change indicator. Fixtures covered encoding variations, cross-origin and same-origin changes, adding and removing redirects, and absence of path fingerprints from result history. All 97 backend unit tests, 10 TimescaleDB integration tests, 49 frontend tests, and the production build passed.
- **APP-58** Domain Details shows DNS set, redirect destination, certificate, renewal, and configuration revision changes. Entries include Western Indonesian Time (WIB), importance, and available before-and-after values. Redirect origin or issuer changes and shortened certificate validity rank high. Renewals are informational. Other changes rank medium. Paths and protected configuration values remain hidden. Only administrators see configuration revisions. Older certificate records without previous values leave them blank. The API uses existing history with cursor pagination and deterministic ordering for equal timestamps. Fixtures covered deduplication, permissions, redaction, old and new values, and cross-source pagination. All 97 backend unit tests, 17 TimescaleDB integration tests, 49 frontend tests, and the production build passed.
- **APP-95** Domain Metadata accepts up to three unique required or optional paths per domain. Checks use the registered domain and network policy, including authorized HTTP fallback for the main probe. Paths run sequentially after the main check, sharing connection limits and the remaining deadline with a one-second cap per path. Each receives one GET. HTTP 2xx passes. Checks stop at headers without following redirects. Results include actual HTTP code, duration, and failure or skip reason. A failed required endpoint yields Application Error when the main application is reachable. Optional or untested endpoints leave domain status unchanged. The main HTTP code and latency remain visible. Domain Details and Quick Diagnostics show path results. Local fixtures covered request limits, path validation, mandatory and optional results, and scheduled and manual checks. All 98 backend unit tests, 17 TimescaleDB integration tests, 49 frontend tests, and the production build passed.

  APP-95 retest after APP-94. [Endpoint results](../frontend/src/components/EndpointResults.jsx) are shared by Details, Quick Diagnostics, and the dashboard Diagnostics action without extra requests. Chrome with a simulated API at widths of 360, 390, 1,150, and 1,200 pixels verified permissions, required and optional results, skipped status, HTTP, zero durations, JSON validation, and failure reasons. All 107 frontend tests and 3 backend tests filtered by `endpoint_` passed, including request limits and required endpoint contributions. The isolated TimescaleDB scheduler integration test with wildcard TLS was skipped on this rerun. ESLint for affected files, the Impeccable detector, and production build passed with a Vite bundle size warning.

- **APP-07** Domain Metadata enables JSON field validation for API endpoints using JSON Pointer and an expected scalar. Checks accept `application/json` and `application/*+json`, request uncompressed responses, and read up to 64 KiB plus one byte to detect overflow. Timeouts, network policy, and required or optional contributions follow APP-95. Details and Quick Diagnostics show actual HTTP codes and distinguish content type, unsupported compression, invalid or incomplete JSON, oversize responses, missing fields, and mismatches. Neither response bodies nor actual field values are stored. Fixtures verified configuration, required and optional status separation, TLS validation, persistence, and diagnostics. All 99 backend unit tests, 10 TimescaleDB integration tests, 49 frontend tests, and the production build passed.
- **APP-06** Domain Metadata provides optional inclusive minimum and maximum sizes for the final decoded response body, configurable from 0 bytes to 1 MiB. Checks reuse existing streams and read limits. Actual size is recorded only after completion. For truncated responses, the result records bytes read and flags a maximum violation only when the count already exceeds the limit. Complete out-of-range responses yield Application Error while preserving the HTTP code. Details and Quick Diagnostics distinguish actual size, bytes read, and legacy history of unknown completeness. Fixtures verified empty, exact-boundary, out-of-range, and truncated responses and configuration persistence. All 100 backend unit tests, 17 TimescaleDB integration tests, 49 frontend tests, and the production build passed.
- **APP-18** Administrators select up to 50 destinations in Domain Management and choose a source through **Copy configuration**. Preview reads an explicit list of fields covering profile, interval, timeout, latency, SSL and confirmation overrides, HTTP policy and codes, response size limits, and criticality. Each domain retains its identity, ownership, active and public state, HTTP fallback, endpoints, content rules, secrets, and history. Blank source values clear corresponding overrides. Application uses previewed source values and verifies each destination version and patch. Later edits conflict only for the affected destination. Validation, auditing, and scheduler reconciliation reuse bulk editing. Fixtures covered permissions, read-only previews, altered patch rejection, partial success, and identity and history integrity. All 100 backend unit tests, 8 TimescaleDB integration tests, 50 frontend tests, and the production build passed.
- **APP-19** Domain Metadata offers a plain-text operations note of up to 4,000 bytes separate from the description. Authenticated users can read it. Administrators can edit or clear it in the single-domain editor. The same transaction stores the time and authenticated username. The UI displays WIB time even after clearing the note. No-op saves and edits to other fields retain the last editor. Audits record the changed field with its value redacted. Configuration copying and scheduling remain unchanged. Fixtures covered read and write permissions, rejection of client-supplied editor identities, byte limits, two administrators, no-op edits, deletion, and auditing. All 100 backend unit tests, 9 TimescaleDB integration tests, 50 frontend tests, and the production build passed.
- **APP-21** Administrators can archive domains and reactivate them from the paginated Domain Archive in Domain Management. Archiving stops scheduling while preserving identity, configuration, and history. Reactivation reuses the identity, marks old results stale until a new observation arrives, and starts a new generation at observation sequence one. The history API includes recorded generations. Fixtures verified unchanged archived history, cancellation of old-generation work, exclusion of archived periods from SLA, resumed schedules, and separation of new results from old observations. All 100 backend unit tests, 12 TimescaleDB integration tests, 50 frontend tests, and the production build passed.
- **APP-54** Administrators enable title tracking in Domain Metadata with up to three exclusion regexes. Detection uses the complete final HTML title after APP-04 decoding and normalization. It ignores matching portions when comparing changes. Exact title validation and health scoring remain unchanged. The internal per-generation baseline stores only a stable title fingerprint. Details shows comparison results and the last change time without persisting raw titles in history. Truncated responses, missing titles, and Quick Diagnostics preserve the baseline. Fixtures covered dynamic and stable changes, configuration, truncation, exact validation, and history API access. All 102 backend unit tests, 20 TimescaleDB integration tests, 50 frontend tests, and the production build passed.
- **APP-55** Routine checks compare decoded body size with the median of up to seven preceding complete 2xx responses in the same generation. Comparison begins after three samples. Flag increases or decreases of at least 50% of the median and at least 128 bytes. The rolling baseline adapts to sustained changes. Truncated responses, missing actual sizes, non-2xx results, and Quick Diagnostics neither update the baseline nor produce flags. Details shows median and difference. Check History marks significant changes without affecting health or SLA. Fixtures covered thresholds, generation boundaries, excluded samples, history, and isolation of diagnostics. All 104 backend unit tests, 12 TimescaleDB integration tests, 50 frontend tests, and the production build passed.
- **APP-56** Domain Metadata supports up to three simple tag, ID, or class selectors. Title and element checks share one parse of the final HTML. Each selector must match exactly one element, with up to 4 KiB of text per element. Whitespace and Unicode are normalized before fingerprinting. Raw pages and text are discarded. Baselines are specific to selector and generation. Missing, ambiguous, empty, oversized, and incomplete states remain distinct and preserve the baseline. Quick Diagnostics reports extraction without changing the routine baseline. Details shows results and last change time per element without changing health. Fixtures verified selection, normalization, limits, truncated response exclusion, independent comparison, and history API behavior. All 106 backend unit tests, 22 TimescaleDB integration tests, 50 frontend tests, and the production build passed.
- **APP-57** Compare nine final response headers using internal fingerprints per generation. The list covers Content-Type, HSTS, CSP, X-Frame-Options, X-Content-Type-Options, Referrer-Policy, Permissions-Policy, Cross-Origin-Opener-Policy, and Cross-Origin-Resource-Policy. Exclude cookies, authorization, Location, and other headers. Ignore nonce rotation and CSP reporting destination changes. Unreadable headers, values over 4 KiB per name, Quick Diagnostics, and incomplete redirect chains preserve the baseline. Details and the change timeline record additions, removals, and modifications with observation times and safe values such as HSTS max-age. Raw CSP and free-text header values are excluded. Fixtures verified the allowlist, nonce rotation, additions, removals, changes, and timeline deduplication. All 108 backend unit tests, 14 TimescaleDB integration tests, 50 frontend tests, and the production build passed.

- [x] Exercise HTTP 200 with incorrect content, redirects, failed TLS, timeouts, invalid JSON, DNS rotation, and an additional endpoint failing while the main page is healthy.
- [x] Confirm legacy domains still work with defaults. Trace status, reason, and duration. Repeat capacity tests with multiple endpoints per domain before increasing limits.

**Regression verification.** Fixtures covered HTTP 200 with incorrect content, redirects, TLS failure, timeout, malformed JSON, DNS rotation, and mandatory endpoint failure despite an accepted main response. Scheduler, diagnostic, archival, scheduled and manual SSL digest regressions passed. A domain created at migration 0002 retained identity, tags, and old observations after full migration. The next check used Standard and default HTTP policy. Results retained actual HTTP status and duration. Negative fixtures verified failure reasons. All 108 backend unit tests, 28 TimescaleDB integration tests, 50 frontend tests, and the production build passed.

**Local capacity test.** Both scenarios used 30-second windows, 8 scheduler slots, 100 domains with 3 endpoints each, and 1 legacy domain without endpoints. Worker and TimescaleDB containers each had 2 vCPUs. The debug fixture used loopback TCP and TLS. Observation and endpoint totals include repeated checks completed within the window.

| Fixture response delay | Domains observed | Observations | Endpoints passed | Timeouts | P95 probe duration | Peak observed active jobs |
|---|---:|---:|---:|---:|---:|---:|
| 10 ms | 101/101 | 141 | 417 | 0 | 90.9 ms | 7 |
| 150 ms | 101/101 | 142 | 423 | 0 | 1,020.2 ms | 8 |

Repeat with filter `scheduler_phase3_endpoint_capacity_and_legacy_upgrade`, TLS certificates, and a disposable database as in baseline BE-01 (archive `OFI-BE-01-BASELINE.md`). The production limit remains three endpoints per domain. These results apply to the tested local workload.

**Phase 3 retest** used application revision `154b444` with additional assertions. The procedure (archive `TESTING.md#verifikasi-penutup-fase-3`) used Rust 1.100.0, TimescaleDB 2.17.2 on PostgreSQL 16, loopback TLS, and disposable databases. All 118 library tests, 2 API boundary tests, and 24 database tests including capacity passed. Rust formatting, 117 frontend tests, and production build passed. The warning about chunks larger than 500 kB remained.

- **Preserve** The migration 0002 domain retained its ID, tags, HTTP 404 history, and Standard profile with `legacy_lt500` policy. A new observation recorded HTTP 200 and duration. Scheduler, diagnostics, archive, and SSL digest regressions passed.
- **Optimize** Separate unique domains from repeated checks. At 10 ms, 141 observations had endpoints and one had none. At 150 ms, 138 had endpoints and two had none. Both profiles used eight slots for 30 seconds with two vCPUs per container.
- **Extend** Fixtures covered HTTP 200 with a missing keyword, redirect loops, invalid TLS, exceeded deadlines, malformed JSON, and DNS rotation. With HTTP 200 on the main page, an endpoint JSON mismatch took the domain offline only for required endpoints. New assertions checked duration and failure state. Integration tests confirmed identical `JSON_CONTENT_TYPE` details on an optional endpoint in initial results, history, and after reload.

| Delay | Unique domains | Observations | Endpoints passed | Timeouts | P95 probe | Peak active jobs |
|---|---:|---:|---:|---:|---:|---:|
| 10 ms | 101/101 | 142 | 423 | 0 | 89.5 ms | 6 |
| 150 ms | 101/101 | 140 | 414 | 0 | 1,070.8 ms | 8 |

At 150 ms, P95 increased by 50.6 ms over the initial measurement. One local repeat is insufficient to establish the cause. The limit remains three endpoints per domain.

### General release checklist · Phase 3

The release report for 32 Phase 3 IDs (archive `OFI-PHASE3-RELEASE.md`) distinguishes local repeats, fresh installation evidence with identical production code, and earlier per-ID notes.

- [x] Map preservation, optimization, extensions, rationale, compatibility, and evidence to each ID.
- [x] Record initial state, changes, expected results, and regressions with synthetic data.
- [x] Verify Rust, frontend lint, tests and build, and 18 release-selected tests across two separate disposable databases.
- [x] Verify fresh installation and Compose upgrade from schema 17 to 66 with existing volumes, including profiles, history, settings, users, and the WebShield API.
- [x] Test native and NetWatch restore, interruption, activation, new observations, and rollback. No private fixture was available.
- [x] Document disabling rules and test rolling three volumes back to schema 17.
- [x] Record initial and repeated metrics, limitations, and P95 follow-up without sensitive data.

<a id="fase-4"></a>


## Phase 4 — Incidents and notifications

Use Phase 3 observations. Implement confirmation and evidence before timelines, grouping, and delivery. The Open → Acknowledged (optional) → Recovered → Closed flow permits recovery without operator intervention. RCA and notes remain optional.

Start with [incidents](../backend/src/incidents.rs), [alert rules](../backend/src/alerts.rs), and [delivery](../backend/src/alert_delivery.rs).

### Phase 4 · P1

- [x] **APP-24** Create one incident when a failure is confirmed. Store first failure and confirmation times.
- [x] **APP-25** Recover incidents automatically after confirmed success even without operator acknowledgement.
- [x] **APP-26** Add optional acknowledgement with user identity and time. Prevent duplicate changes when two operators act concurrently.
- [x] **APP-27** Combine observations, confirmation, alerts, operator actions, and recovery in chronological order.
- [x] **APP-28** Store investigation notes with timestamps and authors.
- [x] **APP-29** Provide optional RCA fields distinguishing preliminary hypotheses from verified causes.
- [x] **APP-31** Derive severity from criticality and failure type. Record severity changes.
- [x] **APP-32** Filter incident history by domain, time, status, severity, and failure type.
- [x] **APP-36** Confirm consecutive failures according to the profile while retaining all raw observations.
- [x] **APP-37** Confirm consecutive successful checks for recovery. Test counter behavior when another check fails.
- [x] **APP-38** Detect flapping from transitions within a time window and retain Unstable until conditions stabilize.
- [x] **APP-39** Deduplicate notifications by event and transition, including after retries and restarts.
- [x] **APP-40** Apply cooldowns by domain and alert type while allowing important recovery notices.
- [x] **APP-41** Send periodic reminders during prolonged outages and stop after recovery.
- [x] **APP-42** Correlate timing, error type, HTTP status, observed IP, and category. Present matching signals as indications.
- [x] **APP-43** Group correlated outage notifications with a domain list and links to each incident.
- [x] **APP-44** Provide a notification center with per-user read status and filters for severity, domain, time, and outage status.
- [x] **APP-45** Show delivery history by channel, attempt count, time, status, and safe failure reasons.
- [x] **APP-48** Schedule maintenance by domain or group, including recurrence, reasons, muting, SLA options, automatic end, and a post-maintenance summary.
- [x] **APP-99** Save first failure evidence for confirmed incidents. Include time, status, IP, duration, TLS, redirects, size, safe headers, validation, errors, and configuration revision. Restrict access and retention. Exclude cookies, tokens, and full responses.

### Phase 4 · P2

- [x] **APP-30** Record corrective actions and outcomes without an approval process.
- [x] **APP-33** Mark recurring outages by domain, failure type, and time window. Link related events.
- [x] **APP-46** Schedule daily Telegram summaries covering domains, incidents, SSL, and AppMon health.
- [x] **APP-47** Add weekly and monthly summaries with explicit time zones and periods.
- [x] **APP-69** Add deployment, rollback, or configuration markers to the timeline with version, time, user, and notes.

### Initial Phase 4 implementation results

- **Preserve** Check history retains every routine observation. Effective confirmation thresholds come from overrides, profiles, or global configuration. Incident duration still starts at confirmation.
- **Optimize** APP-24 and APP-36 record first failure and confirmation separately. Success resets an unconfirmed failure sequence. Confirmation and history persistence share a transaction. The incident list shows both times in WIB. The API profile fixture verified confirmation on the second failure, reset after success, one incident during continued failures, and persistence of every observation.
- **Extend** APP-99 retains selected evidence from the first failed observation for 30 days after recording. Administrators retrieve it via `GET /incidents/{incident_id}/evidence`. Redirects are stored as origins and headers use safe representations. Cookies, tokens, and full response bodies are excluded. Fixtures verified administrator access, availability after recovery, denial after expiry, and expired data removal. Older incidents without snapshots remain listed.

**APP-25** With the default recovery threshold, the first persisted successful routine check recovers an open incident without operator action, even when alert state lags. Quick Diagnostics does not participate. Recovery time and observation reference are recorded once. Fixtures verified API timestamps and duration, continued access to initial evidence, and one recovery notification despite subsequent successes.

**APP-37** Administrators set the required consecutive successes in Alert Settings. The default of one preserves APP-25 behavior. Counters persist per incident and domain generation and reset to zero on routine failure. Recovery time and notification follow the threshold-reaching check. With a threshold of two, a success, failure, success, success sequence kept the incident open until the last success and sent one recovery notice.

**APP-26** Operators and Administrators can select **Acknowledge incident** on open incidents. Account identity, server time, and a single audit record share a transaction. The list shows acknowledgement in WIB even after recovery. A fixture locked the incident row until two Operator requests were waiting, then verified one success, one HTTP 409 conflict, and one audit record. Automatic recovery works with or without acknowledgement.

**APP-27** **View timeline** shows routine episode observations, confirmation, observation-linked alerts, operator acknowledgement, and recovery in chronological WIB order. `GET /incidents/{incident_id}/timeline` uses a cursor with stable ordering for equal timestamps. The timeline respects source retention. Responses include observation summaries and alert types and statuses, excluding HTTP bodies, notification payloads, and destinations. Fixtures verified cross-page ordering, Operator access, exclusion of Quick Diagnostics and subsequent episodes, and safe output.

**APP-28** Operators and Administrators can add plain-text notes up to 4,000 bytes through **View timeline**, even after recovery. Each note belongs to one incident and records the session account and database time. The timeline shows author, WIB time, and text. Audits record identity and note ID. Fixtures covered attribution, input limits, rejection without a session, incident isolation, and ordering across pages alongside recovery alerts.

**APP-29** Operators and Administrators can add, update, or clear RCA from **View timeline**, including after recovery. They explicitly choose **Initial hypothesis** or **Verified**. The panel shows the explanation, last editor, and WIB timestamp. A stale version produces a conflict to prevent overwriting saved changes. Audits record actor, revision, and status change without the RCA narrative. Fixtures covered empty RCA, moving from hypothesis to verified, attribution, revision conflicts, unchanged saves, clearing, and validation.

**APP-30** Operators and Administrators can select **Record corrective action** in **View timeline** even after recovery. Action and outcome are both required, up to 4,000 bytes each. Entries save immediately. The timeline shows author and WIB time. Audits record author identity and entry ID. Fixtures covered access, validation, attribution, incident isolation, and pagination.

**APP-31** Severity starts at the domain criticality default. DNS, connection, TLS, and forbidden content failures raise it one level. Application validation failure, required endpoint failure with an accepted main response, and rejected non-5xx statuses lower it one level. HTTP 5xx and other types retain the base. Results range from Low to Critical. Further routine failures reassess the open incident. The timeline records actual changes with old and new values, time, failure type, domain criticality, and observation reference. Opening alerts use initial severity. Change history generates no extra notifications. Fixtures verified criticality and failure type changes, deduplication, pagination, and recovery.

**APP-32** The incident list combines domain, confirmation time, status, current severity, and current disruption type. The UI uses WIB. `GET /incidents` accepts RFC 3339 `from` and `to` with an inclusive start and exclusive end. Status `open` includes all unresolved incidents. Status `acknowledged` selects acknowledged open incidents. Type `unclassified` finds older unclassified records. Rows and totals share filters and a snapshot. Fixtures verified combinations, both WIB boundaries, offset, total, and invalid filter rejection.

**APP-33** The list displays **Recurring outage** when an earlier episode shares the domain ID and opening failure type. The previous episode must have recovered by the current confirmation and must have been confirmed within the preceding 168 hours, including the lower boundary. The timeline links up to 20 recent episodes. Pre-migration incidents use their last recorded failure type. Unclassified incidents are excluded. Fixtures verified time boundaries, domain and type separation, post-opening classification changes, access, and result limits.

**APP-38** Flapping uses routine online/offline transitions within one generation. The rolling window retains transition times and excludes changes exactly as old as the window. The effective threshold is at least two transitions. Once reached, **Unstable** persists until a routine check finds the same state after a full window without change. Missing online/offline status and Quick Diagnostics add no transitions. Detection remains active when flapping notifications are disabled. Fixtures covered thresholds, boundaries, stabilization while offline, separation of diagnostics and generations, and existing notification behavior.

**APP-39** Opening and recovery notices use a unique key per incident ID and transition type. Observation-based notices use observation identity. Retries reuse event IDs. The worker writes a dispatch marker before calling the provider. A restart can resume work interrupted before the marker. When the outcome is uncertain after marking, the queue shows **Delivery unconfirmed** and blocks automatic and manual retries. Avoiding duplicates can leave some messages undelivered. Migration holds older attempts with uncertain outcomes. Fixtures covered definite rejection, observation replay, provider acceptance before a crash, restart before dispatch, and manual retry denial.

**APP-40** Routine cooldowns run independently per domain and alert type from the observation time of the last successfully queued alert. Defaults are 5 minutes for outages, 15 for latency, and 30 for flapping. Administrators can change each duration. Cooldowns leave incident recovery and observation writes unaffected. Recovery bypasses cooldown, including during flapping if the opening notice was queued. Mute and maintenance rules remain active. Fixtures covered time boundaries, independent domains and types, recorded incidents despite suppressed alerts, and paired recovery during flapping.

**APP-41** The reminder worker checks open incidents every 30 seconds. The first reminder defaults to 60 minutes after confirmation. Administrators can change the interval or set zero to disable scheduling. Each incident has one active queued reminder without backfilling missed intervals. Scheduling respects mute and maintenance. Recovery cancels pending or claimed reminders before dispatch begins. Manual retries for recovered incidents are rejected. Started deliveries follow APP-39 confirmation rules. Fixtures covered boundaries, concurrent schedulers, test delivery, cancellation, and timeline entries.

**APP-42** The **Potentially related incidents** panel compares domains whose first failures occurred within 15 minutes. It uses confirmation time when first failure time is missing. At least two signals must match among error type or code, HTTP status, observed IP, and service category at opening. Ranking favors more matches and closer times. Selection considers the nearest 1,000 candidates and returns up to 20. The endpoint separates match reasons from RCA. Existing evidence permissions protect IPs and snapshots. Expired snapshots contribute no signals. Fixtures covered all signals, IP normalization, historical categories, candidate order, weak match rejection, time limits, and response sanitization.

**APP-43** Administrators enable grouping by setting **AppMon address for incident links** in Telegram settings. Outage alerts wait 90 seconds after observation to collect candidates. The worker combines unattempted opening alerts from distinct domains within 90 seconds that meet APP-42 criteria against the reference incident. The message lists domains and direct links to each timeline. Group composition and membership persist with the delivery claim so retries use identical content. Recovery uses a separate queue with no grouping delay. Fixtures verified sanitized links, separation of unrelated outages, membership recording, and retry stability.

**APP-44** The **Notification center** on **Incidents and alerts** stores read times per account. Users can mark notices read or unread. Filters cover severity, domain, notification time in WIB, current outage state, and read status. Groups appear once with links to each incident and are searchable by member domain. A group remains unresolved while any member is open. Notices unrelated to incidents have a separate status. The center reads safe delivery queue summaries. Fixtures verified two independent accounts, repeated marking, combined filters, boundaries, pagination, and group status after recovery.

**APP-45** **Delivery history** shows the Telegram channel, attempts, schedule, delivery time, status, and safe explanations. Attempt details display start and finish times in WIB and sent, rescheduled, failed, or unconfirmed states. New attempts persist with dispatch markers and outcomes. Historical attempts show the available aggregate count. Reasons use approved codes and history exposes operational metadata only. Fixtures verified attempts across retries, results after restart, pagination, access restrictions, and generic explanations for unknown reasons.

**APP-46** Administrators enable **Schedule daily summary at 07:00 WIB** in Telegram settings. After restart, the worker can catch up on the same WIB day. Telegram configuration and global maintenance govern queue eligibility. Messages include current HTTP conditions using effective intervals, open incidents, new and recovered counts for the previous WIB day, certificate validity against effective thresholds, and health of the database, scheduler worker, SSL digest, and check queue. One key per WIB date prevents duplicate queue entries. **Delivery history** shows status. Fixtures covered WIB boundaries, credentials, aggregate content, parallel execution, restart, and delivery to a test Telegram receiver.

**APP-47** Administrators independently enable weekly and monthly Telegram summaries. Weekly delivery occurs Monday at 07:00 WIB for the previous Monday through Sunday. Monthly delivery occurs on the 1st at 07:00 WIB for the preceding calendar month. Messages specify inclusive dates, Asia/Jakarta (UTC+07:00), and snapshot time. New and recovered counts reflect the stated period. Catch-up works during the current delivery week or month with one key per summary type and period. Fixtures covered year boundaries, leap months, the 07:00 WIB boundary, coincident schedules, restart, and test delivery.

**APP-48** Administrators schedule maintenance from **Incidents and alerts** by domain, environment, or service category. Membership is captured at creation. Each schedule has a reason, WIB times, one-time, daily, or weekly recurrence up to 52 periods, and separate options for automatic alert muting and SLA exclusion. Checks and incident recording continue. Muting ends automatically. SLA reports merge overlapping exclusions and display excluded duration. The schedule panel summarizes online, offline, and unknown results and incidents still open at the end. Fixtures verified permissions, group recurrence, mute boundaries, resumed delivery, one-time summaries, and SLA exclusion without double counting.

**APP-69** Operators and Administrators can add **Deployment**, **Rollback**, or **Configuration change** markers to the incident timeline, including after recovery. Each stores a version or revision, note, session user, event time, and server recording time. WIB event time can precede the incident and determines timeline order. If omitted, the server uses recording time. Audits retain identity, change type, and marker ID. Fixtures covered access, validation, attribution, equal-time pagination, post-recovery entries, and incident separation.

### Phase 4 verification

- [x] Replay failure and recovery, concurrent failures, flapping, retries, restart, and maintenance ending during an outage. Use a test notification receiver.
- [x] Confirm one incident per object per confirmed episode under the rules. Preserve evidence after recovery, continue observations during mute, and trace grouped notifications to every domain.

Replay used isolated PostgreSQL and a simulated receiver. Incident and maintenance fixtures verified one incident per episode, evidence after recovery, and observations during muting. Delivery fixtures verified group links for every domain, retries and restart without duplicate delivery, and renewed eligibility when maintenance ended during an open incident. All 111 backend unit tests, 44 PostgreSQL integration tests, and 63 frontend tests passed.

**Phase 4 retest** used `c8b6856` with additional test assertions. The replay procedure (archive `TESTING.md#verifikasi-penutup-fase-4`) used Rust 1.100.0, TimescaleDB 2.17.2 on PostgreSQL 16, and an isolated simulated receiver without external access. Rust formatting, 118 backend unit tests, 61 database tests (12 library and 49 cross-phase integration tests), and 117 frontend tests passed. On the first run, a legacy alert compatibility test rejected the Docker hostname before database access. All 12 library tests passed with the same binary over loopback. Host restrictions stayed active.

- **Preserve** Six observations produced one confirmed incident. Authorized users could still access HTTP 503 evidence from the third observation after recovery. Flapping, reconfirmation, and restart tests passed. Uncertain acceptance after restart produced `DELIVERY_UNCONFIRMED` with no second automatic send.
- **Optimize** Two HTTP 503 failures 10 seconds apart formed one group. HTTP 404 and a failure at second 91 remained separate. Tests compared the messages before and after retry, including both incident links, and verified one successful receipt.
- **Extend** Five observations persisted in sequence during muting and SLA exclusion. In a separate scenario, maintenance ended with one incident open. Two processes produced one summary. A delayed message received one receipt, `sent` status, and a delivery timestamp. It could not be claimed again when the queue became ready.

### General release checklist · Phase 4

The release report for 25 Phase 4 IDs (archive `OFI-PHASE4-RELEASE.md`) distinguishes local reruns, closing replay, and fresh installation evidence for identical production code.

- [x] Map preservation, optimization, extensions, rationale, compatibility, and evidence to each ID.
- [x] Document the starting state, changes, expected results, and regression tests with synthetic fixtures.
- [x] Verify Rust, frontend lint, tests and build, and 50 additional tests on two separate disposable databases.
- [x] Verify fresh installation and Compose upgrade from schema 40 to 66 using existing volumes, history, configuration, users, WebShield, incidents, and queues.
- [x] Test native and NetWatch restore, holding legacy messages, activation, new observations, and rollback. No private fixture was available.
- [x] Document disabling delivery and test three-volume recovery to schema 40. Ambiguous messages return to pending in the older release and need reconciliation before delivery.
- [x] Record metrics before and after transitions, test limits, and follow-up without sensitive artifacts.

<a id="fase-5"></a>

## Phase 5 — Analytics, SLAs, and reports

Use Phase 3 observations and the Phase 4 timeline. Define duration, rounding, coverage, and time zone rules before calculating budgets, trends, or rankings. Implement deployment markers before analyzing impact.

Start with [analytics](../backend/src/analytics.rs), [reports](../backend/src/reports.rs), and [fixtures](../backend/tests/fixtures).

### Phase 5 · P1

- [x] **APP-59** Show P50, P95, P99 latency and sample counts by domain and period.
- [x] **APP-60** Chart DNS duration and resolution failures.
- [x] **APP-61** Chart TCP connection times and failures.
- [x] **APP-62** Chart TLS handshake times and failures for HTTPS.
- [x] **APP-63** Chart TTFB using a consistent measurement start point.
- [x] **APP-71** Store domain SLA targets and effective periods to preserve past reports.
- [x] **APP-72** Calculate remaining downtime allowance and flag overruns.
- [x] **APP-75** Report coverage and missing data separately from healthy time and downtime.
- [x] **APP-76** Exclude only designated maintenance from SLAs. Merge overlaps and retain policy evidence.
- [x] **APP-77** Compare SLA periods with visible targets, coverage, and calculation rules.
- [x] **APP-80** Summarize monthly incidents by domain, severity, duration, and known cause.

### Phase 5 · P2

- [x] **APP-34** Show MTTR and MTTA boundaries and report unacknowledged incidents separately.
- [x] **APP-35** Export incident timelines and notes within user permissions.
- [x] **APP-64** Establish historical domain baselines for comparable days and hours with minimum sample requirements.
- [x] **APP-65** Detect anomalies using local statistics such as rolling median and median absolute deviation. Test false alarm rates.
- [x] **APP-66** Rank stability by downtime, incident frequency, P95, and recovery time subject to coverage requirements.
- [x] **APP-67** Show health score weights and contributions alongside current Down status.
- [x] **APP-68** Compare equal periods with absolute and percentage changes.
- [x] **APP-70** Compare latency, availability, errors, and incidents before and after deployment without inferring causation.
- [x] **APP-73** Show consumed and remaining error budget and burn rate for the SLA period.
- [x] **APP-74** Estimate breach risk from trends, time remaining, and data sufficiency.
- [x] **APP-78** Support business hours, time zones, weekends, and date exceptions.
- [x] **APP-79** Schedule PDF or Excel generation and delivery. Log failures and prevent duplicates.
- [x] **APP-81** Report application performance trends, percentiles, and significant changes.
- [x] **APP-82** Validate custom date ranges and time zones consistently across exports.
- [x] **APP-96** Show 2xx, 3xx, 4xx, 5xx, and timeout distributions across checks. Separate failures without HTTP responses.
- [x] **APP-97** Map incidents and latency by day and hour. Distinguish missing data from zero incidents.
- [x] **APP-98** Compare availability, latency, P95, incidents, MTTR, and coverage across domains over the same period.

**APP-59** **SLA & time-series** shows monthly latency percentiles and counts per domain. The 24-hour summary shows the same four metrics and the time range in WIB. Linear interpolation uses valid raw HTTP measurements with known online or offline status, including the start and excluding the end. Monthly reports honor SLA maintenance exclusions. Empty sets yield zero samples and undefined percentiles. API fixtures verify that 0, 10, 30, and 100 ms yield P50 20 ms, P95 89.5 ms, and P99 97.9 ms. They cover boundaries, imports, domain isolation, and invalid samples.

**APP-60** The DNS resolution chart and daily table follow the selected domain and month. They show mean measured duration, sample count, and HTTP resolution failures including DNS timeouts. Failed checks contribute measured durations. Separate SSL failures, policy denials, and Quick Diagnostics do not count as DNS failures. Days without evidence have blank averages and failure counts. The panel flags possible retention gaps. Asia/Jakarta days include the start and exclude the end. API fixtures cover day and month boundaries, timeouts, domain isolation, measured zero, and missing days.

**APP-61** Choose TCP connection in the network stage selector for the same domain and WIB month. Daily means include measured durations from failed checks. Connection timeouts and primary HTTP connection failures count once per observation. DNS, TLS, policy, and separate SSL probe failures are excluded. Days without evidence have blank averages and counts. API fixtures cover WIB boundaries, DNS and TCP separation, timeouts, and zero versus missing values.

**APP-62** Select TLS handshake (HTTPS) for daily means, sample counts, and failures by domain and WIB month. Timeouts and handshake verification failures count once per observation. New checks record HTTPS failures even when HTTP fallback succeeds. Older records use the available primary failure stage or code. HTTP checks without a measured handshake and separate SSL probes contribute neither samples nor failures. Local and API fixtures cover fallback, timeout deduplication, WIB boundaries, and probe isolation.

**APP-63** Select TTFB for daily means and counts by domain and WIB month. Under APP-11, timing starts when the HTTP request starts sending over a ready connection and ends at the first response byte. Each check sums measured durations across redirects, retries, and fallback. Missing historical measurements, attempts without response bytes, and empty days remain undefined. Local fixtures distinguish first byte from header completion. API fixtures verify WIB boundaries, domain isolation, and measured-only averages.

**APP-71** Administrators can set domain targets from 0.0001% to 100% with up to four decimal places in **SLA & time-series**. Saving creates a revision and audit entry effective at server time. Concurrent saves from the same revision require the second administrator to reload. Reports split time into start-inclusive, end-exclusive intervals including gaps without targets. The monthly table flags multiple intervals. Domain details show WIB ranges and detailed PDFs use the same periods. Fixtures cover permissions, precision, concurrency, historical stability, and PDF targets.

**APP-72** Sum eligible time multiplied by allowed downtime percentage across target intervals, deducting excluded maintenance and stopping at report time for the current month. Observed downtime consumes the allowance. Remaining time bottoms out at zero and excess appears separately. Partial observations give an upper bound on remaining time and a lower bound on confirmed excess. Incomplete target coverage or insufficient lifecycle history leaves the allowance undefined. The table and target panel flag overruns. Detailed PDFs share the calculation and status. Fixtures verify a 72-second allowance and 48-second excess for 120 seconds down with target changes and overlapping maintenance.

**APP-75** Observation coverage divides known time by SLA-eligible time. The domain and month panel separates healthy, down, and unknown time. Gaps follow the two-check-interval limit and exclude pauses and designated maintenance. The API returns the first 100 gaps at most, displayed in WIB. Detailed PDFs include category totals and up to five initial gaps. The total gap count remains available.

**APP-76** Only maintenance marked for SLA exclusion qualifies. Muting is independent. Clip occurrences to report boundaries and merge touching or overlapping intervals. The API and coverage panel trace each exclusion to schedule and occurrence IDs, times, creator, and policy decisions using persisted schedules, domain membership, and windows. Schedule creation audits include rule version, range, recurrence, and SLA options. Fixtures verify that mute-only time counts and two overlapping windows yield one 180-second exclusion.

**APP-77** SLA comparison uses one domain, two selected months, identical rules, and one database snapshot. It shows WIB boundaries, historical target intervals, coverage, availability, unknown time, downtime, and excluded maintenance. Availability and coverage differences subtract the comparison month from the report month in percentage points and remain blank if either value is missing. Current months stop at report time. Fixtures cover different historical targets, clipped maintenance, 100% and 75% coverage with a −25 point difference, and missing comparison data.

**APP-80** Domain analytics summarizes monthly records by severity, duration within the WIB month, and verified cause count. Details show verified RCA and retain observed triggers on the incident page. Imported durations of uncertain length and missing severity remain unknown. Overlapping records can count the same time twice. Incident PDFs include severity, clipped duration, and verified cause excerpts. Fixtures cover a 420-second incident with 120 seconds in scope, domain isolation, and verified causes in API and PDF output.

**APP-34** MTTR averages recovered incidents overlapping the month, from confirmation or imported start to recovery, clipped to WIB month boundaries. MTTA averages time to first acknowledgment for incidents confirmed that month and acknowledged before cutoff. Unacknowledged and unknown acknowledgment states appear separately and contribute no MTTA samples. Analytics shows individual states and detailed PDFs include metrics and sample counts. Fixtures verify MTTR of 115 seconds across 6 samples, MTTA of 60 seconds across 2 samples, and separation of unacknowledged and imported records.

**APP-35** Operators and administrators can download an incident PDF using the timeline snapshot and ordering for observations, alerts, acknowledgments, recovery, investigation notes, corrective actions, change markers, and labeled RCA. Exports use WIB, redact sensitive data, and skip administrator-only evidence snapshots. Oversized exports return an error to prevent silent truncation. Fixtures cover both roles, unauthenticated denial, incident and evidence isolation, long notes, and size limits.

**APP-64** Historical latency uses the same weekday and hour in WIB over the preceding eight weeks. The median requires at least 10 measured online samples across three comparable dates in one monitoring generation. Inactive monitoring and excluded maintenance are omitted. Duplicate timestamps use the last observation. The panel reports sample and day counts and insufficient data independently of rolling baselines and alert evaluation. Fixtures verify 65 ms across 12 samples on three dates and a blank result for insufficient samples.

**APP-65** Analytics and alerts use rolling median and median absolute deviation (MAD) over previous online samples in the same generation. Minimum thresholds, multiplier fallback at zero MAD, and fixed multiplier mode remain available. The panel shows evaluation counts and each anomaly’s median, MAD, and threshold. Default synthetic replay produced 52 false flags in 5,985 normal evaluations (0.87%) and 8 false sequence starts meeting the two-consecutive-anomaly rule (0.13% per evaluation). Both labeled spikes were detected. Queue regression tests cover streaks, grace, and cooldown.

**APP-66** Stability sorting ranks all domains by ascending downtime, new incidents, P95, MTTR, then domain name. Ranking requires 95% coverage, complete history, and 20 latency samples. MTTR may be empty when no incident overlaps. Unranked domains follow with reasons. Fixtures verify each ordering criterion, partial data exclusion, and ranking across API pages.

**APP-67** The monthly table separates the 0–100 score from current status. Domain details show availability (60%), coverage (25%), and P95 latency (15%) contributions. P95 scores 100 through 500 ms, then 100 × 500 ms divided by P95. Scoring requires complete history, 80% coverage, and 20 latency samples. A failed latest observation keeps **Down** visible during flapping or high monthly scores. Fixtures cover score composition, partial data rejection, Down, Stale, and Unknown.

**APP-68** Equal-duration comparison starts at each WIB month boundary and uses the shorter available duration, including ongoing months. It compares availability, coverage, downtime, P50/P95/P99, new incidents, and MTTR. Absolute differences use metric units and percentage points for ratios. Relative changes divide by the comparison value and remain blank for zero denominators or missing metrics. APP-77 full months remain available. Fixtures cover 31 versus 30 days, P95 from 100 to 200 ms, zero denominators, and empty periods.

**APP-70** Deployment markers compare equal windows on either side of deployment for one domain. Both shorten together when follow-up is limited. Samples at deployment count toward the later window. The panel shows P50/P95, availability, coverage, failed check counts and percentages among known statuses, and new incidents without attributing cause. Fixtures verify the boundary, P95 from 100 to 300 ms, missing data, and shortened windows.

**APP-73** The target panel and detailed PDF show used and remaining budget, usage percentage, burn rate, and downtime per eligible hour. Burn rate divides observed downtime by the APP-72 allowance for that period. Zero allowance leaves rate and percentage blank. Partial observations give minimum usage and rates and maximum remaining time. Missing or contradictory observations suppress usage and rates. Fixtures cover 120 seconds used against 72 allowed, zero remaining, a 1.6667× burn rate, and partial observations.

**APP-74** The panel and detailed PDF project monthly overrun risk and exhaustion time using downtime per eligible hour through month-end WIB, assuming continued activity and the latest target. Month-end budget combines historical allowance with remaining allowance after scheduled exclusions. Time estimates require complete observations for at least one hour and two checks. Observed downtime above projected budget still triggers a warning. Fixtures cover maintenance pauses, insufficient data, zero allowance, and closed periods.

**APP-78** Administrators can set a domain SLA calendar with an IANA zone and one local time range on selected weekdays including weekends. Date exceptions close a day or override hours. Missing DST boundaries advance to the next valid minute. Repeated hours use the first opening and last closing. The default is 24/7. Revisions apply from save time to preserve historical policy. Off-hours reduce SLA eligibility and budget projections. Reports separate off-hours from maintenance and deduct overlaps once. Fixtures cover DST, closures, weekend openings, date overrides, maintenance overlap, and historical reports after restoring 24/7.

**APP-79** The optional Telegram setting schedules the previous month’s SLA PDF for the 1st at 07:00 WIB using the configured destination. It defaults to off. Restart catches up on the latest due period. One monthly outbox key prevents duplicate queuing. The manual report renderer produces the stored pending attachment with limits of 100 domains and 2 MiB. Delivery history records generation and delivery failures. Potentially accepted sends remain unconfirmed without retry. Fixtures cover concurrent schedulers, PDF attachments, retry after 429, restart after ambiguous acceptance, and oversized reports.

**APP-81** Select a domain and WIB month in PDF reports under Performance. The PDF shows P50, P95, P99, counts, and daily availability and coverage using SLA lifecycle, calendar, and maintenance rules. Equal durations from the previous and report month starts highlight absolute P95 changes of at least the greater of 25 ms or 20% of baseline, availability changes of 1 percentage point, or coverage changes of 5 points. P95 needs five samples per period and availability needs 80% coverage. Reports flag insufficient data without inferring cause. PostgreSQL fixtures cover P95 from 48 to 96 ms, boundaries, empty data, permissions, and low coverage. Chromium checks download selection.

**APP-82** Domain analytics and PDF reports accept inclusive Asia/Jakarta dates up to 31 calendar days ending today or earlier. Ranges run from midnight WIB to the exclusive midnight after the end date, capped at report time today. Analytics exports pass the SLA response cutoff to PDF generation. SLA and Performance PDFs share validation. Performance compares the immediately preceding equal duration. Monthly mode remains available. Fixtures verify cross-month ranges and matching cutoffs in the API and both PDFs with P95 of 9004 ms from three samples. Chromium covers rejection beyond 31 days, cutoff forwarding, and returning to monthly mode.

**APP-96** Domain analytics and detailed SLA and Performance PDFs share the SLA sample set. Counts and percentages include every check eligible under lifecycle, generation, calendar, and maintenance rules. Each sample belongs to one HTTP code group, timeout without code, other failure without response, or unknown. Timeouts with codes appear within their HTTP group. Timeout evidence comes from primary checks or recognized NetWatch markers. Extra endpoints and separate SSL probes add no counts. Empty periods yield zero counts and blank percentages. API, Chromium, and both PDFs matched 13 samples including 2 timeouts without status and 3 other failures without responses.

**APP-97** The domain heatmap uses WIB dates and hours for a month or custom range. Incident mode counts records overlapping each hour including midnight crossings. Zero requires full observation of eligible time and supporting history. Dashes indicate insufficient data and dots indicate out-of-range hours. Latency mode shows P95 and sample counts under SLA calendar and maintenance rules, preserving measured zero. Domain details and heatmap share a snapshot. Fixtures cover observed zero, empty hours, midnight crossings, retention, and P95 of 290 ms after maintenance exclusion. Chromium verifies metric switching and narrow-screen keyboard scrolling.

**APP-98** **SLA & time-series** compares 2–8 distinct domains over a shared month or custom WIB range. One request uses one database snapshot and existing SLA analytics, lifecycle, calendar, and maintenance rules. The table shows time-based availability, mean and P95 latency with counts, overlapping incidents, MTTR with recovery counts, coverage, and observed seconds. Eligible periods without observations show 0% coverage. Unavailable metrics and incident counts requiring reconciliation are flagged. Fixtures check single-domain agreement, custom cutoff effects on availability, empty domains, limits, and duplicates. Chromium verifies selection and one request per monthly or custom comparison.

### Phase 5 verification

- [x] Manually reconcile cross-month incidents, overlapping maintenance, missing data, target changes, sparse samples, and periods without acknowledgment. Compare NetWatch history with new data.
- [x] Match API, UI, and export precision. Explain and test historical differences and flag insufficient data.

The November WIB fixture combines synthetic NetWatch and runtime observations. Two merged maintenance windows exclude 90 of 720 lifecycle seconds. Of 630 eligible seconds, 220 were healthy, 170 down, and 240 unknown. Coverage was 61.9048% and availability 56.4103%. Target revisions allowed 45 seconds. Overlaps of 50, 40, and 31 seconds yielded MTTR of 40.3333 seconds. One acknowledgment yielded MTTA of 20 seconds and one runtime incident remained unacknowledged. History preserved the 81-second NetWatch duration while November used the 50-second timestamp overlap. Source-to-target importer replay preserved synthetic history after new observations.

Summary and detailed PDFs match API and UI duration and percentage precision at four decimals. UI localization changes separators only. Detailed PDFs include P50, P95, P99, and counts. Lifecycle without observations yields 0% coverage and unknown availability. The `phase5_sla_reconciles_netwatch_and_runtime_history_with_pdf` fixture can write API and PDF responses to `APP_MON_PHASE5_FIXTURE_OUTPUT` for the Chromium browser fixture (archive `../deploy/production/tests/phase5-sla-browser.cjs`).

After APP-98, all 28 items were rechecked. Passing checks included 118 backend unit tests, 55 PostgreSQL regressions, one synthetic NetWatch replay into an isolated target, and 82 frontend tests. Seven Chromium scenarios covered API, UI, and PDF agreement, performance, custom ranges, HTTP distribution, heatmaps, domain comparison, and delivery history. Frontend lint and production builds passed after replacing synchronous delivery history state updates with results scoped to channel, page, and request revision. Telegram used a simulated receiver.

**Phase 5 rerun** at `c8b6856` with additional workspace tests followed reconciliation instructions (archive `TESTING.md#verifikasi-penutup-fase-5`) using Rust 1.100.0, isolated PostgreSQL 16, and TimescaleDB 2.17.2. Passing checks included 118 backend unit tests, 61 database tests (49 cross-phase integration and 12 library tests), one NetWatch replay, 117 frontend tests, pilot lint on 97 files, Rust formatting, and production build. Artifact reruns were counted once. Chunks above 500 kB still triggered warnings.

- **Preserve** NetWatch stored 81 seconds. October 31 at 23:59:30 WIB to November 1 at 00:00:50 spans 80 seconds. November uses 50 seconds without rewriting history. MTTR = (50 + 40 + 31) / 3 = 40.3333 seconds. MTTA = 380 − 360 = 20 seconds from one sample. Without acknowledgments, MTTA is null.
- **Optimize** Independent calculations gave merged maintenance of 60 + 50 − 20 = 90 seconds. Of 630 eligible seconds, coverage = 390 / 630 = 61.9048% and availability = 220 / 390 = 56.4103%. Allowance = 270 × 10% + 360 × 5% = 45 seconds. Samples of 80, 100, and 160 ms yielded P50 100, P95 154, and P99 158.8 ms. An empty domain had 0% coverage and unknown availability.
- **Extend** The old fixture served identical single-domain and all-domain PDFs. The runner now compares three Chromium downloads against their respective API files for both SLA scopes and performance. Rust tests exclude unrelated domains and match five metrics to four decimals. Seven Chromium scenarios passed with React pages and fixture responses. Five additional local scripts covered custom ranges, HTTP distribution, heatmaps, domain comparison, and delivery history. Telegram used a simulated receiver.

### General release checklist · Phase 5

The release report for 28 IDs (archive `OFI-PHASE5-RELEASE.md`) records the initial Cargo cache failure, build fix, local reruns, and verification limits.

- [x] Map Preserve, Optimize, Extend, rationale, compatibility, and evidence by ID.
- [x] Record initial state, changes, expectations, and synthetic regressions.
- [x] Verify Rust, frontend lint, tests, builds, and 50 additional tests on two separate disposable databases.
- [x] Test clean installation, rebuild, container recreation, and Compose upgrade from schema 61 to 66 on existing volumes. Check history, configuration, users, WebShield, SLA targets, and calendars.
- [x] Test native and NetWatch restore, activation, new observations, and rollback with the corrected image. Private fixtures were unavailable.
- [x] Document report deactivation and test three-volume rollback to schema 61.
- [x] Attach results, SLA comparisons, limitations, and follow-up without sensitive data.

<a id="fase-6"></a>

## Phase 6 — Dashboard and operations

Build the minimum UI alongside each phase. Connect dashboard → domain → evidence → incident → report using stable APIs.

Start with the [dashboard](../frontend/src/pages/DashboardPage.jsx), [details](../frontend/src/pages/DetailPage.jsx), and [application](../frontend/src/App.jsx).

### Phase 6 · P1

- [x] **APP-83** Summarize application health, SSL, security, and coverage without duplicate domains.
- [x] **APP-84** Link active incidents and disruptions in the last 24 hours to details.
- [x] **APP-85** Filter by every health state and match card counts to table rows.
- [x] **APP-86** Search domains, tags, and incidents globally within user permissions.
- [x] **APP-87** Show data age, last update, and refresh failures while retaining results.
- [x] **APP-91** Offer authorized quick actions for manual checks, diagnostics, notes, and history.
- [x] **APP-92** Combine overview, performance, timeline, incidents, DNS, SSL, security, and configuration in domain details.
- [x] **APP-93** Link scheduler, lag, queue, worker, storage, and backup indicators to details.
- [x] **APP-94** Synchronize unread counts with the notification center.

### Phase 6 · P2

- [x] **APP-22** Save favorites per user and list them first.
- [x] **APP-23** Save user filters and handle deleted tags and domains.
- [x] **APP-88** Add latency charts with observation gaps per domain.
- [x] **APP-89** Provide a compact, readable table with keyboard navigation.
- [x] **APP-90** Show time, connection status, and last update in full screen.

The following results describe individual implementation revisions. All production builds passed. From APP-85 onward in the evidence below, Impeccable checks passed and Vite warned about bundle size. ESLint passed on affected files except where noted. Chrome checks used simulated responses. The standard viewport set for APP-91, APP-92, APP-93, APP-22, and APP-23 was 360, 390, 1,150, and 1,200 pixels.

### Evidence APP-83

- **Preserve** The dashboard uses active domains in use, the row-level `domainHealth` classification, configured SSL thresholds, and online percentages from current HTTP results. Initial summaries cover all active domains before filtering. Current coverage divides domains with valid HTTP results by active domains. Historical SLA calculations remain unchanged.
- **Optimize** Replace row totals with the latest observation per domain, ignoring case and trailing dots. Each dimension counts each domain once. The 2,000-row fixture yielded 1,000 domains per dimension. Dimensions are independent.
- **Extend** Application and security panels complement SSL and coverage. Scans follow a separate schedule. Full and delta responses add `security_grade` (A/B/C, partial, or null) without findings or per-domain requests. Older backends yield an unrated category. No migration was required.
- **Verification** `npm test` passed 87 tests including the [APP-83 fixture](../frontend/src/lib/dashboard-summary.test.js). React rendered zero rows for empty data and one for two duplicates. Rust test `health_inputs_survive_the_summary_without_copying_content` and four [history tests](../backend/tests/history.rs) passed on isolated TimescaleDB, including selection of the latest partial delta without leaking details.

### Evidence APP-84

- **Preserve** Use `GET /incidents` filters and totals, incident page labels, and timeline IDs. Active includes all unresolved incidents, even acknowledged ones. The 24-hour group includes recovered incidents confirmed by `opened_at` from 24 hours before reference time inclusive to reference time exclusive. Groups can overlap and are never summed.
- **Optimize** Two parallel requests fetch up to three recent rows per group. Switching groups reuses results. Refresh follows server minutes with device clock fallback and skips hidden tabs.
- **Extend** The [incident panel](../frontend/src/components/IncidentSummary.jsx) shows status, domain, disruption type, severity, WIB time, and timeline links. Failed updates flag prior data and offer retry. API and schema remain unchanged.
- **Verification** 89 frontend tests passed including [boundaries, totals, and IDs](../frontend/src/lib/dashboard-incidents.test.js). Chrome at 1,050 and 345 px checked initial requests, switching, Enter navigation and ID forwarding, all incidents, failure, retry, and empty results. Two IncidentsPage ESLint `react-hooks/set-state-in-effect` findings predated APP-84.

### Evidence APP-85

- **Preserve** Keep `domainHealth`, separate Online, Offline, and SSL warning filters, and bulk rechecks for active unpaused domains. Global history, incidents, API, and SLA remain unchanged.
- **Optimize** The sidebar previously used only days remaining and excluded paused domains before classification. The [summary](../frontend/src/lib/dashboard-summary.js) now counts unique filtered rows. Invalid certificates with 60 days remaining trigger matching sidebar and list warnings without extra requests.
- **Extend** Status and tag filters apply to APP-83 totals, HTTP, SSL, security, latest latency, and coverage. Active includes Maintenance. Paused and stale results remain distinct. [Health controls](../frontend/src/components/DashboardFilters.jsx) reflect the selected tag and tag counts reflect status. Reset restores all active domains.
- **Verification** 91 frontend tests passed including [regressions](../frontend/src/lib/dashboard-summary.test.js) for 2,000 entries, 1,000 unique domains, status changes, tags, and groups. Chrome at 1,200 and 360 px matched eight statuses, totals, and rows in Cards and List using Enter. Empty combinations retained the selected zero-count tag. Reset, environment groups, and SSL filters passed.

### Evidence APP-86

- **Preserve** The [command palette](../frontend/src/components/CommandPalette.jsx) retains Ctrl/⌘ K, pages, keyboard focus, and administrator restrictions. Local search uses session inventory. Incident read permissions match the list for both roles. Schema and permissions remain unchanged.
- **Optimize** Beyond names, pages, and commands, the open palette searches tags locally. Incident search starts at two characters after 300 ms and cancels prior requests. Limits are 50 domains, 10 tags, and 8 recent matching incidents without extra dashboard polling.
- **Extend** Domains open details, tags select all statuses for that tag, and incidents open timelines by ID. Optional `q` on [GET /incidents](../backend/src/incidents.rs) matches literal substrings in domains, UUIDs, severity codes, and disruption types before pagination. Notes and evidence are excluded. Older clients can omit `q`.
- **Verification** 95 frontend tests passed including [inventory and incident projection](../frontend/src/lib/global-search.test.js). Two isolated TimescaleDB Rust tests covered both roles, anonymous denial, validation, and limits. Chrome tested administrators at 1,200 px and regular users at 360 px, command visibility, Ctrl+K, arrows, Enter, Escape, destinations, cancellation, and 403 responses.

### Evidence APP-87

- **Preserve** BE-17 retains the last snapshot on failure. Age uses `checked_at` and the browser’s advancing server clock. Sync failure does not imply an offline domain. Current summaries exclude stale and failed refresh results.
- **Optimize** Temporarily suspend freshness-dependent filters on failure to keep all last results for the active tag visible. Restore filters on recovery. Update the visible tab clock every five seconds without extra polling. Scheduler-only updates leave result sync time unchanged.
- **Extend** The [freshness indicator](../frontend/src/components/MonitoringFreshness.jsx) shows last successful WIB sync, newest selected observation age, failure, and retry. Cards and lists show age even without latency. First-load failure leaves success time blank. API and schema remain unchanged.
- **Verification** 98 frontend tests passed including [server clock, age boundaries, and missing observations](../frontend/src/lib/observation-freshness.test.js). Chrome at 1,200 and 360 px covered status-only updates, Healthy filter failure, retained latency and time, Stale transition, Enter recovery, and restored filters. At 390 px initial failure recovered.

### Evidence APP-91

- **Preserve** Administrators retain card and list checks. APP-12 diagnostics run outside routine SLA checks. Users can read notes and history. Administrators can edit or clear APP-19 notes. Paused or busy domains cannot start checks. Archiving requires confirmation.
- **Optimize** One [quick actions panel](../frontend/src/components/DomainActions.jsx) replaces per-row archive dialogs. Notes reuse metadata. History loads on demand five results per page. Details and panel share [history and diagnostic tracking](../frontend/src/components/useDomainChecks.js). Schema, API, and roles remain unchanged.
- **Extend** The three-dot menu shows diagnostic results, resumable jobs, note author and WIB time, HTTP history, and latency. Saves send only the note field, limited to 4,000 bytes.
- **Verification** 101 frontend tests including [permissions and note limits](../frontend/src/lib/domain-actions.test.js) and two isolated TimescaleDB integration tests passed. Chrome covered both views and roles, pauses, manual checks, job resumption without resubmission, edits, pagination, archive cancellation, and Escape focus restoration.

### Evidence APP-92

- **Preserve** [Domain details](../frontend/src/pages/DetailPage.jsx) retain identity, metrics, actions, history, and domain management validation. Only administrators can edit.
- **Optimize** Load performance, timeline, current WIB month DNS trends, and incidents on tab selection. Preserve drafts across tabs for the same domain.
- **Extend** Eight NOC tabs combine Overview, Performance, Timeline, Incidents, DNS, SSL, Security, and Configuration. [Domain incidents](../frontend/src/components/DomainIncidents.jsx) support filtering, pagination, and detail links. Reject cross-domain responses and invalid IDs.
- **Verification** 102 frontend tests passed. Chrome covered all tabs, keyboard, both roles, drafts, saves, filters, cross-domain rejection, retry, and incident navigation.

### Evidence APP-93

- **Preserve** Keep worker, SSL digest, observation, and database pool details. Backup management remains administrator-only.
- **Optimize** Reuse monitoring and system health samples and share storage and worker details with the sidebar without additional polling.
- **Extend** The [monitoring engine panel](../frontend/src/components/MonitoringEngineHealth.jsx) provides six indicators with detail buttons. Lag measures the earliest overdue schedule against server sample time separately from queue age. The last backup result cannot guarantee archive availability.
- **Verification** 105 frontend tests passed including [lag, volumes, and backup results](../frontend/src/lib/engine-health.test.js). Chrome verified keyboard access to all six details, regular permissions, and administrator backup navigation.

### Evidence APP-94

- **Preserve** Keep per-account read status, filters, pagination, and incident links. Failed saves leave counts unchanged.
- **Optimize** The [shared counter](../frontend/src/components/useUnreadNotifications.js) requests one item and the server total for `read=false` independently of notification filters. Refresh every 60 seconds while visible, on return, bell activation, reload, and successful read changes. Ignore stale responses.
- **Extend** The bell opens and focuses notifications. Badges show 0 through 99 then 99+. Accessible labels and the center show exact totals. Failed updates flag the previous count and offer retry.
- **Verification** 107 frontend tests passed. Chrome tested both roles at 320, 360, 390, 1,150, and 1,200 px for keyboard access, two-way sync to zero, filters, failed saves, late responses, and recovery. Two existing ESLint findings in IncidentCorrelations and IncidentRecurrence remained with no new findings.

### Evidence APP-22

- **Preserve** Status and tag filters determine visibility. A–Z or Z–A ordering applies within Favorites and other groups. Each domain appears once using the same health samples.
- **Optimize** One account join supplies favorites without extra reads or polling. [Dashboard grouping](../frontend/src/lib/domain-groups.js) separates favorites in one pass after filtering and sorting.
- **Extend** Card and list stars use `PUT /monitor/domains/{domain}/favorite` with session identity. [Migration 0065](../backend/migrations/0065_domain_favorites.sql) stores unique user-domain pairs. Favorites appear first. Failed saves retain prior ordering.
- **Verification** 110 frontend tests including 1,000 synthetic domains and 10 isolated TimescaleDB domain configuration tests passed. [Favorite tests](../backend/tests/config_domains.rs) covered two accounts, repeated requests, missing sessions, and unknown domains. Chrome covered both views, focus across groups, reload, removal, and failed saves.

### Evidence APP-23

- **Preserve** Health cards and lists share domain and tag scope. Favorites, sorting, grouping, and suspended status filters persist.
- **Optimize** Read once per session and write on explicit save. [Selection validation](../frontend/src/lib/dashboard-preferences.js) checks active inventory to distinguish empty results from deletion.
- **Extend** [Migration 0066](../backend/migrations/0066_dashboard_filters.sql) stores one status, tag, and domain ID combination per account. GET and PUT `/monitor/dashboard-filter` use session identity. Login restores selections and flags unavailable references. Clearing resets temporary selections. Saving updates preferences after server confirmation.
- **Verification** 113 frontend and 11 isolated TimescaleDB domain configuration tests passed including account isolation and archived domain rejection. Chrome covered both roles, keyboard, reload, restoration, domain and tag removal, failed saves, and retry after load failure.

### Evidence APP-88

- **Preserve** Keep latest latency, age, status, actions, and fleet trends. Preserve measured 0 ms and leave missing samples empty.
- **Optimize** The [monitoring summary](../backend/src/history.rs) includes up to 16 time and latency pairs per domain from the current generation over 24 hours. Deltas retrieve changed series only without per-card history requests.
- **Extend** [SVG charts](../frontend/src/components/DomainLatency.jsx) use actual time spacing, millisecond ranges, and single points. Missing latency or intervals exceeding the effective interval plus 30 seconds break lines and mark gaps. Chart ends flag stale data unless paused.
- **Verification** 116 frontend tests and 5 isolated TimescaleDB history tests passed covering limits, generation isolation, deltas, and gap thresholds. Chrome at 360, 390, 1,150, 1,200, 1,440, and 1,920 px checked both views, breaks, a single 0 ms point, and empty states.

### Evidence APP-89

- **Preserve** Table, Cards, and List share filters, sorting, groups, favorites, latency trends, and actions. The browser saves view preference.
- **Optimize** Render 50 rows per page from loaded results. Focus follows domain identity when favorites move between pages.
- **Extend** The [compact table](../frontend/src/components/DomainTable.jsx) uses sticky headers on wide screens and labeled layouts on small screens. Up/down changes rows, left/right selects controls, Home/End reaches page boundaries, Ctrl + Home/End reaches table boundaries, and Page Up/Down changes pages.
- **Verification** 117 frontend tests passed. Chrome with 1,000 domains at 360, 768, 1,200, and 1,440 px verified 50 rows per page, last-domain navigation, view switching, focus after Escape and favorite changes, filters, details, and both roles’ actions.

### Evidence APP-90

- **Preserve** Keep the dashboard mounted across full-screen transitions to preserve filters, view, and results. Opening details exits full screen.
- **Optimize** The [NOC header](../frontend/src/components/WallboardHeader.jsx) reuses server time, stream status, and last update. The visible clock ticks locally every second without network traffic.
- **Extend** Full screen hides navigation and keeps WIB date and time, connection, and last update outside the scrolling area. Unsupported or denied requests fill the tab. Exit with the button or Escape.
- **Verification** 117 frontend tests passed including connection transitions. Chrome at 360, 390, 768, and 1,200 px verified full screen, limited support, denied permission, clock, polling fallback, failure, recovery, retained results and timestamps, focus restoration, and detail navigation.

### Phase 6 verification

- [x] Test empty data, 1,000 synthetic domains, hidden tabs, disconnection and recovery, small screens, keyboard navigation, and different permissions.
- [x] Match card counts to filters, provide status cues beyond color, flag old data, and remeasure dashboard requests against Phase 1 savings.

#### Final Phase 6 verification

**Rerun** with frontend source `c8b6856` and the corrected runner (`phase6-dashboard.mjs` in pre-cleanup Git history). Both checks passed. The testing guide (archive `TESTING.md#verifikasi-penutup-fase-6`) describes profiles and traffic accounting. These results supersede earlier measurements.

**Preserve** Chrome used synthetic loopback HTTP with 0 and 16 domains for regular users at 360 px and 1,000 domains for administrators at 1,280 px. Ctrl + End reached the last domain, right arrow and Enter opened quick actions, and Escape restored focus. Only administrators saw diagnostics. Each of eight health cards matched 125 text-labeled rows across three pages. All pages together contained 1,000 unique names including 125 Stale rows. HTTP 503 and network disconnection retained results and timestamps with warnings. Recovery restored filters.

**Optimize** List view used 1,000 domains per tab, a 60-second interval, and one bulk revision at second 28. The first three seconds were measured separately. Counts include all API routes, authentication, and 304 responses. Uncompressed HTTP socket bytes include headers and SSE frames and exclude static assets. Frames on open connections add no requests.

| Version | Initial requests | Initial bytes | Requests per 60 active seconds | Bytes per 60 active seconds | Final observation age | Revision to receipt |
|---|---:|---:|---:|---:|---:|---:|
| Before BE-07, `5b6f76f` | 9 | 347,875 | 64 | 4,166,570 | 33 s | 4,011 ms |
| Phase 1 after BE-12, `2d8e066` | 11 | 348,467 | 20 | 259,522 | 33 s | 21 ms |
| Phase 6 with APP-90 | 15 | 692,509 | 23 | 603,406 | 33 s | 117 ms |

Routine traffic fell **64.06%** by request count and **85.52%** by bytes against the pre-BE-07 baseline, meeting the 60% target. Two incident groups and notification counts added three requests per minute over Phase 1. Responses grew with 16 latency samples per domain and security grades. This synthetic scenario assumes healthy SSE and one bulk revision. Production revision frequency, payloads, and networks may differ.

**SSE byte correction** Node.js 24.24.0 returned 0 bytes immediately after a heartbeat write and 18 bytes on the next cycle. The runner retains write timestamps and reads socket counters on `process.nextTick`. Opening the stream added 264 initial bytes in Phases 1 and 6. Six heartbeats and one revision added 183 active bytes, correcting Phase 6 from 603,223 to 603,406 bytes with unchanged request counts. The 117 ms delay represents one local observation.

**Extend** The runner checks the last HTTP code on visible rows and the suspended-filter warning after refresh failure. During 61 seconds of simulated hidden-tab time via Page Visibility, dashboard polling stopped. Two `/auth/me` checks ran and existing SSE connections received frames accounting for 183 of 567 response bytes. Summary retrieval succeeded on return. The regression script (`phase6-dashboard.mjs` in pre-cleanup history) uses Vite, Chrome, and Playwright. Locate it with `git ls-tree -r --name-only f510f2e | grep phase6-dashboard.mjs`. Both revisions and local Playwright or `PLAYWRIGHT_MODULE` are required. Use `--ui` and `--measure` separately. Pilot lint on 97 files, 117 frontend tests, and the production build passed. Unchanged UI required no repeat Impeccable run. Vite still warned about bundle size.

### General release checklist · Phase 6

These results apply only to Phase 6. The [cross-phase checklist](#release-checklist-for-every-phase) remains a template. Implementation spanned `d491bf3..cfb7514` with verification at `c8b6856` plus local changes. The table covers 14 IDs. APP-95 diagnostics use Phase 3 evidence (archive `OFI-PHASE3-RELEASE.md`) and are counted there.

- [x] Record compatibility, Preserve, Optimize, Extend rationale, migration, and recovery evidence by ID.
- [x] Record baseline, expected outcomes, and synthetic regressions by ID.
- [x] Check Rust, two disposable databases, and frontend against the testing guide. Database evidence combines runs.
- [x] Test clean Compose and existing-volume upgrades including history, configuration, accounts, and WebShield.
- [x] Test synthetic restore for data changes.
- [x] Document deactivation and rollback to previous versions and data.
- [x] Record metrics, limits, and follow-up in [final verification](#final-phase-6-verification) and below.

| ID and evidence | Commit | Baseline → regression criterion |
|---|---|---|
| [APP-83](#evidence-app-83) | `fd8633f` | Row totals → each domain counted once per dimension |
| [APP-84](#evidence-app-84) | `e081e06` | Separate incidents → correct active and 24-hour totals and IDs |
| [APP-85](#evidence-app-85) | `2e9806c` | Limited filters → eight counts match the table |
| [APP-86](#evidence-app-86) | `517185a` | Local search → authorized domains, tags, and incidents |
| [APP-87](#evidence-app-87) | `14a2406` | Unclear freshness → visible failures and retained results |
| [APP-91](#evidence-app-91) | `ab98f5c` | Scattered actions → permission-aware menu |
| [APP-92](#evidence-app-92) | `c7208ac` | Separate details → eight sections follow the selected domain |
| [APP-93](#evidence-app-93) | `b579bd3` | Separate engine page → authorized indicators and links |
| [APP-94](#evidence-app-94) | `d042532` | Unsynchronized counts → updates on read |
| [APP-22](#evidence-app-22) | `29ec8f6` | Shared order → personal favorites first |
| [APP-23](#evidence-app-23) | `add7530` | Temporary filters → persisted choices and missing reference handling |
| [APP-88](#evidence-app-88) | `4f65e98` | Latest latency → charts preserve gaps |
| [APP-89](#evidence-app-89) | `3d9d8db` | Long list → keyboard navigation across 1,000 domains |
| [APP-90](#evidence-app-90) | `cfb7514` | Standard view → full-screen clock, connection, and updates |

**Preserve** Existing read contracts include additional `security_grade` and `latency_samples` fields. Deploy frontend and backend together for preference APIs. Migrations 0065 and 0066 add favorites and filters without rewriting history. Retention, backup format, and SLA formulas remain unchanged.

**Optimize** Earlier `npm ci --ignore-scripts` and `npm audit --audit-level=high` passed after transitive es-toolkit 1.45.1 → 1.54.0 reduced high findings from one to zero. Moving error resets to retry and binding revision pages to domain, revision, and position let `npm run lint:pilot` pass on 97 files. `npm test` passed 117/117. Production builds warned about chunks above 500 kB. Lint, 117 tests, and build reruns matched. [Corrected SSE measurements](#final-phase-6-verification) recorded 23 routine requests and 603,406 bytes, down 64.06% and 85.52% from pre-BE-07. Evaluate progressive loading and three additional requests over Phase 1.

**Extend** Chrome reruns of `node scripts/phase6-dashboard.mjs --ui` passed for 0, 16, and 1,000 domains, disconnection, recovery, and hidden tabs. Separate Chrome fixtures tested correlation and recurrence retries, older and latest revisions, and reopening panels. Impeccable detect found no issues in checked dashboard and panel files. Existing custom controls remained.

**Rust checks** With Rust 1.100.0, BuildKit reused passing results for identical inputs to `cargo fmt --all -- --check` and `cargo clippy --locked --workspace --all-targets -- -D warnings`. Rerunning `cargo test --locked --workspace` yielded 167 passed, 0 failed, and 110 ignored. Formatting, simpler conditions and references, and test type aliases satisfied lint without disabling rules. Changes included authentication, backup, restore, and migration role selection.

**Database rerun** 67/67 selected integration tests passed serially on TimescaleDB 2.17.2 and PostgreSQL 16 using separate disposable databases `phase3_ci` and `phase3_importer`. Coverage included [configuration and domains](../backend/tests/config_domains.rs) (11), [history](../backend/tests/history.rs) (5), [monitoring](../backend/tests/monitoring.rs) (1), [import](../backend/tests/importer.rs) (1), and [incidents and notifications](../backend/tests/alerts_phase5.rs) (49). Regressions covered per-account favorites, filters, read status, archived domain rejection, and generation-specific latency limits.

**Earlier database results** Count these separately. Across runs, 108/108 selected tests passed on TimescaleDB 2.17.2 and PostgreSQL 16 with YARA using `cargo test --locked --workspace --no-fail-fast -- --ignored --skip pilot_test::serve --test-threads=1`. Application and import URLs used separate disposable databases (`phase3_be19` and `phase3_importer`). The main run passed 102 and failed six. Reruns completed the evidence without double counting.

- BE-19 passed on a dedicated instance with two storage locations. The `migration_and_schema_readiness` test passed on empty `phase3_f6clean` because backup had migrated the original database.
- Three scheduler tests passed with a DER wildcard fixture certificate and PKCS#8 DER key. BE-01 and endpoint capacity used the standard 30-second window after 10 seconds proved insufficient. BE-03 used 10 seconds and at least 45 seconds for manual checks. Both endpoint scenarios observed 101 domains including an existing domain.
- Streaming import cleanup initially failed with one session connected. Cleanup now uses `WITH (FORCE)` only on test-created UUID databases as in `migration_shadow`. Two consecutive reruns passed.

**Verification limits** Local results leave single-run CI success unverified. Provide DER certificates, isolate BE-19 with two mounts, and supply an empty schema readiness database in CI. The workflow excludes interactive server tests. This checklist grants no production deployment approval.

**Preserve · Compose** Installation tests (archive `../deploy/production/tests/repository-compose-smoke.cjs`) passed on fresh volumes, rebuild, and force-recreate. Login, history API, backup markers, and key fingerprints remained stable. A separate loopback Compose upgrade used an archive of Git revision `d491bf3` and the current Dockerfile to force archived source compilation with Cargo cache available. After MFA login and configuration checks, the stack stopped and all three volumes were copied. The new version reused existing volumes (0064 → 0066). Administrator ID, role and active state, domain ID, one history row, 300-second interval, key fingerprint, login, history API, and WebShield reads (rules, agents, statistics) passed on the new schema and restored 0064 copy. Reruns paired `scheduler_interval=300` with `scheduler_interval_label="5m"`. The 995,000 ppm target, active incident ID, and pending notification with two attempts survived migration, restart, and rollback.

**Extend · Preferences** Both new tables were empty at upgrade. After SQL writes and backend restart, favorites and filters retained account and domain associations with `healthy` status. GET `/api/monitor/dashboard-filter` returned HTTP 200. The 0064 copy lacked both tables.

**Restore** The [BE-20 synthetic drill](../deploy/production/tests/restore-roundtrip-fixture.py) passed on the final image. It verified one native and two NetWatch observations including a compressed chunk. Both paths accepted new observations and retained one `import_hold` outbox entry each. Interruption, staging cleanup, activation, and rollback passed. Earlier BE-19 testing passed with PostgreSQL 16 clients, an empty database, and two storage devices. Checks rejected same-device copies and insufficient space. No active installation simulation or private dump verification took place. The BE-20 rerun enabled and passed audit and network policy checks. Private dump UI remained untested.

**Recovery** Phase 6 has no global switch. Stop writes and preserve consistent copies of database, configuration, and backups volumes before upgrading. To roll back, stop the new stack, retain its volumes for reconciliation, and run old images from `d491bf3` against pre-upgrade copies with matching keys. Never run the old backend on ledger 0066. Verify readiness, MFA, history, configuration, and WebShield before switching traffic. Post-snapshot changes including preferences will be absent. Keep installation volumes intact.

## Release checklist for every phase

Follow the testing guide (archive `TESTING.md`), [CI workflow](../.github/workflows/ci.yml), and deployment guide (archive `DEPLOYMENT.md`). Explain any inapplicable steps.

- [ ] Record what each ID preserves, optimizes, or extends, with rationale and evidence. Explain compatibility changes and migration and recovery results.
- [ ] Record ID, baseline, behavior changes, expectations, and regressions using synthetic fixtures or authorized isolated copies.
- [ ] Run Rust checks for backend changes and lint, tests, and builds for frontend changes. Use two separate disposable databases as in CI.
- [ ] For schema, configuration, or deployment changes, test fresh installation and Compose upgrade with existing volumes. Verify history, settings, users, and affected WebShield functions.
- [ ] For backup, data, or SLA changes, run relevant restore tests. Record unavailable private fixtures. Never simulate on an active installation.
- [ ] Document deactivation and version or data recovery. Test rollback before destructive retention or hard-to-reverse migrations.
- [ ] Attach results, before-and-after metrics, limits, and follow-up. Exclude customer dumps, keys, tokens, and sensitive raw logs.

### Verification record format

| Phase and ID | Commit or PR | Environment and scenario | Results and evidence | Decision and follow-up |
|---|---|---|---|---|
| … | … | … | … | … |
