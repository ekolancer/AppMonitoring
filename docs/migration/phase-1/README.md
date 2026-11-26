# Fase 1 — Technical Design dan Kontrak Operasional

> **Document Type:** Phase Completion Report / Documentation Index
> **Status:** G1 dokumen desain selesai untuk ditinjau; menunggu konfirmasi Fase2
> **Owner:** Pengembang NetWatch; owner operasional TBD
> **Last Updated:** 2026-11-26
> **Related Documents:** [Rencana per fase](../implementation-plan.md), [Baseline G0](../phase-0/README.md)

## Hasil Fase1

| Dokumen | Isi |
|---|---|
| [Istilah desain](glossary.md) | Definisi job, lease, fencing, RPO/RTO, SLA dan istilah lain |
| [Technical Design Specification](technical-design-specification.md) | Requirement, arsitektur, batas modul, tipe observasi, SLA, lifecycle dan UI |
| [Keputusan arsitektur](decisions.md) | 10 ADR, input pengguna dan keputusan tertunda |
| [API design](api-design.md) | DTO, izin,202 jobs, config secret, allowlist dan agentv2 |
| [API migration map](api-migration-map.csv) | Keputusan69/69 operasi existing; phase/role/consumer/side effect |
| [Scheduler dan data](scheduler-and-data-design.md) | Logical schema, claim/fencing, ordering, catch-up, parent bulk, transaksi/outbox |
| [Network dan security](network-and-security-design.md) | Resolved-IP policy, internal allowlist, TLS, secret, auth dan trust boundaries |
| [Capacity profile](capacity-profile.md) | Budget2vCPU/4GB/100GB, normal/degraded load, batas concurrency dan storage |
| [Migrasi dan rollback](migration-and-rollback-design.md) | Backup manifest, restore/import, downtime24jam dan rollback setelah writer baru |
| [Test matrix](test-matrix.csv) | 60 test planned, terhubung13 requirement; bukan hasil eksekusi test Rust |
| [Feature traceability](feature-traceability.csv) | Seluruh45 fitur baseline dipetakan ke requirement, desain, fase dan acceptance tests |
| [Design constraints](design-constraints.json) | Parameter kandidat dalam bentuk machine-readable untuk pemeriksaan silang |
| [Validation evidence](evidence/design-validation.json) | Struktur/link/schema refs/count/math/source preservation; bukan runtime acceptance |

Baca TDS dahulu, lalu modul/API sesuai area implementasi. Dokumen scheduler authoritative untuk logical state/lease; API design untuk wire/status/consumer; capacity untuk budget; migration design untuk restore point dan release gate. Bila ada konflik yang ditemukan saat implementasi, revisi ADR dan seluruh kontrak terkait sebelum menyatakan fase selesai.

## Keputusan yang konkret

- Satu backend Rust modular dan satu executor awal; React dan PostgreSQL/TimescaleDB dipertahankan.
- Antrean biasa di PostgreSQL, accepted hanya setelah commit. Satu transaksi result menyimpan history/latest/incident/alert state/outbox/job completion.
- Bulk50 mempunyai51rows (parent+children), satu top-level manual submission, admission atomik. Parent status diturunkan dari child; tidak punya network worker/status duplikat.
- Delapan logical monitor slots, maksimal2 manual aktif;16 socket probe target dengan manual/security berbagi4. Deadline network20s, commit5s, lease45s, renewal10s, maksimal2claims/job.
- Steady-state due time memakai phase offset. Semua target timeout20s adalah profil degraded; kapasitas network-only maksimum24checks/min, lebih rendah bila commit menahan slot. Tidak menjanjikan freshness60s pada kondisi itu.
- Target internal dikonfirmasi pengguna; allowlist admin terikat host/CIDR/port/scheme dan diperiksa setiap koneksi/redirect.
- Pengguna menerima reset/restore DB karena memiliki backup. Backup terpilih harus diverifikasi; delta sesudah backup dan restore point dicatat, bukan mengasumsikan RPO nol.
- UI menerima202/pending, config secret write-only, role revocation berlaku. Agentv2 memakai event dedup+durable ack. Quarantine tidak dinyatakan berhasil sebelum command/ack diuji.

## Checklist G1

| Kriteria | Bukti desain | Hasil |
|---|---|---|
| Boundary modul dan data/DTO/error jelas | TDS dan API design | Terdefinisi |
| Seluruh endpoint mempunyai keputusan |69unique method/path pada migration map | Terdefinisi |
| Seluruh fitur baseline punya traceability |45feature IDs pada traceability CSV | Terdefinisi |
| Schedule UTC/catch-up/manual/late results | Schema, state machine dan failure matrix | Terdefinisi |
| Atomic commit/lease/fencing dan Timescale constraint | Ordinary ledger + unified jobs + ordering | Terdefinisi |
| SLA unknown/pause/timezone/rounding | TDS, lifecycle data dan tests033–037 | Terdefinisi |
| Internal allowlist dan connection policy | Network design + admin config contract | Dukungan terdefinisi; nilai aktual menyusul |
| Capacity dan degraded behavior | Capacity profile dan constraints JSON | Kandidat; belum benchmark |
| Backup/import/export/rollback saling cocok | Migration design + hash compatibility ADR | Terdefinisi; rehearsal belum dilakukan |
| Tests dan source tidak berubah demi hasil hijau | Evidence source-preservation check | Source lama dipertahankan |

G1 di sini berarti **paket desain siap direview dan menjadi input fondasi**, bukan implementasi lulus test. Tidak menjalankan migration SQL, restore/reset DB, service Rust, scanner agent atau pengiriman Telegram.116 existing test Fase0 tidak direrun untuk perubahan dokumentasi saja; tidak ada test Rust yang diklaim sudah lulus.

## Batas bukti dan keputusan lanjutan

Dukungan private target dan mode backup restore berasal dari jawaban pengguna. CIDR/port aktual, backup file/timestamp/size/restorability, data delta, host OS/arsitektur/MemTotal/free disk, agent workload/corpus, key provisioning dan operator belum ditentukan. Nilai tersebut tidak menghalangi fondasi lokal terisolasi, tetapi menahan koneksi/operasi produksi yang memerlukannya.

Routing skill REA tetap memakai source tools untuk source lengkap. Tidak ada dekompilasi atau Evidence ID/capture runtime REA baru. Library primitives dicek terhadap dokumentasi resmi; seluruh keputusan desain merupakan tanggung jawab aplikasi dan baru dibuktikan pada implementasi. [Indeks referensi](technical-design-specification.md) menautkan source baseline dan dokumen library terkait.

## Checkpoint pengguna

Fase1 selesai untuk review. Fase2 **belum dimulai** dan memerlukan konfirmasi, sesuai instruksi per fase pengguna. Setelah disetujui, fase berikutnya menyiapkan Cargo workspace/backend foundation, konfigurasi, logging/error, DB pool/migration runner, health endpoints, Compose terisolasi dan CI; tidak langsung memigrasikan seluruh modul sekaligus.
