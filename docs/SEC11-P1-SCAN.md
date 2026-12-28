# SEC-11 · Remediasi P1 pada runtime Linux AMD64

28 Desember 2026. Trivy 0.77.0 menggunakan database advisory 01.20 UTC untuk kedua pengukuran. Pemindaian ulang [tiga image lama](SEC11-RUNTIME-SCAN.md) menghasilkan ID image, paket terdampak, advisory dan tingkat keparahan yang sama. Total 124 entri HIGH mewakili 25 CVE unik. Tidak ada pengecualian advisory atau filter `ignore-unfixed`.

## Perubahan dan bukti

- [x] **Preserve** PostgreSQL 16.16, TimescaleDB 2.17.2, migrasi 66, UID 65532 backend dan agent, alat backup PostgreSQL 16, serta YARA 4.5.2 dipertahankan. Instalasi baru, build ulang dan force-recreate lulus. Upgrade dari image hasil remediasi P0 pada volume lama, restart dan rollback memakai salinan tiga volume lulus untuk MFA, histori, domain, konfigurasi, kunci, WebShield, target SLA, insiden dan outbox. Preferensi bertahan setelah restart.
- [x] **Optimize** [Database](../deploy/production/Dockerfile.db) memperbarui busybox, busybox-binsh dan ssl_client ke 1.38.0-r13 serta krb5-libs ke 1.22.5-r0. Timescaledb-tune 0.19.1 dibangun ulang dengan Go 1.27.5. Ketiga paket BusyBox dan lima entri pustaka Go tidak lagi dilaporkan HIGH.
- [x] **Optimize** [Agent](../agent/Dockerfile) dan [backend](../Dockerfile) beralih dari Debian Trixie slim ke Wolfi dengan digest tetap. Ini mengurangi paket runtime dan mengganti dependensi Debian yang belum memiliki FixedVersion pada 116 entri awal. Kandidat libpq-17 17.10-r1 menghasilkan 16 HIGH baru. Kandidat itu ditolak. Backend memakai libpq5 17.12 dari Debian dengan batas minimum 17.11. Dua image akhir bebas temuan HIGH dan CRITICAL menurut pemindaian ini.
- [x] **Extend** [Smoke test](../deploy/ci/check-runtime-image.sh) memeriksa UID, age dan age-keygen, pg_dump dan pg_restore, kompilasi serta pembacaan aturan YARA backend, dan kompilasi YARA-X agent. [Verifikasi Linux](../agent/Dockerfile.verify) menguji salinan biner agent yang identik pada Debian dengan systemd-analyze offline. Pengujian 1.000 file lalu 200 perubahan lulus dalam batas 0,25 CPU dan 256 MiB. Uji ini tidak menjalankan systemd pada host.
- [x] **Pemulihan** [BE-20](../deploy/production/tests/restore-roundtrip-fixture.py) meluluskan backup native, restore satu observasi native dan dua NetWatch termasuk satu terkompresi, interupsi, aktivasi, rollback, audit dan kebijakan jaringan. [SEC-13](../deploy/production/tests/encrypted-backup-fixture.py) menguji age 1.4.0, salinan terenkripsi, penolakan kunci salah atau hilang, modifikasi data, arsip lama, unggahan dan verifikasi sebelum aktivasi.

## Cakupan dan reproduksi

Gunakan [helper pemindaian](../deploy/ci/scan-dependencies.sh) dengan direktori berbeda per image dan cache advisory yang sama. Periksa inventaris OS, EOSL, HIGH dan CRITICAL pada JSON. Label before-* mengacu ke pengukuran awal, scan-release ke backend uji restore dan upgrade. Pemindaian tambahan image Compose setelah force-recreate menghasilkan 0 P0 dan 0 P1 untuk backend `d64ed42d606e` dan database `652227c8b159`. ID cocok dengan container yang berjalan. JSON lokal dan ringkasan ada di `artifacts/tests/sec11-p1-20261228/<label>/`.

