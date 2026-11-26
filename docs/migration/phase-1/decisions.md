# Architectural Decision Records — Fase 1

> **Document Type:** ADR / Decision Ledger
> **Status:** In Review — keputusan desain untuk implementasi bertahap
> **Owner:** Pengembang NetWatch
> **Last Updated:** 2026-11-26
> **Related Documents:** [TDS](technical-design-specification.md), [G1](README.md), [API](api-design.md), [Data](scheduler-and-data-design.md), [Network](network-and-security-design.md), [Migrasi](migration-and-rollback-design.md)

Desain ini belum diimplementasikan. Input pengguna dibedakan dari pilihan rekayasa. Perubahan perilaku harus masuk test matrix dan API migration map; snapshot lama tidak dijadikan alasan mempertahankan bug.

## Input pengguna

- Proyek tujuan `App-Mon-Rust`; baseline hub `8d7cb4a` dan agent `f5fb569`.
- 50 domain, interval60 detik, host2vCPU/4GB/100GB; downtime maksimal24jam.
- Ada target internal/private. Gunakan allowlist admin; CIDR, hostname dan port aktual menyusul.
- BackupDB tersedia menurut pengguna; reset/restore database dapat diterima. Timestamp backup dan delta sesudah backup yang harus dipertahankan belum ditetapkan. Ini bukan klaim RPO nol atau tindakan penghapusan pada Fase1.
- Minta konfirmasi setelah setiap fase. Persetujuan Fase1 belum memulai Fase2.

## ADR-001 — Modular monolith dan stack

**Keputusan:** Rust/Axum/Tokio/SQLx, PostgreSQL/TimescaleDB, React existing dan Compose/Nginx. Satu crate backend dan satu proses executor pada fondasi. Module biasa; crate agent ditambah saat fase9.

**Alternatif:** microservices, broker atau service cache dari awal.

**Alasan dan konsekuensi:** skala50domain belum membuktikan kebutuhan service tambahan. SQL transaction cukup untuk antrean durable. Multi-process perlu koordinasi resource sebelum diaktifkan. Versi dikunci melalui compatibility build fase2.

## ADR-002 — Antrean durable dan transaksi hasil

**Keputusan:** ordinary PostgreSQL `jobs` menjadi envelope bersama monitoring, security, backup, report dan alert asynchronous. Parent bulk mempunyai status turunan dari child, bukan worker/status tersendiri. Domain lease/sequence hanya pada monitoring child. History, latest, incident, alert state, outbox dan penyelesaian check berubah dalam satu transaksi.

**Alternatif:** fire-and-forget task, transaksi terpisah, atau broker baru.

