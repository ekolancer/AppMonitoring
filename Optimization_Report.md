# Optimization Report

> Assessment awal sebelum eksekusi. **Pembaruan 2026-11-26:** Fase 0 telah menghasilkan [baseline dan test evidence](docs/migration/phase-0/README.md), termasuk 116 test lulus dan source agent eksternal. Pernyataan belum menjalankan test/belum tersedia source agent di bawah merekam batas assessment awal, bukan status terbaru. Source aplikasi tetap tidak diubah.

## 1. Executive Summary

Assessment statis awal untuk rencana migrasi Rust, bukan audit menyeluruh atau verifikasi produksi. Source telah memiliki concurrency control, shutdown, DNS guard blackbox, body cap blackbox, alert outbox, test dan health endpoints. Prioritas adalah konsistensi transaksi, durable scheduling, network policy yang terikat koneksi aktual, serta baseline schema. Rencana rinci: [Implementation Plan](docs/migration/implementation-plan.md).

## 2. Audit Metadata

| Item | Value |
|---|---|
| Audit Date | 2026-11-26 |
| Repository | NetWatch |
| Branch | master |
| Commit | 8d7cb4a |
| Auditor | Codex — assessment untuk perencanaan |
| Audit Mode | Read-only source; penambahan dokumentasi |
| Status | Partial |

Laporan historis `docs/OPTIMIZATION-REPORT.md` dibaca sebagai konteks. Klaim blackbox tanpa DNS guard/body cap dan batch security sequential tidak cocok dengan source sekarang (`webshield.py:399–454`, `routers/security.py:85` dan seterusnya). Temuan historis lain belum diverifikasi ulang seluruhnya; status Cannot Verify dalam assessment ini. File historis tidak diubah.

## 3. Technology Stack

| Category | Technology | Version | Evidence | Confidence |
|---|---|---|---|---|
| Backend | FastAPI / SQLAlchemy | 0.115.5 / 2.0.36 | backend/requirements.txt | High, manifest |
| HTTP | httpx | 0.27.2 | backend/requirements.txt | High, manifest |
| Frontend | React / Vite / JSX | 19.2 range / 8 beta range | frontend/netwatch-ui/package.json | High, manifest |
| Database | PostgreSQL / TimescaleDB | 16 / 2.17.2 image | docker-compose.yml | High, config |
| Infrastructure | Docker Compose / Nginx | Version runtime belum dicek | compose dan frontend/nginx.conf | High, config |
| Testing | pytest / pytest-asyncio | 8.3.4 / 0.24.0 | requirements dan backend/tests | High, manifest |

## 4. Architecture Overview

Frontend → proxy → FastAPI routers → SQLAlchemy/database. Lifecycle FastAPI memulai MonitorScheduler dan BackupScheduler. HTTP/TLS checker, SLA, alerts dan history terhubung di scheduler. WebShield routes berada di satu modul terpisah. Referensi: `backend/main.py:88–187`, `:303–315`.

## 5. Feature Inventory

| ID | Feature | Location | Status | Test Coverage | Risk |
|---|---|---|---|---|---|
| F01 | Auth/users/domain/config | backend/routers/{auth,monitor,config}.py | Implementasi ada; runtime Unknown | Belum dipetakan lengkap | High |
| F02 | HTTP/TLS/history/scheduler | checker.py, scheduler.py, routers/history.py | Implementasi ada; runtime Unknown | test_checker, test_scheduler, test_history_writes ada | High |
| F03 | Incident/SLA/time-series | sla.py, timeseries.py | Implementasi ada; runtime Unknown | test_sla ada | High |
| F04 | Telegram/outbox | alerts.py | Implementasi ada; runtime Unknown | test_alerts ada | High |
| F05 | Backup/restore/report | backup.py, routers/report.py | Implementasi ada; runtime Unknown | test_backup_config ada | High |
| F06 | Security/WebShield API | security.py, webshield.py | Partial, agent source belum ditemukan | scanning tests ada | High |

## 6. Feature Gap Analysis

| ID | Gap | Evidence | Confidence | Business Impact | Priority |
|---|---|---|---|---|---|
| GAP-01 | Implementasi agent tidak ada dalam inventaris source lokal | Pencarian file agent/yara/inotify; hanya UI agents ditemukan | Requires Business Confirmation, mungkin repo eksternal | Agent perlu scope tersendiri | P2 |
| GAP-02 | Aksi triage mengubah status DB, tidak membuktikan quarantine filesystem | backend/webshield.py:277–287 | Confirmed untuk handler ini | UI/action semantics perlu jujur | P2 |

## 7. Architecture Findings

