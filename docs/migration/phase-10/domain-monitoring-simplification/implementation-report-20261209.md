# Implementasi monitoring BNPB — 9 Desember 2026

Status: implementasi dan paket update dev siap; verifikasi Ubuntu/private target serta penerimaan G10 belum selesai. Fase 11 belum dimulai.

## Perubahan

Konfigurasi admin mendapat field opsional `network_policy.domain_suffix_allowlist`, berupa array object `{ "root": "bnpb.go.id" }`. Root harus berupa hostname kanonis, bukan URL/IP, tidak duplikat, maksimal 32 root; field tidak dikenal ditolak. Schema lama `private_target_allowlist` tetap diterima. Default umum sengaja mempertahankan representasi lama tanpa field suffix agar snapshot sebelum aktivasi dapat dibaca kembali oleh image lama. Paket updater mengaktifkan BNPB secara eksplisit.

Validator mencocokkan batas label DNS setelah canonicalization. Root/subdomain BNPB boleh memakai IP publik, IPv4 RFC1918 atau IPv6 ULA hasil DNS pada pasangan HTTP80/HTTPS443. IPv4-mapped IPv6 dinormalisasi; loopback, metadata/link-local, unspecified, multicast dan rentang khusus tidak mendapatkan izin dari suffix. IP literal/domain pengecoh tidak mendapat izin BNPB. Allowlist host/CIDR existing tetap tersedia.

Resolver, pinning koneksi, deadline, batas 64 jawaban, body cap dan batas redirect existing dipertahankan. Setiap hop divalidasi kembali; domain luar BNPB tidak mewarisi izin private. HTTP fallback dan redirect HTTPS→HTTP ke root yang diizinkan dapat berjalan tanpa pengaturan per-domain. Sertifikat HTTPS tetap diverifikasi; fallback HTTP tidak membuat observasi TLS gagal terlihat verified. Scanner tetap memakai validator bersama dan daftar port operasinya; suffix tidak membuka port lain otomatis.

UI konfigurasi menampilkan izin BNPB dengan checkbox dan ringkasan “Domain BNPB diizinkan, termasuk IP internal”. JSON host/CIDR berada pada pengaturan lanjutan. Pesan DNS/policy/TLS/timeout/koneksi dibedakan. Data stale/tanpa hasil tidak diberi label Pinging. Gaya komponen existing dipertahankan; tidak ada redesign.

CLI offline `dev-network-policy` memakai transaksi persistensi yang sama dengan API admin: validasi konfigurasi, pemeriksaan revisi, audit, generation/lifecycle, commit sebelum publish. Updater membuat backup, menyimpan image/compose/manifest/kebijakan sebelumnya, lalu mengaktifkan BNPB. Enable idempotent tidak menambah revisi bila aturan sudah sama. Rollback memulihkan kebijakan lewat image baru sebelum menghidupkan image lama, serta menolak revisi yang berubah setelah update. Tidak ada perubahan schema database, interval, runtime key, kredensial atau pengaktifan Telegram/outbox impor.

File utama: `backend/src/{network,configuration,main}.rs`, tes konfigurasi/network, `frontend/netwatch-ui/src/components/{MonitorRow,modals/ConfigModal}.jsx`, helper/detail, serta `deploy/dev/domain-monitoring-{update,evidence}.py`. Perbaikan tambahan hanya teardown `backend/tests/migration_shadow.rs`: FORCE drop pada database fixture unik yang dibuat tes sendiri, untuk menutup race sesi PostgreSQL setelah pool close.

## Pengujian lokal

Host macOS ARM64; backend/image runtime Linux AMD64 melalui emulasi Docker. TimescaleDB disposable berjalan ARM64. Ini bukan hasil native Ubuntu AMD64, uji kapasitas 50 domain/60 detik, atau penerimaan produksi.