**Konsekuensi:** accepted berarti admission committed. Fencing melindungi write lama; efek HTTP/Telegram tidak dijanjikan exactly-once. Dedup logical result di ordinary ledger, bukan UNIQUE(job_id) yang melanggar partition key hypertable. Referensi: [PG16 SELECT](https://www.postgresql.org/docs/16/sql-select.html), [Timescale unique indexes](https://www.tigerdata.com/docs/build/performance-optimization/hypertables-and-unique-indexes).

## ADR-003 — Koneksi terikat alamat tervalidasi

**Keputusan:** per hop resolve semua alamat, cek binding host+CIDR+port+scheme, pilih satu IP per attempt, pertahankan hostname/SNI. Matikan system proxy, automatic redirect/retry dan idle pool pada client probe awal. HTTPS verified default; metadata diagnostic unverified tidak dipakai untuk content fetch.

**Alternatif:** hanya validasi IP literal sebelum request default.

**Konsekuensi:** internal target membutuhkan policy admin aktual. Retry, redirect dan dial masuk batas resource yang sama. Primitives [Reqwest](https://docs.rs/reqwest/latest/reqwest/struct.ClientBuilder.html) tetap memerlukan policy dan test aplikasi.

## ADR-004 — API adapter dan batas admission

**Keputusan:** pertahankan safe reads, gunakan POST jobs dan GET job status. Legacy single-check menunggu maksimal20s lalu202 bila belum committed. Global100 nonterminal rows;20 top-level manual submissions;2 manual aktif dalam8 monitoring slots. Bulk50 membutuhkan51 global rows dan1 manual submission, diterima atomik atau ditolak utuh.

**Konsekuensi:** React perlu handling202, polling/idempotency, secret configured markers dan PATCH WebShield yang benar. Seluruh69 operasi memiliki keputusan eksplisit. Deprecation tidak berarti tanggal penghapusan otomatis.

## ADR-005 — SLA dan data tidak diketahui

**Keputusan:** `uptime_pct` tetap known-sample ratio; no-data null. Tambahkan time availability dan coverage terpisah. Bulan Asia/Jakarta dikonversi ke UTC half-open. Known-state berlaku maksimal2interval lalu unknown; pause dikeluarkan dari eligible time. Incident hanya recovery pada known_up. Rumus MTTR/MTBF dan clipping mengikuti TDS.

**Konsekuensi:** overlap incident, no-data, percentile dan timezone dapat mengubah angka legacy secara sengaja. Report/UI mencantumkan metode dan completeness. Data resolusi yang sudah hilang tidak menghasilkan angka exact palsu.

## ADR-006 — Identitas aktif, secret dan hash rollback

**Keputusan:** validasi JWT dan current account/role/auth revision pada setiap request. Bcrypt lama tetap terbaca; automatic Argon2id switch ditunda sampai rollback window ditutup, kecuali verifier Python compatible sudah diuji. Secret konfigurasi terenkripsi dengan master key terpisah dan write-only API.

**Konsekuensi:** DB auth check merupakan bagian availability. Password create/change juga harus kompatibel selama window. Tidak ada admin/secret default production atau credential plaintext pada generic job.

## ADR-007 — Restore backup ke database baru

**Keputusan:** dukung restore dari backup yang dipilih pengguna setelah diverifikasi. Final snapshot tersedia bila data terbaru ingin dibawa. Writer lama berhenti sebelum writer baru aktif; outbox di-review agar tidak terkirim ulang tanpa keputusan.

**Konsekuensi:** catat restore point dan delta yang tidak dipindahkan. Batas downtime24jam termasuk cadangan rollback. Sesudah Rust menerima write, rollback memerlukan rekonsiliasi delta atau penerimaan kehilangan data tertentu. Keberadaan backup tidak membuktikan RPO nol/restorability.

## ADR-008 — Agent versi2 dan capability nyata

**Keputusan:** scoped key, eventUUID+digest, ack setelah commit, manifest rule known-good, serta spool durable berbatas ukuran. Perbaiki mismatch registrasi/rules/YARA dari source Python. Quarantine ditolak sebelum command, hash guard, acknowledgement dan restore diuji.

**Konsekuensi:** YARA-X memerlukan compile corpus/output parity. PHP AST dan ML membutuhkan spike serta corpus/model terpercaya. Capability harus menyebut analyzer aktif; yang tidak tersedia dinyatakan unsupported/unknown, bukan clean. Fitur agent produksi wajib diport atau mendapat keputusan de-scope tersendiri sebelum G10.

## ADR-009 — Resource budget dan overload

**Keputusan:** monitoring8 logical slots, target outbound16 dengan low-priority shared4, network20s, commit5s, lease45s, renewal10s, maksimal2claims/job dan2attempts/probe, satu DB pool10. Phase offset domain menyebarkan due time steady-state.

**Konsekuensi:** meanservice6s adalah kandidat profil, bukan hasil benchmark. Semua target menghabiskan20s memberi upper bound24checks/min sebelum overhead commit; bila setiap commit5s juga menahan slot, batasnya19,2/min. Profil ini harus degraded untuk beban50/min. Budget RAM menyesuaikan MemTotal nyata;4GB tidak otomatis4096MiB.

## ADR-010 — Retensi tanpa kehilangan dedup identity

**Keputusan:** automatic purge off selama import. Raw30hari dan aggregate/lifecycle/incident400hari merupakan proposal setelah data/storage disepakati. Ledger atau compact tombstone bertahan selama namespace masih dapat replay.

**Konsekuensi:** memotong raw history tidak boleh mengaktifkan ulang job lama. Ukuran ledger diukur; budget database30GB bukan izin membuang data import tanpa keputusan. Data historis yang tidak lagi cukup untuk laporan diberi completeness parsial.

## Keputusan tertunda

| ID | Keputusan | Default sementara | Batas waktu |
|---|---|---|---|
| PD-01 | Backup timestamp/format/size/restorability dan accepted delta | Restore verified backup ke DB baru | Sebelum importer/rehearsal/cutover |
| PD-02 | CIDR/hostname/port dan customCA aktual | Internal blocked sampai policy diisi | Sebelum target nyata |
| PD-03 | OS/arsitektur, agent count/churn/corpus/model | Linux candidate, capability eksplisit | Sebelum G9 |
| PD-04 | Key provisioning, operator dan rollback window | Tidak ada default credential | Sebelum shared pilot/production |
| PD-05 | Final SLO dan retensi | Budget kandidat, purge off | Setelah benchmark, sebelum G10 |
| PD-06 | PDF renderer, PHP AST dan ML compatibility | Spike pada fase fitur, unsupported eksplisit | Sebelum parity gate fitur |

Tidak perlu mengirim secret melalui chat untuk melengkapi ledger. Parameter diisi pada fase yang memerlukannya; fondasi lokal dapat dimulai setelah konfirmasi hasil Fase1.