| ID | Finding | Evidence | Impact | Recommendation | Priority |
|---|---|---|---|---|---|
| A01 | Schedule due-time di memori proses | scheduler.py:112, :347–371 | Restart menghilangkan deadline runtime | Durable schedule/lease dan catch-up policy | P1 |
| A02 | History, SLA dan alert diproses terpisah | scheduler.py:311–330, :374; sla.py:46–86 | State parsial saat gagal | Transaksi hasil dan outbox bersama | P1 |

## 8. Code Quality Findings

| ID | Finding | Location | Evidence | Impact | Recommendation | Priority |
|---|---|---|---|---|---|---|
| C01 | Mapping persistensi hasil berbeda | routers/deps.py:73–165 vs scheduler.py:567 | Manual path menulis subset field | Detail hasil tidak seragam | Satu layanan persistensi | P2 |

## 9. Performance Findings

| ID | Area | Finding | Evidence | Impact | Recommendation | Priority |
|---|---|---|---|---|---|---|
| P01 | HTTP/memory | Seluruh response body dibaca tanpa cap pada fungsi ini | checker.py:98–110 | Pemakaian memori mengikuti body target; dampak aktual belum diukur | Streaming bounded dan total deadline | P1 |

Tidak ada benchmark atau kesimpulan throughput runtime.

## 10. Security Findings

Temuan berikut adalah observasi statis, belum PoC atau penilaian exposure produksi.

| ID | Severity | Category | Finding | Evidence | Recommendation | Priority |
|---|---|---|---|---|---|---|
| S01 | High | Outbound target validation | Validasi IP literal tidak mengikat hasil DNS dan setiap redirect ke koneksi monitoring aktual | deps.py:51–70, checker.py:19–37, main.py:95–97 | Connection-bound network policy di seluruh checker/scanner | P1 |
| S02 | High | Secret exposure | GET config untuk role user mengembalikan model yang memiliki field credential Telegram | routers/config.py:15–17, models.py:474–475 | DTO aman dengan secret write-only; isi aktif belum dicek | P1 |
| S03 | High, conditional | Auth configuration | Ada fallback signing key/bootstrap credential di source; prod Compose mewajibkan env | auth.py:25–30, docker-compose.prod.yml | Fail startup untuk production config tidak aman; jangan simpulkan produksi memakai default | P1 |

Tidak ada nilai credential yang dicantumkan. Tidak ada Critical/P0 terkonfirmasi dalam scope ini.

## 11. Testing & Quality Assurance

| ID | Area | Current State | Gap | Risk | Recommendation | Priority |
|---|---|---|---|---|---|---|
| T01 | Database behavior | conftest memilih SQLite | Locking, extension, startup DDL dan transaksi PostgreSQL belum diverifikasi | High | Tambah test PostgreSQL/Timescale disposable pada proyek baru | P1 |
| T02 | Runtime baseline | Tests tersedia, belum dijalankan pada assessment | Pass/fail belum diketahui | High | Fase 0 merekam baseline sebelum port | P1 |

## 12. Dependency Audit

| Dependency | Current Version | Finding | Risk | Recommendation | Priority |
|---|---|---|---|---|---|
| Vite | 8 beta range | Toolchain beta pada manifest existing | Kompatibilitas build belum diuji | Reproduce build, pin keputusan setelah evaluasi | P2 |
| httpx | 0.27.2 | Entry requirement terduplikasi | Low, maintenance | Hilangkan duplikasi bila memelihara Python; bukan syarat port Rust | P3 |

Status advisory, lisensi, vulnerability dan umur dukungan belum diteliti. Tidak ada klaim dependency rentan dari versi semata.

## 13. Database Audit

| ID | Area | Finding | Evidence | Impact | Recommendation | Priority |
|---|---|---|---|---|---|---|
| D01 | Schema baseline | Model, startup DDL dan SQL migration sama-sama membentuk schema | models.py:180–245, main.py:192–268, migrations/ | Model saja tidak cukup untuk import | Manifest schema + snapshot staging + migration versioned | P1 |

## 14. API & Integration Audit

| ID | Integration | Finding | Evidence | Risk | Recommendation | Priority |
|---|---|---|---|---|---|---|
| I01 | Config update | Runtime diubah dahulu; save error hanya dicatat lalu sukses | routers/config.py:34–64 | Runtime dan database divergen | Commit-before-publish; DB failure tidak sukses | P1 |
| I02 | Alert worker | Pending dipilih tanpa claim/lease di query yang diperiksa | alerts.py:282–329 | Duplicate send bila worker overlap; deployment overlap belum diuji | Short transaction claim + lease; delivery semantics eksplisit | P1 |

## 15. Observability Audit

