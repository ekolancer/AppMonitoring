# Rilis umum Fase 1

Ruang lingkup meliputi BE-01 sampai BE-24. Acuan awal `5b6f76f`, sumber pengujian `471b5ac` ditambah perbaikan BE-20 di workspace. Versi akhir mencakup juga Fase 2–6. Tabel ini memetakan kriteria ke [bukti awal per ID](OFI-ROADMAP.md#verifikasi-fase-1) dan [12 skenario per versi](OFI-PHASE1-VERIFICATION.md). Hasil profil terdahulu diberi rujukan agar dapat dibedakan dari pengujian ulang rilis.

## Preserve, Optimize, Extend

| ID | Preserve · perilaku yang dipertahankan | Optimize atau Extend · masalah awal dan kriteria | Bukti regresi |
|---|---|---|---|
| BE-01 | Probe HTTPS aktual | Belum ada pembanding beban. Samakan identitas, sumber daya dan interval | [Baseline](OFI-BE-01-BASELINE.md) dan profil berpasangan |
| BE-02 | Prioritas dan batas slot | Waktu idle menghambat dispatch. Isi kembali slot setelah probe selesai | [Scheduler](OFI-BE-02-SCHEDULER.md), 208 → 1.000 domain normal |
| BE-03 | Cadangan untuk jadwal otomatis | Batas tetap sulit disesuaikan. Uji batas 4, 6 dan 8 serta dua slot manual | [Concurrency](OFI-BE-03-CONCURRENCY.md) dan lonjakan manual |
| BE-04 | Isi dan urutan histori | Query mahal. Cocokkan rencana eksekusi dan halaman dengan hasil lama | [Profil SQL](OFI-BE-04-QUERY-PROFILE.md) dan tes history |
| BE-05 | Transaksi dan deduplikasi | Admission per job mahal. Pastikan batch tetap atomik ketika kapasitas terbatas | Tes pipeline dan audit job berpasangan |
| BE-06 | Batas koneksi | Kontensi API dan worker. Jaga cadangan ketika salah satu pool jenuh | [Profil pool](OFI-BE-06-DB-POOL.md) dan tes timeout |
| BE-07 | Pembaruan status utama | Metadata diambil terlalu sering. Pisahkan interval dan hentikan polling saat tersembunyi | [Pengukuran browser](OFI-ROADMAP.md#bukti-verifikasi-akhir-fase-6) |
| BE-08 | Respons penuh | Pemindahan data berulang. Terapkan delta, penghapusan dan sinkronisasi ulang | Tes monitoring results dan history |
| BE-09 | Otorisasi setiap pembacaan | Respons metadata identik. Gunakan validator per sesi dan instance | Tes konfigurasi, ETag dan pergantian database |
| BE-10 | Data NetWatch dan SLA | Pertumbuhan penyimpanan. Ukur kompresi serta simulasi retensi tanpa mengaktifkannya | [Simulasi penyimpanan](OFI-BE-10-TIMESCALE-STORAGE.md) dan tes analytics |
| BE-11 | Presisi data mentah | Laporan panjang mahal. Cocokkan agregasi, batas WIB dan data terlambat | Tes analytics dengan refresh dan histori lama |
| BE-12 | Jalur sinkronisasi penuh | Polling berulang. Uji SSE, akses, reconnect dan revisi terlewat | Tes SSE serta pengukuran browser |
| BE-13 | Konsistensi klaim | Kegagalan digest menahan probe. Pisahkan siklus worker | 0 → 18 hasil selama lima detik gangguan |
| BE-14 | Status monitoring | Sulit membedakan worker yang gagal. Pisahkan diagnosis tiap siklus | Snapshot status, tes engine health |
| BE-15 | Jadwal per domain | Keterlambatan tidak terlihat. Rekam lag dan slot terlewat | Histogram scheduler dan tes pipeline |
| BE-16 | Kapasitas dan reservasi | Kedalaman antrean saja menyembunyikan jadwal tertunda. Laporkan juga utilisasi dan penolakan | Tes saturasi dan kurva pemulihan 60 detik |
| BE-17 | Hasil terakhir | Data lama dapat disalahartikan. Bedakan kosong, kedaluwarsa dan gagal refresh | Tes observation freshness dan browser offline |
| BE-18 | Outbox persisten | Risiko pengiriman ulang. Uji deduplikasi, retry terbatas dan dead letter | Tes delivery, lease dan restart |
| BE-19 | Checkpoint terakhir | Salinan tidak valid berisiko terhapus. Verifikasi kedua lokasi sebelum retensi | Tes backup terpisah, arsip terpotong dan anggaran disk |
| BE-20 | Arsip, checksum dan sumber tak berubah | Sesi lama bisa melewatkan chunk terkompresi. Ganti pool sebelum pembacaan | Uji dua koneksi, staging berulang dan drill lengkap di bawah |
| BE-21 | ID job dan ledger | Lease tertinggal saat restart. Ambil ulang tanpa hasil ganda | SIGTERM, SIGKILL dan restart proses pada profil berpasangan |
| BE-22 | Kerahasiaan log | Korelasi antaroperasi sulit. Ikat request, job, observasi dan insiden | Drill BE-22 terdokumentasi pada roadmap |
| BE-23 | Readiness sebagai syarat | Host mati tidak bisa melapor sendiri. Periksa heartbeat secara independen | Drill BE-23 terdokumentasi, satu outage dan satu recovery |
| BE-24 | Sampel aktual | Proyeksi tanpa cukup data menyesatkan. Pisahkan volume dan tandai sampel kurang | Tes proyeksi, restart dan pemisahan seri |

## BE-20 · Kegagalan staging NetWatch

Sebelum perbaikan, satu dari 12 pemulihan worker atas dump sintetis gagal pada tahap `preparing`. Pemeriksaan fisik menghitung dua baris, tetapi ekspor hanya membaca satu. Pada PostgreSQL 16 dan TimescaleDB 2.17.2, percobaan terpisah dengan dua sesi menunjukkan jumlah 2 → 1 → 2. Setelah sesi kedua menjalankan `timescaledb_post_restore()`, sesi pertama masih melaporkan `timescaledb.restoring=on` dan tidak membaca baris terkompresi. Membuka koneksi baru mengembalikan kedua baris.

[finish_restore](../backend/src/database.rs) menutup seluruh pool staging setelah post-restore dan membuka koneksi baru dengan opsi asli, termasuk role dan hook koneksi. [NetWatch](../backend/src/netwatch_restore_worker.rs) dan [native](../backend/src/backup.rs) menggunakan jalur yang sama. Tidak ada perubahan format arsip, migrasi tambahan, API, atau pelonggaran validasi jumlah, isi, checksum dan sequence.

Timeout lama hanya menyebut batas 50 detik. Bukti itu tidak menunjukkan tahap terakhir atau penyebabnya. [Runner sintetis](../deploy/production/tests/restore-roundtrip-fixture.py) kini mencatat fase dan waktu sejak unggahan, gagal langsung saat worker gagal, membatasi 50 detik tanpa kemajuan dan 150 detik total. Ini hanya mengubah pengukuran fixture. Timeout produksi tetap. Simulasi jam menguji progres 66 detik, fase berhenti 51 detik, total 151 detik dan galat integritas eksplisit.


## Hasil pengujian ulang

Seluruh data sintetis dan terisolasi. Tidak ada dump privat atau instalasi aktif yang diuji. Commit `d3e2875` menambahkan alat ukur dan dokumentasi ke `471b5ac` tanpa mengubah kode aplikasi.

| Pemeriksaan | Hasil |
|---|---|
| Worker NetWatch, histori terkompresi dan biasa | Sebelum 11/12 siap, sesudah 12/12 siap. Uji regresi dua koneksi lulus tiga kali berturut-turut setelah fixture membuka kedua sesi saat mode restore aktif. |
| Empat drill native dan NetWatch | 4/4 berhasil. Native mempertahankan satu observasi, NetWatch mengimpor dua termasuk satu terkompresi. Masing-masing menerima satu observasi baru. Interupsi, pembersihan staging NetWatch, aktivasi dan rollback lulus. Drill keempat juga memeriksa audit dan kebijakan jaringan. |
| Compose terisolasi | Konfigurasi biasa dan role terpisah lulus cold start, recreate, batas izin dan kedua restore. Instalasi repository baru lulus build berulang dan force recreate. Histori, volume backup, kredensial, kunci dan login tetap berfungsi. |
| Backend | Rust 1.100.0, format dan Clippy seluruh target dengan peringatan sebagai galat lulus. Tes workspace 167 lulus, 110 bertanda ignored, lihat cakupan di bawah. |
| Frontend | Lint pilot 97 berkas, 117 tes dan build produksi lulus. Audit npm melaporkan nol kerentanan. Peringatan chunk di atas 500 kB masih ada. |

### Tes database dan scheduler

Gabungan beberapa eksekusi lokal meluluskan 109/109 tes yang dipilih [workflow CI](../.github/workflows/ci.yml). Pencocokan nama terhadap 110 tes ignored hanya menyisakan `pilot_test::serve`, server pilot tujuh jam yang dikecualikan workflow. Database aplikasi `phase3_ci` dan importer `phase3_importer` terpisah. Workflow jarak jauh tidak dijalankan.

- Dari 105 tes utama, 102 langsung lulus. Fixture BE-20 semula memakai koneksi yang sudah terbuka sebelum mode restore aktif. Setelah memperbaiki prasyarat itu, tes lulus 3/3. Dua tes BE-06 terkena statement timeout saat mengisi 200.000 baris, kemudian lulus di database khusus tanpa mengubah timeout.
- BE-19 lulus pada database khusus dengan lokasi salinan kedua terpisah. BE-01 lulus pada profil standar. Pembersihan dini database memutus pengujian BE-03 dan kapasitas endpoint. Keduanya lulus saat diulang pada database baru dalam 296,94 detik dengan jendela standar 30 detik dan minimal 45 detik untuk lonjakan manual.

### Upgrade dan rollback Compose

Uji lokal memakai variasi sementara skrip repository Compose dengan dua image dan proyek snapshot terpisah. Skema 11 dari `5b6f76f` naik ke 66 pada volume yang sama. Nilai kontrol langkah 1 di bawah cocok setelah upgrade dan restart, termasuk interval 300 detik. Login MFA, API histori dan ketiga endpoint WebShield merespons sukses. Favorit dan filter sintetis bertahan setelah restart.

Pemulihan tiga volume dari snapshot offline lulus pada skema 11. Percobaan awal menerima HTTP 422 karena skrip mengirim kolom MFA ke versi lama. Setelah skrip hanya mengirim kolom itu pada versi yang mendukungnya, seluruh siklus lulus dari awal. Login lama, nilai kontrol, histori dan WebShield berhasil diverifikasi lagi. Tabel favorit dan filter yang dibuat setelah snapshot tidak ada pada salinan lama, sesuai harapan.

## Metrik dan batas pengujian

[Pengukuran berpasangan](OFI-PHASE1-VERIFICATION.md) sebelum patch restore mencatat cakupan 1.000 domain dalam 30 detik. Pada kondisi normal hasilnya 208 → 1.000 dengan CPU backend 7,5% → 43,4%. Pada respons lambat hasilnya 216 → 273 dengan P95 waktu tunggu 27,94 → 28,58 detik. Timeout serentak tetap 16 → 16. Angka itu mengukur scheduler. Perbandingan BE-20 memakai tingkat keberhasilan worker di tabel atas. Sampel terbatas dan tidak menjamin semua ukuran dump. Jika timeout staging muncul lagi, catat fase terakhir, durasi dan kode kegagalan tanpa menyimpan data sensitif.

## Mengulang BE-20

Gunakan [lingkungan uji](TESTING.md) dengan dua database TimescaleDB disposable terpisah untuk aplikasi dan importer. Untuk tes dua sesi, role uji memerlukan CREATE DATABASE pada server terisolasi. Jalankan dari root dengan image backend yang dibangun dari revisi yang diuji.

```sh
cargo +1.100.0 test --locked -p app-mon-backend --lib post_restore_replaces_all_sessions_before_reading_compressed_history -- --ignored --test-threads=1
APPMON_RESTORE_FIXTURE_REQUIRE_AUDIT=1 APPMON_RESTORE_FIXTURE_REQUIRE_NETWORK_POLICY=1 \
  python3 -B deploy/production/tests/restore-roundtrip-fixture.py
python3 -B deploy/production/tests/compose-isolation-fixture.py
python3 -B deploy/production/tests/compose-isolation-fixture.py --roles
```

## Kompatibilitas dan pemulihan

Fase 1 menambahkan migrasi 0012–0015 untuk pembacaan histori lama, revisi hasil, korelasi permintaan dan sampel kapasitas. Uji lintas versi mencakup pula migrasi fase berikutnya. Gunakan prosedur [deployment](DEPLOYMENT.md) dan lakukan pemeriksaan berikut di lingkungan terisolasi.

1. Sebelum upgrade, hentikan penulisan dan layanan. Simpan image dan Compose lama serta snapshot serentak volume database, konfigurasi dan backup. Catat ID pengguna, role, status aktif, interval, ID domain, jumlah histori penanda, sidik jari kredensial dan penanda di volume backup.
2. Jalankan image baru memakai volume lama. Bandingkan nilai tadi setelah migrasi dan restart. Periksa readiness, login sesuai versi, API histori serta akses WebShield ke rules, agents dan statistik dashboard.
3. Jika verifikasi restore gagal, hentikan aktivasi dan pertahankan database asal. Buang staging gagal melalui prosedur aplikasi setelah mencatat kode galat. Jika sudah aktif, hentikan penulisan dan gunakan rollback ke database asal sebelum membuka trafik. Rekonsiliasi penulisan baru lebih dahulu.
4. Patch pool tidak memiliki sakelar atau migrasi. Untuk menariknya, hentikan restore, tunggu worker selesai dan gunakan kembali image sebelumnya pada skema yang sama. Tunda restore TimescaleDB pada image lama karena risiko histori tidak lengkap.
5. Untuk kembali ke versi sebelum Fase 1, hentikan layanan lalu buka salinan ketiga volume pra-upgrade dengan Compose dan image yang sesuai di lingkungan terisolasi. Jangan menurunkan nomor migrasi secara manual. Ulangi pemeriksaan langkah 2 dan pastikan data setelah snapshot direkonsiliasi sebelum berpindah. Jangan mengekspos versi lama tanpa kontrol keamanan fase berikutnya. Retensi destruktif tidak diaktifkan pada instalasi pengguna.
