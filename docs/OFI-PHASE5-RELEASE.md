# Rilis umum Fase 5 · SLA dan laporan

Versi awal `52dcd5a` memakai skema 61. Fase 5 berakhir pada `d491bf3` dengan skema 64. Versi uji mencakup juga Fase 6 pada skema 66, sumber `c8b6856` serta perubahan tes dan build di workspace. Semua data dan penerima notifikasi sintetis. Tidak ada instalasi aktif atau dump privat yang digunakan.

## Preserve, Optimize, Extend

Pemetaan berikut merujuk pada [bukti per ID](OFI-ROADMAP.md#fase-5), [tes analitik](../backend/tests/alerts_phase5.rs), [pemeriksaan Chromium](../deploy/production/tests/phase5-sla-browser.cjs) dan [prosedur penutup](TESTING.md#verifikasi-penutup-fase-5). Tes logika frontend tidak mencakup pemeriksaan visual seluruh halaman.

| ID dan commit | Preserve | Optimize atau Extend · kondisi awal dan hasil yang dituju | Bukti regresi |
|---|---|---|---|
| APP-34 `7746fa9` | Waktu asli dan status tanpa pengakuan | Rerata dapat bias oleh data kosong. Batasi durasi ke periode dan tampilkan jumlah sampel | Tes MTTR, MTTA dan batas WIB |
| APP-35 `116e84c` | Hak akses timeline | Ekspor berisiko menyalin bukti privat. Gunakan catatan yang diizinkan | PDF insiden tanpa bukti terbatas |
| APP-59 `bf93df8` | Sampel yang benar-benar diukur | Rerata menyembunyikan perlambatan. Hitung P50, P95 dan P99 beserta jumlah sampel | Tes persentil, UI dan PDF |
| APP-60 `bbbdf5e` | Hari tanpa data | Durasi saja melewatkan kegagalan resolusi. Hitung kegagalan DNS utama per hari | Tren DNS WIB |
| APP-61 `6cbd9aa` | Tahap tidak terukur | Bedakan gagal koneksi TCP dari tidak ada pengukuran | Tren TCP |
| APP-62 `2aa91e7` | Fallback HTTP | Fallback dapat menyamarkan kegagalan handshake. Tetap hitung kegagalan TLS | Tren TLS dengan fallback |
| APP-63 `8c16184` | Data TTFB terukur | Nilai yang hilang tidak sama dengan nol. Pertahankan batas pengukuran byte pertama | Tes TTFB dan hari kosong |
| APP-64 `56d3361` | Zona WIB | Jam berbeda mengubah pola. Gunakan hari dan jam sebanding dengan cakupan cukup | Baseline historis dan jam berbeda |
| APP-65 `5a614f8` | Riwayat generasi aktif | Samakan penilaian anomali alert dan analitik dengan median dan MAD | Tes lonjakan berkelanjutan, cooldown dan recovery |
| APP-66 `289f48a` | Domain tanpa data | Nilai seri memerlukan urutan tetap. Urutkan downtime, insiden, P95 dan MTTR | Tes urutan stabilitas frontend |
| APP-67 `4feb73c` | Status saat ini terpisah | Skor agregat dapat menyembunyikan gangguan. Jelaskan bobot dan tahan skor yang tidak lengkap | Tes kontribusi skor dan status Down |
| APP-68 `25e16f5` | Batas periode WIB | Bulan berjalan lebih pendek. Sediakan perbandingan durasi setara | Tes opsi periode frontend |
| APP-70 `4eed715` | Penanda deployment | Jendela tidak setara menyesatkan. Samakan rentang tanpa menyimpulkan sebab | Tes deployment dan perubahan tanpa sampel |
| APP-71 `48c356e` | Target historis | Perubahan dapat menimpa periode lama. Versikan target dan tolak revisi usang | Tes revisi serentak dan restart |
| APP-72 `18454b0` | Durasi yang memenuhi syarat | Target berubah di tengah periode. Jumlahkan toleransi per segmen | Tes toleransi berbobot |
| APP-73 `55307d6` | Waktu tanpa data | Toleransi saja belum menunjukkan pemakaian. Hitung sisa dan laju konsumsi | Tes downtime dan error budget |
| APP-74 `76f3498` | Ketidakpastian proyeksi | Tren tidak selalu cukup. Batasi proyeksi ke periode yang memenuhi syarat | Tes proyeksi dan rentang kustom |
| APP-75 `7e96469` | Data kosong tetap tidak diketahui | Pisahkan waktu sehat, down dan tanpa observasi | Rekonsiliasi dua celah dan domain kosong |
| APP-76 `defa673` | Mute terpisah dari SLA | Jendela bertumpuk bisa dihitung dua kali. Gabungkan hanya pengecualian bertanda | Tes maintenance dan jejak kebijakan |
| APP-77 `845a5eb` | Kebijakan setiap bulan | Perbandingan perlu konteks target dan cakupan. Tampilkan periode pembanding | Tes periode dan laporan SLA |
| APP-78 `5d80d39` | Kalender lama | Perubahan jam layanan tidak boleh menulis ulang histori. Simpan versi serta pengecualian tanggal | Tes kalender dan bulan sebelumnya |
| APP-79 `a20794e` | Antrean dan tanda terima | PDF bulanan bisa gagal dibuat atau terkirim ulang. Catat galat dan cegah duplikasi | Penerima simulasi dan riwayat kanal |
| APP-80 `b6f1429` | Penyebab terverifikasi | Durasi lintas bulan dapat berlebih. Potong sesuai irisan dan bedakan RCA draf | Rekap insiden bulanan |
| APP-81 `928739c` | Persentil API | Laporan terpisah bisa berbeda. Gunakan persentil dan tren dari periode terpilih | PDF performa, nilai P95 dan unduhan Chromium |
| APP-82 `6068d97` | Pilihan bulanan | Rentang bebas perlu batas. Validasi panjang dan pertahankan waktu akhir saat ekspor | Tes cutoff kustom dan reset bulanan |
| APP-96 `b5dbf17` | Populasi sampel yang sah | Timeout dapat terhitung dua kali. Pisahkan kelompok HTTP dan indikator tambahan | Distribusi API, UI dan PDF |
| APP-97 `5ae2d4c` | Sel kosong | Bedakan nol teramati dari tidak terukur. Kelompokkan hari dan jam WIB | Heatmap, insiden lintas jam dan navigasi keyboard |
| APP-98 `d491bf3` | Aturan SLA satu domain | Perbandingan perlu snapshot dan periode bersama. Batasi pilihan unik | Tes rentang bersama, data kosong dan jumlah permintaan |

## Selisih dan pembanding

[Rekonsiliasi November WIB](OFI-ROADMAP.md#verifikasi-fase-5) memakai PostgreSQL terisolasi, respons API dari fixture, halaman React di Chromium dan PDF yang dihasilkan backend. Angka berikut membandingkan nilai sebelum dan sesudah penerapan aturan periode pada data yang sama. Ini bukan pengukuran kapasitas produksi.

| Skenario | Data awal | Hasil terverifikasi |
|---|---|---|
| Insiden lintas bulan | NetWatch menyimpan 81 detik. Cap waktu memberi 80 detik dan dimulai 30 detik sebelum November | Histori tetap 81 detik. Laporan memakai irisan 50 detik. MTTR tiga insiden (50 + 40 + 31) / 3 = 40,3333 detik |
| Maintenance | 720 detik aktif, jendela 60 dan 50 detik beririsan 20 detik | 90 detik dikecualikan sekali, 630 detik memenuhi syarat |
| Observasi | 220 detik sehat, 170 down dan 240 tanpa data | Cakupan 390/630 = 61,9048%. Availability 220/390 = 56,4103% |
| Perubahan target | 90% untuk 270 detik, lalu 95% untuk 360 detik | Toleransi 27 + 18 = 45 detik |
| Sampel terbatas | 80, 100 dan 160 ms | P50 100, P95 154 dan P99 158,8 ms |
| Pengakuan | Satu sampel 20 detik, satu insiden runtime tanpa pengakuan | MTTA 20 detik. Periode lain tanpa sampel menghasilkan null |
| Domain kosong | 720 detik tanpa observasi | Cakupan 0%. Availability, P95, MTTA dan MTTR tidak diketahui |

Sebelumnya satu PDF dipakai untuk kedua cakupan SLA dalam simulasi browser. [Runner](../deploy/production/tests/phase5-sla-browser.cjs) kini mencocokkan unduhan SLA semua domain, satu domain dan performa dengan berkas API terpisah. Tes Rust memeriksa bahwa domain lain tidak ikut dalam PDF tunggal. Lima skenario Chromium tambahan menggunakan skrip lokal. Penerima Telegram berupa simulasi.

## Kegagalan build dan perbaikan

Pada percobaan pertama, sumber `52dcd5a` memuat migrasi sampai 61 tetapi instalasi baru menghasilkan skema 40. Pemeriksaan versi menghentikan uji sebelum upgrade. Log menunjukkan Cargo menyelesaikan build release dalam 0,53 detik tanpa mengompilasi ulang backend. Waktu modifikasi arsip Git lebih lama daripada artefak dalam cache target bersama.

[Dockerfile](../Dockerfile) tetap memakai cache dependensi. Ketika lapisan sumber dibangun ulang, waktu modifikasi build script dan kedua titik masuk crate diperbarui di dalam tahap build. Cargo kemudian mengompilasi ulang backend beserta migrasi SQLx. [Tes Compose](../deploy/production/tests/repository-compose-smoke.cjs) membandingkan seluruh nomor migrasi sukses terhadap berkas sumber saat instalasi, setelah build ulang dan setelah force recreate. Pemeriksaan ini tidak membandingkan isi SQL per versi.

## Instalasi, upgrade dan pemulihan

Pengulangan dengan cache bersama berhasil membangun skema 61 dari `52dcd5a` dengan perbaikan Dockerfile, kemudian skema 66 dari sumber saat ini. [Instalasi baru](TESTING.md#lifecycle-compose), build ulang dan force recreate lulus pemeriksaan 66 migrasi, login, API histori, kredensial, kunci dan volume backup. Uji lintas versi memakai adaptasi lokal runner Compose dengan port loopback, nama proyek terpisah dan tiga volume snapshot. Migrasi 0062–0064 menambahkan target SLA, kalender dan laporan terjadwal. Migrasi 0065–0066 termasuk Fase 6.

1. Sebelum upgrade, catat ID, role dan status admin, ID dan tag domain, interval 300 detik, jumlah histori penanda, sidik jari kredensial dan penanda volume backup. Gunakan satu insiden terbuka dan satu pesan lama dengan dua percobaan terjadwal ke depan. Setelah menghentikan layanan dan penulisan, simpan image lama yang sudah diverifikasi, Compose dan snapshot serentak volume database, konfigurasi dan backup.
2. Jalankan versi baru pada volume lama. Uji 61 → 66 lulus. Tidak ada target atau kalender yang ditambahkan ke domain lama. Pengiriman PDF terjadwal tetap nonaktif. Pesan lama tetap pending dengan dua percobaan, tanpa bulan atau lampiran PDF dan tanpa percobaan pembuatan laporan. ID insiden terbuka tidak berubah.
3. Fixture menambahkan target 995.000 ppm (99,5%) dan revisi kalender bernilai JSON null melalui SQL. Setelah restart, keduanya tetap ada. Pengujian kalender dengan jam aktif dan pengecualian tanggal dilakukan terpisah dalam suite integrasi. Login MFA, readiness, histori, konfigurasi, pengguna, kredensial, backup dan API rules, agents serta statistik dashboard WebShield lulus sebelum dan sesudah restart.
4. Untuk menonaktifkan laporan otomatis, matikan jadwal PDF SLA bulanan pada pengaturan Telegram. Tinjau pesan tertunda sebelum mengaktifkannya kembali. Kembalikan target dan kalender lewat revisi baru agar histori tetap utuh. Untuk menarik perubahan build gunakan image yang sudah diverifikasi sesuai skema. Hindari membangun ulang versi lama dari cache bermasalah.
5. Untuk pembatalan aktivasi gunakan [rollback database](DEPLOYMENT.md#rollback-pemilihan-database). Untuk kembali ke skema 61, hentikan penulisan, isolasi trafik serta pengiriman eksternal dan jalankan image lama pada salinan ketiga volume pra-upgrade. Uji 66 → 61 lulus dengan seluruh kontrol awal, insiden dan pesan lama tetap sesuai. Tabel target dan kalender serta kolom bulan dan PDF tidak ada di snapshot lama. Rekonsiliasi perubahan sesudah snapshot dan status pesan sebelum membuka trafik. Jangan menghapus entri migrasi secara manual. Tidak ada retensi destruktif yang diaktifkan pada instalasi pengguna.

## Hasil pemeriksaan rilis

- Format Rust 1.100.0, Clippy workspace seluruh target dengan `-D warnings` dan 167 tes workspace lulus. Dari 110 tes bertanda ignored, pengulangan rilis meluluskan 49 tes `alerts_phase5` pada `phase3_ci` dan satu tes `importer` pada `phase3_importer`. Kedua database disposable terpisah menggunakan PostgreSQL 16 dan TimescaleDB 2.17.2 tanpa jaringan eksternal. Untuk mengulang, atur kedua URL sesuai [CI](../.github/workflows/ci.yml) lalu jalankan `cargo +1.100.0 test --locked -p app-mon-backend --test alerts_phase5 --test importer -- --ignored --test-threads=1`. Hasil tes penutup yang tumpang tindih tidak dijumlahkan lagi.
- Lint pilot 97 berkas, 117 tes frontend dan build produksi lulus. Peringatan chunk di atas 500 kB masih ada.
- [Drill restore](TESTING.md#drill-restore-sintetis-be-20) dengan audit dan kebijakan jaringan lulus sebelum dan setelah perbaikan build. Native memulihkan satu observasi dan NetWatch dua termasuk satu terkompresi. Keduanya menerima satu observasi baru. Interupsi, pembersihan staging NetWatch, aktivasi dan rollback lulus.
- CI hosted, pengiriman Telegram aktual dan data privat tidak diuji. Saat menarik versi dari arsip lama, tetap periksa kesesuaian migrasi sebelum menyambungkan volume operasional.
