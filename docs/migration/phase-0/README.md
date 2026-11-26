# Fase 0 — Baseline dan Inventaris NetWatch

> **Document Type:** Phase Completion Report / Documentation Index
> **Status:** G0 selesai untuk baseline source dan pengujian terisolasi; menunggu konfirmasi Fase 1
> **Owner:** Pengembang NetWatch
> **Last Updated:** 2026-11-26
> **Related Documents:** [Rencana implementasi](../implementation-plan.md), [Indeks migrasi](../README.md), [Profil operasional](operational-profile.md)

## Hasil yang dapat ditinjau

| Area | Hasil | Bukti |
|---|---|---|
| Sistem existing | Stack, lifecycle, data flow, semantics dan batas observasi | [existing-system.md](existing-system.md) |
| Fitur | 45 fitur/alur; 15 port, 30 ubah | [feature-parity.csv](feature-parity.csv) |
| Endpoint | 69 app handlers/59 paths; 5 framework/conditional surfaces dicatat terpisah | [endpoint-inventory.csv](endpoint-inventory.csv) |
| API | OpenAPI source beserta role, consumer, params dan schema; 54 route cocok dengan consumer statis | [api-contract.yaml](api-contract.yaml) |
| Schema generation | Semua 69 app operation cocok; `/metrics` menambah satu operation/path pada lingkungan terisolasi | [runtime schema](evidence/openapi-runtime.json), [comparison](evidence/openapi-comparison.json) |
| Database | 15 tabel, 161 kolom, 4 FK, 13 deklarasi index, 52 config keys, 2 CAGG | [database-baseline.md](database-baseline.md), [inventory](database-inventory.json) |
| Existing test | 116 passed, 0 failed/error/skipped; 25,52 detik; 2 pytest summary warnings | [baseline-test-results.md](baseline-test-results.md) |
| Fixture | 39 skenario sintetis; 19 observasi replay dieksekusi | [fixture catalogue](fixtures/README.md), [observations](evidence/fixture-observations.json) |
| Agent | Source Python eksternal diperiksa pada commit f5fb569; 23 file/16 Python; protocol mismatch tercatat | [agent-baseline.md](agent-baseline.md) |
| Kapasitas | 50 domain/60 detik, 2 vCPU/4 GB/100 GB, downtime<=24 jam | [operational-profile.md](operational-profile.md) |
| Identitas source | Commit dan hash; aplikasi/source tests existing tidak diubah | [manifest](evidence/source-manifest.json) |

`api-contract.yaml` memakai sintaks JSON yang valid sebagai YAML 1.2. Snapshot tersebut adalah baseline current behavior, bukan kontrak Rust final. `evidence/openapi-runtime.json` berasal dari `app.openapi()` tanpa lifespan, server atau DB connection, bukan capture HTTP produksi.

## Checklist Fase 0 dan G0

| Requirement | Status | Catatan |
|---|---|---|
| Commit/config names/topologi/lifecycle dicatat | Selesai | Values secret aktif tidak dibaca/disalin |
| Semua route source mendapat entry | Selesai | 69 handler diverifikasi silang dengan schema generation |
| Semua tabel source mendapat entry | Selesai | Model + startup DDL + SQL migration; live catalog unknown |
| Consumer frontend dan role dipetakan | Selesai dalam batas source | 54 matched; sisanya eksplisit tidak ditemukan/bukan UI consumer |
| Test baseline dapat direproduksi atau blocker tercatat | Selesai | Existing116pass; Docker/Timescale runtime blocker terpisah |
| HTTP/TLS/SLA semantics dicatat | Selesai | Legacy vs desired behavior tidak dicampur |
| Fixture sintetis dikumpulkan | Selesai | PDF input collected, belum render; Telegram mocked |
| Source agent dan kapasitas dikonfirmasi | Selesai | External repo inspected; user capacity/downtime recorded |
| Unknown operasional ditandai | Selesai sebagai unknown | RPO, live DB, dataset/file workload dan OS TBD |
| Bukti runtime produksi tidak diklaim dari source | Selesai | Evidence categories dan limitations eksplisit |

