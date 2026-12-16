# Status App-Mon-Rust

Keputusan 15 Desember 2026: migrasi implementasi dinyatakan selesai; App-Mon-Rust dikembangkan sebagai produk mandiri. Acuan perubahan berikutnya adalah kontrak API, schema/migration, perilaku produk yang disepakati dan pengujian repository ini. Perbedaan dengan implementasi Python lama tidak otomatis dianggap bug. Tidak diperlukan folder sejajar NetWatch untuk build atau operasi Rust.

Kompatibilitas restore NetWatch tetap bagian produk: 1.563.984 histori backup terbaru berhasil dipulihkan melalui UI tanpa manifest manual, dan monitoring baru tersambung. Backup/restore native juga lulus. Smoke HTTP internal backend nyata lulus untuk re-scan, Check All Now dan Security Scan; lihat [bukti](migration/http-internal-real-backend-20261215/review.md). Hasil partial TLS pada fixture tidak tepercaya bukan klaim kelengkapan scanner pada target bersertifikat valid.

G10 sudah diterima pengguna untuk deployment internal. Finalisasi paket lokal tidak berarti server produksi sudah dialihkan. NetWatch yang masih berjalan serta backup/key operasional dipertahankan sampai restore di server tujuan diverifikasi dan cutover diotorisasi. Pembersihan repository ini tidak mengakses atau mengubah server.

Dokumen fase migrasi merupakan arsip keputusan dan desain pada waktunya, bukan backlog wajib ataupun baseline pengembangan baru. Status lama seperti G10 belum lulus, syarat domain publik/TLS/proxy untuk internal, dan kapasitas nominal 200 GB telah digantikan keputusan pengguna berikutnya. Akses publik belum disertifikasi oleh pengujian internal.

Untuk rilis berikutnya, buat perubahan, migration schema bila diperlukan dan regresi yang relevan; gunakan versioning paket dan checksum. Jangan menambah dump, key, runtime.env, log mentah, cache atau paket biner ke Git. Dukungan impor legacy dan fixture regresinya hanya dihapus lewat perubahan kompatibilitas yang disengaja, bukan sebagai pembersihan log.

Finalisasi produksi Rust native 15 Desember 2026: worker restore/verifikasi dan setup produksi telah dipindahkan ke Rust. Backend/frontend/database final tidak menyediakan Python. Instalasi baru memakai docker compose up -d setelah load image; upgrade lama mengimpor key asli terlebih dahulu. Python tersisa untuk tes/tooling developer saja. [Bukti final dan batas pengujian](migration/production-rust-native-20261215/review.md).