| Pemeriksaan | Hasil | Bukti |
|---|---|---|
| Backend unit/kontrak tanpa database | 81 lulus | [unit-tests.log](evidence/unit-tests.log) |
| Library database dan konfigurasi | 17 + 2 lulus | [database-library-config.log](evidence/database-library-config.log) |
| Integrasi auth/alerts/history/import/stream/shadow/monitoring/budget | 13 lulus pada eksekusi akhir per-suite | [integration](evidence/database-integration.log), [shadow/monitoring akhir](evidence/database-shadow-monitoring.log), [budget akhir](evidence/database-commit-budget.log) |
| Migrasi pada database kosong | 1 lulus; total 33 tes database | [database-foundation.log](evidence/database-foundation.log) |
| Rust fmt / Clippy seluruh target backend | Lulus; Clippy `-D warnings` | [clippy.log](evidence/clippy.log) |
| Frontend kontrak | 15 lulus | [frontend-checks.json](evidence/frontend-checks.json) |
| ESLint graph frontend aktif | 45 file, nol error/warning | [pilot-eslint.json](evidence/pilot-eslint.json) |
| Build frontend/backend AMD64 | Lulus; Vite tetap memberi warning chunk >500 KB | [frontend](evidence/frontend-build.log), [backend](evidence/backend-build.log) |
| Smoke API instalasi sintetis | 31/31, termasuk recheck terminal, histori, SLA, raw/hourly dan ekspor | [api-smoke.json](evidence/api-smoke.json) |
| Browser konfigurasi dan timeline | Login, checkbox aktif, allowlist lama terlihat, histori/timeline maju; mobile dan desktop dirender | [browser-smoke.json](evidence/browser-smoke.json), [mobile](evidence/config-mobile.png), [desktop](evidence/config-desktop.png) |
| Empat PDF | Empat halaman A4 dirender/diperiksa, tidak terpotong; monitoring/SLA berisi sampel baru, SSL/WebShield kosong sesuai fixture | [monitor](evidence/monitor.pdf), [SLA](evidence/sla.pdf), [SSL](evidence/ssl.pdf), [WebShield](evidence/webshield.pdf) |
| Restore drill | 35 tabel cocok count/checksum; sequence dan audit lulus; database aktif tidak diganti | [restore-drill.log](evidence/restore-drill.log) |

Tes jaringan baru mencakup root, subdomain bertingkat, huruf besar/trailing dot, domain pengecoh, kredensial URL, IP private IPv4/IPv6/mapped, alamat khusus, DNS kosong/berlebih, pergantian DNS, rebinding, HTTP fallback, pinning, redirect BNPB→BNPB dan penolakan redirect private keluar BNPB. Fixture mengarahkan socket lokal hanya pada build test; validator produksi tidak dilonggarkan. Regresi existing juga menguji TLS, timeout, body/decompression cap, concurrency/permit, security scanner dan blackbox pada target sintetis.

Percobaan gagal tidak disembunyikan. Percobaan awal memakai hostname database alih-alih localhost, padahal guard beberapa tes mensyaratkan localhost. Fixture tes konfigurasi juga awalnya memakai revisi nol. Pengulangan shadow lolos assertions replay tetapi sempat gagal cleanup `55006`; teardown diperbaiki dan tes lulus kembali. Pengulangan commit-budget kemudian bertabrakan dengan nama domain fixture tetap karena database yang sama dipakai ulang; empat tes lulus pada database baru. Log integrasi memuat kegagalan cleanup terdahulu dan dituntaskan oleh log akhir terpisah di tabel. Tidak ada bypass assertion fungsional. Fontconfig Poppler sempat tidak mempunyai cache writable; render akhir memakai konfigurasi/cache di `/private/tmp`.

## Rehearsal updater dan domain nyata

Rehearsal memakai instalasi sintetis `/private/tmp/appmon-bnpb-rehearsal`, bukan volume dev existing pengguna. Script updater adalah file paket yang sama. Wrapper test hanya mengganti project Docker `appmon-dev` menjadi `appmon-bnpb-rehearsal`, dan URL readiness installer fixture menjadi port 3423. Data/kunci pengguna tidak diimpor. Ini menguji alur updater/backup/rollback, bukan migrasi ulang backup 570.670 baris.

