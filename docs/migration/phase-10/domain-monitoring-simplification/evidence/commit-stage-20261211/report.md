# Benchmark tahap commit — 11 Desember 2026

## Pengukuran sebelum dan sesudah

Kedua run memakai fixture Ubuntu native dengan konfigurasi smoke yang sama: 50 domain, interval 60 detik, dan seed dua menit. Baseline berisi 248 commit berhasil; kandidat optimasi 242. Angka berikut mencakup setup, warmup, dan fase terukur. Sampel ini belum mewakili dataset G10 2.160.000 baris dan normal satu jam.

| Tahap | Mean sebelum ms | Mean sesudah ms | p95 sebelum ms | p95 sesudah ms |
|---|---|---|---|---|
| pool_ms | 0.328 | 0.520 | 0.714 | 0.969 |
| begin_ms | 0.257 | 0.243 | 0.741 | 0.589 |
| revision_domain_lock_ms | 2.475 | 2.524 | 8.696 | 9.416 |
| job_fence_ms | 1.810 | 1.803 | 4.545 | 4.226 |
| sql_ms | 24.013 | 22.807 | 44.612 | 42.660 |
| commit_ms | 5.565 | 1.808 | 2.590 | 2.015 |
| total_ms | 34.447 | 29.704 | 80.379 | 66.439 |


SQL mengambil sekitar 70% rata-rata waktu baseline; pool kurang dari 1 ms. Dua penulisan berulang dihapus: metadata observation_seq/job_id digabung ke pembaruan result_json histori, dan pembaruan sequence latest yang sudah disimpan oleh upsert dihapus. Ledger, lease fencing, transaksi atomik, durability, deadline lima detik, dan batas p95 commit 250 ms tetap berlaku.

Pada satu pasangan run ini, rata-rata SQL membaik sekitar 5%, rata-rata total 14%, dan p95 total 17%. Sebagian selisih total berasal dari variasi COMMIT, sehingga belum membuktikan perbaikan kausal atau kelulusan G10. Percentile memakai nearest rank dan tidak dapat dijumlahkan antartahap. Timing hanya tersedia untuk commit yang berhasil; error tetap dinilai runner. Waktu query lock mencakup eksekusi dan roundtrip, bukan hanya waktu menunggu lock PostgreSQL.

Kedua run berakhir SMOKE_NOT_G10 tanpa kegagalan controller. Cleanup lulus, checksum bukti cocok, dan tidak ada API error tak terklasifikasi. Lihat baseline.json dan optimized.json untuk nilai serta identitas image lengkap.

## Regresi dan alat ukur

Sebelum optimasi, 81 tes non-database dan empat tes PostgreSQL budget lulus. Sesudah optimasi, 81 tes non-database dan enam tes PostgreSQL lulus, termasuk deadline, pool exhaustion, receipt replay, parity histori, rollback, admission, dan fencing. Log tersedia dalam direktori ini. Database disposable lokal dan volumenya sudah dibersihkan.

Percobaan awal fixture memakai password terlalu pendek sehingga ditolak guard repository; diperbaiki sebelum regresi lulus. Baseline pertama tidak dipakai untuk timing karena filter logger pilot hanya mengaktifkan monitoring warning. Filter fixture kemudian diperbaiki agar history info dan kategori error storage tercatat. Timing diaktifkan oleh APPMON_COMMIT_TIMINGS=1; default produksi tidak mengaktifkannya. Tidak ada nilai credential atau SQL yang dicatat oleh timing.

## Pengujian dataset penuh yang sedang berjalan

Run appmon-dev-opt-normal-20261211003001-75ebd3 dimulai 07:30:01 WIB memakai dataset dan profil G10 asli. Ini benchmark fase normal saja. Supervisor appmon-commit-normal-stop-20261211 menghentikan fixture setelah normal SLO dievaluasi dan mixed mulai, atau membiarkan runner selesai jika normal gagal. Batas maksimum dua jam menghindari backup 14:00. Sampler I/O juga aktif.

Run ini akan gagal/terputus pada mixed yang sengaja tidak dituntaskan; tidak boleh diberi label PASS G10. Hasil normal dan timing harus direview terpisah setelah terminal. Saat checkpoint, status masih RUNNING/setup.

Image backend server: d6f389e30c7b236f410425eaa32736dffeb3bacdec9cec340ea63ee5149b0640. Pilot: 5c25c8c616169995ba7c5b46c5c53ae066bfaf1adf071a87f8ad976e0fc29202. Manifest berada di /home/pc/devserver-validation/appmon-commitopt-20261211/profile.json. Layanan DEV/produksi aktif belum diganti.

G10 belum disahkan. Fase 11 tetap ditahan.

Hasil lanjutan: [review normal satu jam](normal-review-20261211.md). Batas p95 commit 250 ms lulus; G10 penuh tetap menunggu pengulangan.