G0 dapat diteruskan ke desain karena syarat inventory, test baseline dan unknown ledger tersedia. **Ini bukan acceptance production readiness.** Live schema/snapshot comparison tetap wajib sebelum schema importer dibekukan dan rehearsal dijalankan. Tidak ada production DB, Rust backend, service agent atau Docker daemon baru yang diaktifkan.

## Temuan yang harus dibawa ke Fase 1

1. **Konsistensi data:** history, incident dan outbox melalui transaksi berbeda; manual/scheduled mapping tidak sama. Hindari sukses sebelum hasil durable.
2. **Jadwal:** due time dan batch scan state masih di memori; restart/overlap perlu kontrak job dan recovery.
3. **Network/secret:** policy monitoring tidak mengikat DNS/redirect ke koneksi aktual; config response memuat model field secret. Exposure deployment belum diuji.
4. **SLA:** sample-based uptime, no-data=0, incident start-only period filter dan perbedaan asumsi timezone perlu keputusan kompatibilitas eksplisit.
5. **UI:** method/path action WebShield salah; frontend PUT berbeda dari backend PATCH `/action`. Status 'quarantined' baru status DB.
6. **Agent:** registration auth/key, heartbeat fields, YARA result shape dan rules sync berbeda dari hub; tidak ada spool/ack/command workflow yang ditemukan. Jangan mengasumsikan parity cukup hanya mengganti bahasa.
7. **Schema:** PK Timescale, timestamp, role legacy, default/nullability dan retensi memiliki sumber deklarasi yang berbeda. Wajib reconcile snapshot nyata.

Detail evidence dan confidence berada pada dokumen masing-masing; tidak semua observasi statis telah direproduksi runtime.

## REA: pemakaian skill dan batas tool

Skill yang dipilih pengguna dibaca dari `/Users/yodhi/.codex/plugins/cache/rea/rea/6.10.1/skills/reverse-engineer-anything/SKILL.md`. Instruksinya: “For ordinary analysis of a complete source repository, use normal repository tools and do not run REA readiness or provider commands.” Fase 0 mengikuti routing ini dan parallel scope source yang disarankan skill.

Tidak ada REA MCP tool yang diiklankan dalam sesi aktif dan `rea` CLI tidak ditemukan di PATH. Tidak ada setup/doctor/provider/install REA dijalankan, karena analisis source lengkap tidak membutuhkannya. Bukti yang disimpan adalah Git/AST/source, pytest, fixture replay dan schema generation, **bukan REA Evidence ID atau runtime capture REA**. Jika nanti ada kebutuhan capture live/package yang memerlukan REA, koneksi tersebut harus tersedia dan hasilnya dicatat terpisah.

## Unknown ledger

| ID | Pertanyaan | Status / tindak lanjut |
|---|---|---|
| U01 | Schema dan data actual deployment | Belum ada snapshot; bandingkan sebelum importer; jangan hubungkan test ke DB produksi |
| U02 | PostgreSQL/Timescale runtime | Docker daemon unavailable; test dedicated DB akan diperlukan pada fondasi/integration |
| U03 | Kehilangan data yang diterima (RPO) | Belum ditentukan; downtime24h tidak mengizinkan kehilangan data24h |
| U04 | Target internal/allowlist dan OS server | Belum ditentukan; keputusan desain dan packaging |
| U05 | Jumlah agent/file count/churn/ukuran maksimum | Belum ditentukan; budget agent dan load profile |
| U06 | Rule/ML corpus dan artefak trained model | Source scaffold tersedia; akurasi dan trust belum terbukti |
| U07 | Browser/PDF/realTLS/full agent runtime | Belum dieksekusi; fase terkait menyediakan test end-to-end |
| U08 | Live security exposure dan operational ownership | Belum diuji/ditetapkan; bukan klaim produksi aman |

## Kontrol lanjut per fase

Permintaan pengguna mewajibkan konfirmasi setelah setiap fase. Fase 0 adalah satu-satunya fase yang dikerjakan pada checkpoint ini. Fase 1 akan menyusun TDS, kontrak scheduler/transaksi/network, budget server dan keputusan migrasi berdasarkan baseline; **belum dimulai**. Pekerjaan berikutnya menunggu konfirmasi pengguna, bukan otomatis dilanjutkan karena test hijau.
