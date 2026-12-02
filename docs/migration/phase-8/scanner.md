# Security scanner and blackbox backend

Implementation: `backend/src/security_scanning.rs`, network helpers in `backend/src/network.rs`, migration `0010_security_scanning.sql`.

## Authorization and contracts

Admin submits `POST /jobs/security {domains:[...]}`; at most 50 normalized active managed targets. Canonical job polling uses `GET /jobs/{job_id}`. Compatibility scan-all, bulk-scan and admin-only legacy GET admission also return durable 202. User latest reads never trigger a scan. Batch status is a persisted per-owner view; clearing a terminal view preserves jobs, results and audit. Idempotency keys are bound to owner plus complete normalized payload/profile; conflicts return409. Global admission permits five jobs/minute and four queued/running jobs.

Blackbox `POST /v1/webshield/scan/blackbox {url}` uses the same registry and worker. Only HTTPS port443, no credentials/query/fragment, bounded2048-character URL and an active managed host are accepted. A security_url subtype distinguishes blackbox from full security scans, so blackbox does not replace latest security results.

The existing network policy governs every DNS answer and socket, with hostname/SNI preserved and no proxy environment. Public standard HTTPS is allowed by the base policy; private targets and nonstandard ports require explicit admin host/port/scheme/CIDR entries. Metadata, loopback and special-use permanent denials remain enforced even with entries. Configured port list is bounded32. No extra critical ports are silently added by the old high-severity mode: authorization takes precedence over the legacy expansion.

## Resource and execution bounds

One cross-process PostgreSQL advisory worker slot serializes security and blackbox jobs. Probes share monitoring's16 global socket permits and4 low-priority permits; requests within a target are sequential with200ms spacing. Target network work has20-second total deadline; HTTP/TLS helper ceilings10s, TCP connect2s (DNS/probe ceiling8s). Fixed19 sensitive paths are probed without redirect following or credentials. TLS content is verified; unverified certificate diagnostics never fetch content. Security paths/headers read zero body bytes. Blackbox reads at most65537 identity bytes, retains65536, flags truncation; unsupported content encoding is explicitly partial. No raw body is retained in job results or logs. At most100 bounded heuristic findings are emitted by the WebShield detector. No target file/script is executed.

Presence of headers, TCP acceptance and HTTP status are evidence, not proof of effective security or malware. Paths report unconfirmed HTTP status. The legacy headers40/TLS30/ports30 score is only emitted when all requested probes have known coverage; otherwise score/grade are null. Legacy X-XSS-Protection weighting is preserved as a historical heuristic, not a modern security recommendation. A20s stop retains observed partial TLS/header/path/port evidence and marks the stop reason. Blackbox non200, compression or truncation is partial and never proves a site clean.

## Durability and stale work

Jobs and per-domain item progress commit in PostgreSQL. Expired running jobs increment lease fence and recovery count, skip already committed items, and retry only pending items. A180-second renewable lease exceeds the20s network ceiling. Acknowledgments require matching owner/token, running status and unexpired lease. Advisory worker ownership is session-bound and the connection closes on cancellation. Shutdown leaves pending/running work for recovery rather than inventing completion.

Execution revalidates active admin credential revision and active managed domain generation. A250ms watchdog cancels work when auth, domain or applied config revision changes. Final commit locks current config/auth/domain rows and rejects stale evidence; accepted result and item progress persist in one transaction. Blackbox findings, related alerts/outbox and item progress share that transaction. No real Telegram is sent by verification.

## Verification

Targeted unit tests exercise header heuristics, normalization bounds, a verified local TLS fixture with19 paths, blackbox body removal,65536-byte truncation and redirect non-following. PostgreSQL regression exercises durable admission/idempotency, simulated process restart via expired running lease, committed item preservation, fence increment, stale/expired/foreign-owner acknowledgments and credential-revision revocation. See final verification evidence for executed results. Fixture network mapping is cfg(test)-only; runtime permanent denials remain intact.

Actual target capacity, live external scans and production migration are not established by local fixture tests. Full rollout and operator authorization remain part of the later rehearsal/cutover phases.