Trivy memakai data vendor sesuai OS. Perpindahan distribusi mengubah cakupan advisory. Nol temuan tidak menjamin semua pustaka bebas kerentanan. Untuk menguji ulang berkas salinan backend, bangun target `runtime_tools` dan `pgtools` dari Dockerfile backend pada arsitektur yang sama, pindai keduanya dan cocokkan SHA-256 berkas sumber dengan berkas runtime. Verifikasi tambahan ini dijalankan lokal, terpisah dari workflow CI.

| Target | Paket yang memasok berkas | Hasil khusus paket tersebut |
|---|---|---|
| runtime_tools | libpq5 17.12, yara dan libyara10 4.5.2 | 0 P0, 0 P1, 6 P2 dan 2 P3 |
| pgtools | postgresql-client-16 16.16 | 0 P0 dan 0 P1 |

SHA-256 pg_dump, pg_restore, libpq.so.5, yara, yarac dan libyara.so.10 identik dengan sumbernya pada kedua build backend. Enam P2 YARA berasal dari CVE-2026-142639, CVE-2026-88340 dan CVE-2026-88341, dua P3 dari CVE-2019-19648. Tindak lanjuti saat patch tersedia. Tahap build secara keseluruhan masih mengandung temuan, termasuk 64 HIGH pada runtime_tools. Paket Debian lain dari tahap tersebut tidak disalin ke runtime.

Untuk rollback, hentikan penulisan, simpan volume baru untuk rekonsiliasi dan jalankan image sebelumnya pada salinan konsisten database, konfigurasi serta backup pra-upgrade. Verifikasi login, histori, kunci dan readiness sebelum mengalihkan trafik. Perubahan setelah snapshot perlu direkonsiliasi. Pemindaian tidak mencakup rilis hosted atau instalasi produksi.

## Bukti P1 per image

| Label | Paket OS | P0 | P1 | Awal ID image |
|---|---:|---:|---:|---|
| before-db | 46 | 0 | 8 | `b283d006ff8d` |
| scan-db | 46 | 0 | 0 | `5e53c511bd7f` |
| before-backend | 96 | 0 | 64 | `5e07175743eb` |
| scan-release | 47 | 0 | 0 | `0f8f6d790165` |
| before-agent | 80 | 0 | 52 | `511c96d48a98` |
| scan-agent | 25 | 0 | 0 | `053334ccbef0` |

## Rekonsiliasi 124 entri awal

Jumlah entri HIGH per CVE pada image lama. Tidak ada entri HIGH pada tiga hasil akhir.

| CVE | Database | Backend | Agent |
|---|---:|---:|---:|
| CVE-2025-69720 | 0 | 3 | 3 |
| CVE-2026-119373 | 0 | 1 | 1 |
| CVE-2026-119374 | 0 | 1 | 1 |
| CVE-2026-119379 | 0 | 1 | 1 |
| CVE-2026-119586 | 0 | 1 | 1 |
| CVE-2026-124747 | 3 | 0 | 0 |
| CVE-2026-137717 | 0 | 4 | 0 |
| CVE-2026-144713 | 0 | 4 | 0 |
| CVE-2026-144715 | 0 | 4 | 0 |
| CVE-2026-146838 | 0 | 2 | 2 |
| CVE-2026-154739 | 0 | 1 | 1 |
| CVE-2026-154740 | 0 | 1 | 1 |
| CVE-2026-16742 | 0 | 2 | 2 |
| CVE-2026-54369 | 0 | 1 | 1 |
| CVE-2026-76642 | 0 | 9 | 9 |
| CVE-2026-78408 | 0 | 9 | 9 |
| CVE-2026-78409 | 0 | 9 | 9 |
| CVE-2026-78410 | 0 | 9 | 9 |
| CVE-2026-91094 | 0 | 1 | 1 |
| CVE-2026-9538 | 0 | 1 | 1 |
| CVE-2026-97044 | 1 | 0 | 0 |
| CVE-2026-97048 | 1 | 0 | 0 |
| CVE-2026-97049 | 1 | 0 | 0 |
| CVE-2026-97050 | 1 | 0 | 0 |
| CVE-2026-97053 | 1 | 0 | 0 |
