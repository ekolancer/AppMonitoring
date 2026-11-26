# Istilah Desain

> **Document Type:** Glossary
> **Status:** In Review
> **Owner:** Pengembang NetWatch
> **Last Updated:** 2026-11-26
> **Related Documents:** [Indeks](README.md), [TDS](technical-design-specification.md)

| Istilah | Makna dalam proyek |
|---|---|
| TDS | Technical Design Specification: rancangan yang menjadi acuan implementasi |
| ADR | Architectural Decision Record: pilihan teknis, alasan, alternatif dan konsekuensi |
| DTO | Data Transfer Object: bentuk data pada batas API/modul, terpisah dari tabel DB |
| RBAC | Role-Based Access Control: izin berdasarkan role yang divalidasi server |
| Durable / committed | Perubahan sudah berhasil commit DB; bukan hanya ada di memori proses |
| Admission | Penerimaan pekerjaan setelah izin, input dan kapasitas lolos serta job committed |
| Logical job | Satu pekerjaan beridentitas tetap; dapat memiliki beberapa ownership attempts |
| Parent / child | Job bulk induk dan pekerjaan per target; status induk dihitung dari anak |
| Idempotency | Mengulangi logical request yang sama tidak menghasilkan efek tersimpan baru |
| Lease | Hak menjalankan job yang memiliki batas waktu dan dapat dipulihkan setelah expiry |
| Fencing token | Nomor ownership yang membuat worker pemilik lama tidak dapat commit |
| Generation | Versi lifecycle domain; membedakan hasil sebelum dan sesudah pause/re-add/policy change |
| Monotonic clock | Timer elapsed yang tidak berubah oleh koreksi jam kalender sistem |
| Catch-up coalescing | Banyak jadwal terlewat diringkas menjadi satu slot terbaru, bukan replay semua |
| Outbox | Antrean pesan dalam DB yang diisi bersama transaksi state dan dikirim kemudian |
| Tombstone | Jejak identitas minimal setelah data lengkap dipangkas agar replay lama tetap dikenali |
| CAGG | Continuous aggregate TimescaleDB: ringkasan count/sum per time bucket |
| Half-open interval | Rentang `[start,end)`: start termasuk, end tidak, agar boundary tidak dihitung ganda |
| SLA | Metrik availability/incident untuk pelaporan; bukan janji kontraktual baru dalam desain ini |
| Coverage | Bagian waktu eligible yang memiliki status up/down diketahui, tidak unknown |
| MTTR / MTBF | Rata-rata waktu perbaikan / waktu sehat antara failure; rumus proyek dinyatakan di TDS |
| SLO | Service Level Objective: target performa yang hendak diuji; bukan hasil benchmark |
| RPO | Recovery Point Objective: batas titik/usia data yang dapat hilang saat pemulihan |
| RTO | Recovery Time Objective: sasaran waktu memulihkan layanan; berbeda dari usia backup |
| CIDR | Notasi rentang alamat IP untuk allowlist jaringan |
| SSRF | Server-Side Request Forgery: request server diarahkan ke target yang tidak diizinkan |
| DNS rebinding | Nama domain memberi jawaban IP berbeda sehingga validasi terpisah dapat dilewati |
| SNI | Server Name Indication: hostname saat handshake TLS walau koneksi memakai IP terpilih |
| AEAD | Authenticated Encryption with Associated Data: enkripsi yang memeriksa integritas dan context |
| Spool | Antrean lokal agent untuk menyimpan event saat hub tidak tersedia |
| Cutover | Perpindahan writer dan traffic aktif dari versi lama ke versi baru |
| Rehearsal | Latihan migrasi/pemulihan pada salinan data disposable sebelum produksi |
