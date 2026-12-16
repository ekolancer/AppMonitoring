# Pemeliharaan repository

Pembersihan 15 Desember 2026 menghapus paket dev/kandidat lama yang sudah digantikan, paket produksi CLI terdahulu, log/telemetri mentah, screenshot/PDF keluaran historis, arsip evidence duplikat, cache Python dan build frontend. [Inventaris](cleanup-20261215.json) mencatat file dan ukuran. Tidak ada operasi pada server atau Docker runtime.

Dipertahankan: source, Cargo/npm lockfile, migration schema, seluruh skrip/fixture tes, desain dan ringkasan keputusan historis, bukti restore final dan smoke HTTP nyata, satu paket produksi terbaru dan checksum, backup NetWatch asli serta seluruh material key/runtime privat yang ditemukan. Paket/dump/key diabaikan Git; perlindungan Git bukan pengganti penyimpanan backup.

Gunakan `artifacts/` untuk output lokal yang dapat dibangun ulang. Simpan hanya ringkasan bukti yang diperlukan di dokumentasi. Jangan menaruh dump, credential, key, log mentah atau build cache dalam commit. Working tree perubahan dokumentasi dan penghapusan file lama tetap perlu direview dan di-commit; pembersihan bukan git reset atau penghapusan riwayat.

Hasil: 599 file / 5.306.303.276 byte dibersihkan. Artefak tersisa sekitar 946 MiB; arsip dokumentasi migrasi sekitar 9,3 MiB. Validasi: 21 tes frontend lulus, dependensi include Rust dan entrypoint CI tersedia, 126 source Python lolos parse AST, link dokumentasi baru dan git diff --check lulus. Suite Rust/backend penuh tidak dijalankan ulang karena source runtime tidak berubah pada pembersihan ini; hosted CI belum dijalankan oleh sesi ini.

Rilis Rust native berikutnya mempertahankan paket terbaru appmon-production-rust-native-20261215.tar.gz dan checksum, serta paket UI sebelumnya sementara untuk cadangan sampai deployment/cutover diverifikasi. Inventaris cleanup di atas adalah checkpoint historis sebelum pembaruan runtime produksi ini. Backup NetWatch asli dan key operator tidak diubah.
