# Review perbaikan smoke test operasional — 8 Desember 2026

Status: Fase 10 tetap aktif; G10 belum disahkan dan Fase 11 belum dimulai.

## Temuan dan perbaikan

- SLA bulanan sebelumnya menolak lebih dari 50 domain. Regression test nyata pada 60 domain menghasilkan ANALYTICS_LIMIT sebelum perbaikan. Endpoint kini memproses paling banyak 50 domain per halaman, menyediakan total/offset/next_offset. Pembaca UI memuat halaman berurutan, mempertahankan abort/error dan menolak pagination tidak valid. Batas sampel per-domain tidak dinaikkan. Setiap halaman memakai transaksi repeatable-read sendiri; perubahan daftar domain ketika berpindah halaman tidak merupakan snapshot global.
- Visual Timeline sebelumnya hanya menggulir ke penjelasan SLA. Kini tombol membuka section berisi sampel halaman histori dari lama ke baru, status online/offline/unknown, waktu dan latency. Fokus dipindahkan ke section untuk akses keyboard; section dapat ditutup. Timeline menjelaskan bahwa celah sampel tidak membuktikan uptime.
- Monitoring: worker lokal pada salinan backup menghasilkan observasi baru; 160 observasi ditemukan dalam 15 menit pada satu pengambilan diagnostik. Salinan lokal memakai network internal tanpa egress sehingga banyak observasi merupakan DNS_FAILED; ini membuktikan penyimpanan hasil gagal, bukan akses target Ubuntu. Pipeline TLS sukses dan kegagalan DNS diuji melalui transport fixture. Status worker kini menampilkan waktu siklus, keberhasilan terakhir dan tahap/kode kegagalan. Sebelumnya kegagalan maintenance loop diam-diam diulang. Log transisi gagal/pulih tidak memuat SQL/kredensial.
- Copy konfigurasi yang menyebut security scan/WebShield menunggu Fase 8–9 dihapus. Keterangan WebShield kini menegaskan mode deteksi; tidak menjanjikan karantina filesystem.

## Bukti pengujian

- Frontend API: 15 tes lulus, termasuk pagination 60 domain. Vite build dan pilot ESLint lulus; ukuran bundle masih memberi peringatan >500 kB.
- Backend normal native: 78 tes lulus lintas unit/integrasi tanpa database. Uji awal di sandbox gagal karena izin socket fixture; uji dengan izin socket lokal lulus.
- Linux database lib: 17 tes lulus; mencakup SLA 60 domain, scheduler, TLS/DNS, incident, laporan, backup, scanner dan WebShield/YARA. `pilot_test::serve` bukan tes sekali jalan dan tidak dijalankan karena membutuhkan konfigurasi harness pilot.
- API salinan backup: 39 pemeriksaan lulus, mencakup login/session, domain CRUD nonpurge, user create/suspend, revision PATCH, SLA pagination, histori, time-series raw/hourly, daftar backup, incident/alert/outbox, WebShield agents/rules/findings dan PDF. Token QA tidak dimasukkan ke evidence.
- Browser lokal: SLA tampil untuk 59 domain backup; Visual Timeline membuka 30 sampel dan fokus section terverifikasi. PDF Monitoring/SLA/SSL/WebShield menampilkan sukses siap diunduh; signature PDF juga diuji melalui API. Evidence temuan, tab WebShield, Help search, EN/ID, tema, user management dan konfigurasi berhasil dirender. Backup create melalui UI diajukan; updater lokal kemudian juga berhasil membuat backup offline, mengganti image dan mempertahankan database. Status akhir backup UI terpisah tidak diklaim. Tidak ada klaim bahwa semua aksi tulis pada setiap modul sudah diuji melalui UI.

## Masih terbuka

- Image baru belum dipasang pada Ubuntu pengguna. Tunnel kembali merespons readiness, tetapi sesi browser kedaluwarsa; SSH noninteraktif ditolak karena autentikasi. Tidak ada perubahan pada server Ubuntu dalam pekerjaan ini.
- Ambil diagnostik read-only sebelum/sesudah update untuk membedakan scheduler/database, DNS/routing, dan penolakan allowlist. Kandidat allowlist spesifik host/IP dihasilkan hanya sebagai bahan review, tidak otomatis diterapkan. Jangan menambahkan seluruh jaringan private.
- Monitoring nyata harus membuktikan timestamp baru pada domain pengguna, bukan sekadar sukses job fixture atau hasil DNS_FAILED di komputer lokal.
- Ulangi smoke test operasional Ubuntu setelah update, termasuk kontrol domain, security scan pada target yang diizinkan, backup final/restore drill dan agent nyata. Pengiriman Telegram nyata tidak diuji; tetap disabled pada salinan dev.

Paket update hanya mengganti image backend/frontend, membuat backup lebih dahulu, mempertahankan volume dan runtime key, serta tidak mengimpor ulang data. Panduan: `JALANKAN-UPDATE.md`.

## Catatan regresi tambahan

Pengulangan native suite database mengalami kegagalan cleanup PostgreSQL `55006` (database test masih memiliki satu sesi) pada tes sequence backup; assertions sequence sudah dilalui. Tes yang sama lulus pada suite Linux 17/17. Percobaan native awal lain gagal karena kredensial test <16 byte dan variabel TEST_IMPORT_DATABASE_URL belum disetel; itu bukan bukti kelulusan suite penuh. Log percobaan terakhir dipertahankan sebagai db-tests-final.log. Tidak ada klaim seluruh suite native database lulus.

Paket final: `artifacts/dev-install/appmon-dev-smokefix-20261208.tar.gz` (sekitar 200 MB). Manifest pin backend/frontend image; arsip diuji gzip dan checksum. Updater diuji pada salinan lokal: backup, penggantian image, kunci/volume dipertahankan, kemudian 39/39 pemeriksaan API kembali lulus.

Tes foundation yang memerlukan database kosong sempat ditolak karena database test telah dimigrasikan; pengujian ulang memakai database khusus baru lulus. Pengujian tambahan memakai TEST_IMPORT_DATABASE_URL terisolasi. Detail hasil ada pada evidence/foundation-tests.log dan integration-remaining.log. Tidak ada database pengguna yang dipakai oleh suite ini.