| Area | Current State | Gap | Risk | Recommendation |
|---|---|---|---|---|
| HTTP/process | Correlation middleware, logs, health, instrumentation ada di main.py | Validitas log/metrics runtime belum diuji | Unknown | Verifikasi sanitasi, readiness dan metric output |
| Worker | Health counter dan error logging ada di scheduler.py | Durable job age/lease metrics belum tersedia dalam desain sekarang | High | Queue/lag/commit/outbox metrics pada Rust |

## 16. Technical Debt

| ID | Technical Debt | Evidence | Impact | Effort | Priority |
|---|---|---|---|---|---|
| TD01 | Transaksi hasil terpisah | A02 | High | High | P1 |
| TD02 | Schema tersebar | D01 | High | Medium | P1 |
| TD03 | Mapping hasil ganda | C01 | Medium | Medium | P2 |

## 17. Quick Wins

### QW-001 — Rekonsiliasi dokumentasi blackbox dan agent

**Impact:** Medium. **Effort:** Low. **Risk:** Low.

**Finding:** Laporan historis tidak lagi cocok dengan guard/body cap source; dokumentasi agent belum didukung source lokal.

**Recommendation:** Gunakan inventory fase 0 sebagai baseline baru; tandai fakta, unknown dan scope fitur secara eksplisit. Jangan mengulang klaim audit lama sebagai temuan baru.

## 18. Strategic Improvements

Recreate Rust adalah arah yang dipilih pengguna, bukan kesimpulan bahwa Python tidak dapat diperbaiki. Gunakan modular monolith, database baru terisolasi, satu jalur persistensi, durable jobs, contract tests dan cutover terencana. Rincian di [rencana implementasi](docs/migration/implementation-plan.md).

## 19. Prioritized Roadmap

### P0 — Critical

Tidak ada yang terkonfirmasi dalam assessment terbatas. Exposure live dapat mengubah prioritas setelah diverifikasi.

### P1 — High

- FIX-01/S01/P01: network policy + bounded response. Impact High, effort High, dependensi TDS, regression risk Medium; target internal harus allowlist.
- FIX-02/S02/I01: config secret DTO dan commit-before-publish. Impact High, effort Medium, dependensi auth/config, regression risk Medium pada UI.
- FIX-03/A02/I02: transaksi hasil dan sender lease. Impact High, effort High, dependensi schema/checker, regression risk High; crash/duplicate test wajib.
- FIX-04/A01: durable schedule/job. Impact High, effort High, dependensi G4, regression risk High; catch-up/restart test.
- FIX-05/S03: config auth aman dan kompatibilitas akun. Impact High, effort Medium, dependensi fondasi, regression risk High pada login; hash migration fixture.
- FIX-06/D01/T01: schema/import/restore. Impact High, effort High, dependensi inventory, regression risk High; snapshot rehearsal.

### P2 — Medium

- FIX-07/C01: mapping history satu jalur. Impact Medium, effort Medium, dependensi model result, risk Medium; field parity.
- FIX-08/GAP-01/GAP-02: agent protocol dan action ack. Impact High, effort High, dependensi scope agent, risk High untuk filesystem; pilot detection-first.
- FIX-09: frontend typed API dan repeatable build. Impact Medium, effort Medium, dependensi API, risk Medium; build/browser checks.

### P3 — Low

- FIX-10: scale/process separation hanya jika benchmark membuktikan perlu. Effort dan impact TBD, dependensi profiling, risiko arsitektur dihindari dengan menunda sampai ada bukti.

## 20. Recommended Next Actions

1. Fase 0: inventory endpoint/consumer dan schema; cek lokasi agent eksternal.
2. Reproduce test baseline tanpa akses DB produksi atau pengiriman Telegram.
3. Susun TDS dan parameter operasional, lalu buat proyek Rust terpisah.
4. Bangun dan verifikasi tiap gerbang pada rencana implementasi sebelum cutover.

## 21. Overall Score

| Dimension | Score |
|---|---|
| Architecture | Insufficient Evidence |
| Code Quality | Insufficient Evidence |
| Security | Insufficient Evidence |
| Performance | Insufficient Evidence |
| Testing | Insufficient Evidence |
| Maintainability | Insufficient Evidence |
| Scalability | Insufficient Evidence |
| Observability | Insufficient Evidence |
| Documentation | Insufficient Evidence |
| Developer Experience | Insufficient Evidence |

## 22. Audit Limitations

Pemeriksaan statis dipilih untuk mendukung rencana, bukan full security/codebase audit. Tidak menjalankan app/tests, tidak membaca secrets aktif, tidak mengecek DB aktif, data produksi, deployment, advisory, CI provider, traffic atau kapasitas server. Tidak semua query, handler, frontend component dan fitur diperiksa mendalam. Counts test bukan ukuran coverage. Kesimpulan runtime dan severity produksi memerlukan validasi lanjut. Source aplikasi tidak diubah; hanya dokumentasi ditambah dan tautan README diperbarui.