- Backup sebelum update: 204.671 byte. Revisi 2→3; entri legacy `legacy.example:8443` dan secret terenkripsi tetap ada. Bukti: [update-rehearsal.log](evidence/update-rehearsal.log), tes database, smoke fingerprint key.
- Root nyata `bnpb.go.id` di dev lokal mengembalikan HTTP200 dan TLS verified. Baseline dikumpulkan **9 Desember 2026 06:20:36 WIB**. Slot scheduler **06:21:28** dan **06:22:28 WIB** setelah baseline selesai dengan observasi online baru; recheck manual **06:22:15 WIB** juga tersimpan. [Baseline](evidence/scheduler-baseline.json), [dua siklus](evidence/scheduler-two-cycles.json). Ini bukti root publik dari jaringan lokal; akses private BNPB nyata di Ubuntu belum dibuktikan.
- API raw mempunyai satu bucket lengkap untuk observasi tersedia; hourly satu bucket dengan status parsial. Tidak dinyatakan sebagai coverage SLA penuh atau finalisasi bucket historis.
- Rollback 3→4 memulihkan policy lama persis dan kedua image SMOKEFIX; readiness old image kembali ready. Kunci tidak berubah dan enam baris histori baru tetap ada. [rollback-rehearsal.log](evidence/rollback-rehearsal.log), [preservation.json](evidence/preservation.json).
- Tidak ada scan/blackbox pada domain nyata. WebShield sintetis kosong; agent nyata tidak diuji. Tidak ada Telegram nyata dikirim.

## Paket konkret

Arsip offline dan sidecar berada pada `artifacts/dev-install/appmon-dev-bnpb-20261209.tar.gz` dan `.sha256`. [Verifikasi paket](evidence/package-verification.json): 196.044.905 byte, SHA256 `2a167e25c2bcf4c16c0a0b4f44914fa0b694e7da2a91caa353acf96387b4f322`. Manifest internal memverifikasi image tar, updater, collector evidence, build metadata dan panduan. `build.json` merekam commit dasar dan SHA256 source working tree; perubahan tidak di-commit oleh sesi ini. Paket tidak berisi runtime.env, key, backup/data pengguna atau source backup.

| Image Linux AMD64 | ID |
|---|---|
| Backend | `sha256:02c1f72fe2c47c7cbfb44133cb37d8a25936ffec9affe1e25464a4dd89ac2ee1` |
| Frontend | `sha256:d5bd26509037d28ce2cacaa859ea0c3248d00f0a96d088cc37c9a65b6d8205fe` |

[Command Ubuntu dan rollback](JALANKAN-UPDATE.md) menjelaskan perluasan izin yang diterapkan. Collector evidence bersifat read-only, tidak membuat job/scan/izin baru; pembandingan memerlukan dua slot scheduled berbeda dengan sampel online setelah baseline. File evidence operasional berisi hostname/policy internal dan dibuat 0600. Jika aktivasi dilakukan melalui browser, konfirmasi tetap diperlukan tepat sebelum penyimpanan perluasan izin.

## Rekonsiliasi G10 dan pekerjaan berikutnya

| Item | Bukti lokal | Status Ubuntu/G10 |
|---|---|---|
| Root/subdomain tanpa host/CIDR | Unit/fixture, konfigurasi UI; root nyata lewat API | Tambah domain melalui UI Ubuntu masih perlu |
| BNPB private dan IP berubah | Fixture DNS/HTTP private, mapped/ULA, pinning | Target private nyata belum diuji |
| Recheck/scheduler dan timestamp | Root nyata online, dua slot + manual | Dua siklus pada Ubuntu masih perlu |
| Domain pengecoh, alamat khusus, redirect/port | Unit/integrasi dan regresi security fixture | Cek operasional target/port terotorisasi saja |
| Config legacy/revisi/audit/idempotence/rollback | Tes DB dan updater/rollback image nyata lokal | Jalankan updater/rollback review di Ubuntu |
| Histori/SLA/timeline/PDF | Sampel baru lokal, raw lengkap untuk observasi; hourly parsial | Seluruh domain dan bucket Ubuntu masih perlu |
| Data/key/outbox impor | Key/histori lokal retained, import/shadow regression lulus | Rekonsiliasi backup pengguna di Ubuntu masih perlu |
| Kapasitas/agent/operasi | Profil BACKUPGUARD terdahulu hanya referensi | Kandidat baru belum lulus G10 |

Perubahan berada pada jalur koneksi bersama monitoring/security. Sebelum G10, ulangi setidaknya profil monitoring 50 domain/60 detik, mixed monitoring/security (permit/concurrency, slow DNS/TLS/body) dan restart/backup/restore pada kandidat baru di Ubuntu, lalu rekonsiliasi gate penuh existing. Perubahan ini tidak menyentuh agent protocol, tetapi penerimaan agent nyata yang masih terbuka tetap wajib. Hasil BACKUPGUARD lama tidak otomatis mengesahkan image baru. Produksi tidak diakses; Fase 11 menunggu G10 dan konfirmasi pengguna.
