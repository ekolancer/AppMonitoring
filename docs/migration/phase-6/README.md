# Fase 6 — Frontend pilot inti

**Status: G6 lulus lokal; Fase 7 menunggu konfirmasi.** Tanggal verifikasi: 2026-11-27. Ruang lingkup: UI React existing terhadap Rust/Axum, Nginx dan PostgreSQL/TimescaleDB terisolasi. Tidak ada deployment produksi atau pengiriman Telegram nyata.

## Implementasi

Login dan session menggunakan token hanya dalam memori. Refresh memerlukan login kembali; ID job yang telah diterima disimpan per pengguna di sessionStorage untuk ditelusuri kembali. Respons 401 mengakhiri session yang sesuai, 403 menampilkan penolakan, sedangkan 503 mempertahankan session dan menampilkan data stale beserta pemulihan eksplisit.

Dashboard, domain, metadata, check manual, detail/history, incident dan alert outbox memakai API Rust melalui `/api` pada origin yang sama. Check 202 ditampilkan pending sampai status job dan hasil commit tersedia. UI tidak membuat waktu check, SLA, resource server atau heartbeat worker fiktif. Status monitor adalah kelayakan jadwal (`schedule_eligibility`). Nilai stale/unknown dipisahkan dari online/offline.

Pembuatan dan penghapusan domain menunggu commit sebelum menutup dialog. Metadata mengirim field yang berubah saja, dengan batas UTF-8 dan validasi field opsional. Pause/resume mengikuti is_active/in_use server. Role user mendapatkan tampilan baca saja; backend tetap menegakkan RBAC.

Konfigurasi membaca envelope canonical, menyimpan PATCH dengan If-Match, mempertahankan draft saat konflik 409 dan meminta tindakan eksplisit untuk memuat ulang. Secret bersifat write-only dengan tindakan set/clear dan status configured. Test Telegram memerlukan konfigurasi tersimpan, flag aktif serta klik eksplisit. Semua verifikasi browser mempertahankan flag nonaktif dan memakai token sintetis.

Gaya NW slate/blue dipertahankan. Dialog mendukung focus/Escape, kontrol diberi label, warna teks diperbaiki untuk kontras dan reduced motion dihormati. Menu SLA/report/backup ditandai Fase 7; security/WebShield Fase 8. Tidak ada request ke endpoint fitur tersebut.

## Kontrak dan deployment

[OpenAPI](openapi.json) meneruskan kontrak Fase 5 dengan GET `/incidents` (filter, pagination berbatas, durasi incident terbuka null) dan GET `/monitor/status` (jumlah domain eligible, job pending/running, next_due_at, batas concurrency). Tidak ada migration schema baru untuk Fase 6. DTO bertahap tersedia pada `api-types.d.ts`; konversi seluruh JSX tidak menjadi syarat pilot.

Dev/preview memakai loopback port 3223 dan proxy Rust 8223. Image frontend menggunakan Node 20.20.2 untuk build dan Nginx UID 101, filesystem read-only, capability drop, temporary path /tmp. Proxy mempertahankan status API, memakai no-store untuk API/HTML dan immutable untuk aset berhash. Workflow CI disediakan untuk build, lint pilot, API tests, audit dependency dan Compose.

## Verifikasi

Hasil: 42 tes Rust, 16 tes PostgreSQL, 8 tes kontrak API (diulang pada dua runtime), 17 alur browser dan 12 audit axe tanpa violation. Axe masih mencatat pemeriksaan incomplete (termasuk kontras dan aria-hidden-focus) yang memerlukan penilaian manual; ini tidak diklaim sebagai kepatuhan WCAG penuh.

Lihat [hasil agregat](evidence/verification-results.json), [hasil Rust](evidence/rust-results.json), [hasil browser](evidence/browser-results.json), [Compose](evidence/compose-results.json), [manifest](evidence/artifact-manifest.json) dan log terkait. Browser menguji API/backend/database nyata pada namespace disposable, bukan mock respons sukses. Fixture `.invalid` menghasilkan DNS_FAILED yang diperiksa pada hasil tersimpan; fixture incident/outbox hanya berada pada DB uji.

Reproduksi: jalankan `verify-rust.py` dengan toolchain Rust dan Docker yang tersedia, build image backend/frontend bertag phase6 sesuai Compose, lalu `python3 docs/migration/phase-6/evidence/compose-check.py --keep`. Jalankan `node docs/migration/phase-6/evidence/browser-check.mjs` dengan Playwright/Chromium dan axe-core lokal (path dapat diatur lewat environment yang dibaca harness). Akhiri dengan `compose-check.py --cleanup`. Kredensial acak hanya berada pada state sementara permission 0600; jangan masukkan file itu ke repository.

## Toolchain dan batas bukti

Vite existing dipertahankan dan dipin pada 8.0.0-beta.15. Dependency review menemukan advisory pada lockfile awal; pembaruan kompatibel tanpa --force mengubah 39 record dependency. Audit akhir melaporkan nol advisory pada snapshot registry saat pengujian. Bukti sebelum/sesudah dan daftar versi berada di folder evidence. Referensi advisory: [PostCSS](https://github.com/advisories/GHSA-fxqj-rqcc-2cmp) dan [source-map-js](https://github.com/advisories/GHSA-68fv-2mgg-jv7q). Ini bukan audit menyeluruh image OS atau jaminan tidak ada kerentanan baru.

Lint pilot menelusuri import graph aktif dari main, Vite config dan API tests. Lint seluruh salinan legacy masih memiliki baseline kegagalan pada modul tidak aktif untuk fase berikutnya; tidak diklaim lulus. Build menghasilkan chunk JS sekitar 820 kB minified dan warning >500 kB; optimasi pemecahan chunk belum menjadi hasil benchmark.

Verifikasi dilakukan pada macOS ARM64 dengan container Linux lokal. Hosted CI/AMD64, kapasitas server 2 vCPU/4 GB, target internal nyata, browser lintas engine dan cutover belum diuji. Browser Chromium memakai CSS Google Fonts kosong untuk uji offline; axe otomatis tidak menggantikan penilaian aksesibilitas manual lengkap. Pengujian role, keyboard dan viewport dicatat terpisah dalam hasil browser.

Fase berikutnya adalah SLA, time-series, report dan backup setelah konfirmasi pengguna. Gerbang cutover tetap Fase 10–11.
