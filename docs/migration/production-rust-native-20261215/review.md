# Produksi Rust native dan Compose

Status: PASS_RUST_NATIVE_PRODUCTION_LOCAL. Implementasi dan pengujian dilakukan di Docker lokal pada Mac; tidak ada SSH/deployment/cutover server atau perubahan NetWatch produksi.

## Perubahan

Worker restore, staging/export, verifikasi seluruh histori, cleanup dan recovery job sekarang Rust (netwatch_restore_worker.rs). Setup konfigurasi, pembuatan/pelestarian key, impor konfigurasi lama dan bootstrap Compose memakai production.rs. Empat file Python produksi dihapus. Tool PostgreSQL16 pg_restore/pg_dump/psql dan YARA tetap dibundel. Python hanya tersisa sebagai harness tes/tooling pengembangan, bukan dependency host/container deployment. Frontend tetap React/JavaScript.

Image Timescale asli juga membawa Python opsional melalui PL/Python/re2/paket terkait. Schema tidak mengaktifkan bahasa/extension Python; paket opsional dihapus tanpa mengubah PostgreSQL16.6 atau Timescale2.17.2. Ketiga image service final telah diperiksa tidak mempunyai executable python/python3; lihat no-python.json.

Compose: config-init selesai → db sehat → setup/migration selesai → backend sehat → frontend. Image dipin berdasarkan ID, private config di volume configuration, DB/backups persisten, backend/frontend non-root/read-only, batas resource dan rotasi log. init menyimpan credential atomik, tidak mengulang generate key. Password bootstrap dibaca lewat perintah eksplisit, tidak keluar pada startup log. DB/metrics tidak dipublish ke host.

Instalasi baru setelah load image: docker compose up -d (opsional --wait). Setup berulang mempertahankan key/akun/settings. Upgrade dari paket lama harus mengimpor runtime.env asli ke volume configuration sebelum up; perintah import-config menolak konfigurasi yang sudah ada. Backup dan hentikan writer sebelum upgrade schema. Lihat panduan deploy/production/README-ID.md.

## Bukti lokal final

- Compose instalasi baru dan up berulang lulus; hash runtime.env tidak berubah.
- Impor konfigurasi mempertahankan byte file asli, init berulang mempertahankan key, overwrite ditolak, ketidakcocokan password DB gagal aman.
- Sembilan negative tests restore lulus: 401/403, trust, magic, dump rusak, aktivasi gagal ditolak, DB aktif tidak berubah, pointer tidak dibuat dan retry bisa berjalan.
- Browser memilih satu backup NetWatch 25.296.904 byte, SHA256 8fc92a15df1491a9ba429a79ab3309ff5e2a776e958a4f07d6565c3107ef42f0. Tidak ada input manifest.
- Seluruh **1.563.984 histori** diverifikasi isi dan timezone; termasuk **1.435.089** histori compressed yang dihitung terpisah. Database aktif sebelumnya belum berubah sebelum konfirmasi dan tetap disimpan sesudah aktivasi.
- Aktivasi UI, restart terkontrol, restore_id readiness, konfigurasi terenkripsi, policy jaringan yang disetujui, History/SLA/PDF dan 7 observasi scheduler nyata lulus. Hash seluruh histori impor tetap sama setelah monitoring.
- Drill job interrupted: database staging milik fixture dan stream/upload dibersihkan, pending dilepas, active database/1.563.984 histori/key dipertahankan.
- Backup native sesudah aktivasi dan restore ke database baru lulus pemeriksaan count/checksum seluruh tabel, sequence dan audit; pemilihan DB benar mengikuti pointer, bukan DB bootstrap. Lihat native-after-ui.json.
- 66 unit backend lulus, 18 tes ignored tidak diklaim dijalankan. 21 tes frontend lulus. Clippy library/binary backend dengan -D warnings, format modul diubah dan diff whitespace lulus. Hosted CI dan benchmark native server tidak dijalankan.

## Batas dan percobaan

Login awal diuji dengan password nyata yang dihasilkan Rust. Password asli dari backup NetWatch tidak diketahui; sesi browser setelah restore memakai JWT dari key fixture dan identitas admin yang dipulihkan, dengan hanya respons login pengujian tersebut diganti. Restore/aktivasi/auth-me/data API tetap nyata; ini bukan bukti login memakai password asli pelanggan, dan tidak ada password pelanggan di-reset. Font eksternal diblokir. Scheduler melakukan probe target sesuai izin operator; tidak ada perintah administrasi server.

Dua restore penuh pada backend Rust sebelumnya lulus, lalu restore penuh diulang setelah penghapusan Python opsional dari image database. Hasil final di direktori ini adalah stack backend/db/frontend final. Harness setup sempat menolak direktori private sisa fixture; diperbaiki dan run diulang, bukan kegagalan aplikasi. Error kompilasi awal lifetime SQLx diperbaiki; warning Clippy diperbaiki. Unduhan toolchain/apt yang lambat dibatalkan dan base runtime lokal terverifikasi dipakai; base backend untuk rebuild offline dicatat pada manifest; build database dari source memakai base Timescale yang dipin.

Paket terbaru: artifacts/production/appmon-production-rust-native-20261215.tar.gz, SHA256 9cccb9cf4eebb36425c8855fe1a03fe1a694304b6ee7ad19981cb97d9aa40619. Manifest memuat ID image dan hash source/file. Paket tidak membawa backup pelanggan, runtime.env/key atau skrip Python. Build/runtime Linux AMD64 diuji melalui emulasi pada Mac ARM; bukan benchmark host Ubuntu.

Cleanup PASS: container/service fixture, volume database/backups/configuration dan volume uji key terpisah telah dihapus; salinan key/password fixture pada host dibuang. Backup NetWatch asli dan paket UI sebelumnya dipertahankan. Key operator tidak diubah. Paket lokal diverifikasi terhadap checksum, daftar member, seluruh hash file dan hash source pada manifest; lihat package-verification.json.

Service maintenance pada Compose yang sama juga memverifikasi backup native, hash key aktual tetap cocok dengan saat init, mode file 0600/UID65532, dan up sesudah restore tetap memilih database aktif yang benar. Guard CI untuk menolak interpreter Python di image backend/database ditambahkan; hosted CI belum dijalankan.
