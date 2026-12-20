# BE-04 — Profil query dan lock AppMon

## Fixture dan metode

Pengukuran memakai TimescaleDB 2.17.2 sementara dengan 2 vCPU dan RAM 1,5 GiB. Fixture berisi 1.000 domain, 496.000 observasi dalam 14 chunk harian, 226.000 observasi legacy dengan `result_json IS NULL`, 880 entri hasil terbaru, serta 200.000 job dengan 91 job pending. Sampel dibuat dari 500 observasi per domain dengan jarak 40 menit. Sebanyak 20 domain yang hanya memiliki data native dibatasi 300 observasi dan tidak diberi hasil terbaru agar jalur fallback tanpa kecocokan ikut diuji. Data bersifat sintetis.

Jalankan migrasi hingga `0011` untuk kondisi sebelum perubahan, lalu `ANALYZE` setelah mengisi fixture. Gunakan query dari [scheduler](../backend/src/monitoring.rs), [history dan hasil terbaru](../backend/src/history.rs), serta [status dashboard](../backend/src/monitor_status.rs). Jalankan `EXPLAIN (ANALYZE, BUFFERS, FORMAT JSON)` empat kali per query dan ambil median tiga eksekusi hangat. Untuk history, siapkan prepared statement dengan satu filter domain, batas 101 baris, offset nol, serta permintaan total terpisah. Bandingkan `force_custom_plan` dan `force_generic_plan`. Setelah menerapkan perubahan query, ukur dashboard sekali lagi sebelum dan sesudah migrasi `0012` untuk melihat kontribusi indeks.

## Rencana dan waktu query

Angka blok menunjukkan shared buffer hits dari satu eksekusi hangat. Waktu berasal dari `Execution Time` PostgreSQL.

| Query | Median sebelum → sesudah | Blok sebelum → sesudah | Perubahan rencana |
|---|---:|---:|---|
| Scheduler memilih job jatuh tempo | 8,71 → 8,82 ms | 137 → 137 | Indeks yang tersedia sudah dipakai. Query pemilihan dipertahankan. |
| Scheduler menghitung kapasitas | 25,03 → 3,70 ms | 6.061 → 63 | Pindai job aktif lewat `jobs_pending` dan ambil satu parent per ID melalui `jobs_pkey`. |
| History halaman, custom plan | 4,83 → 4,89 ms | 131 → 131 | Indeks domain dan waktu tetap dipakai. |
| History halaman, generic plan | 20,20 → 5,25 ms | 5.457 → 131 | Filter domain terikat langsung sehingga generic plan memakai indeks domain dan waktu. |
| History total, custom plan | 2,67 → 2,68 ms | 42 → 42 | Indeks domain tetap dipakai. |
| History total, generic plan | 39,80 → 3,16 ms | 15.900 → 42 | Generic plan beralih dari pemindaian luas ke indeks domain. |
| Dashboard hasil terbaru | 142,56 → 8,01 ms | 309.079 → 1.039 | Lateral fallback hanya membuka history untuk domain tanpa hasil terbaru dan memakai indeks parsial legacy. |
| Dashboard status scheduler | 5,14 → 5,26 ms | 112 → 112 | Query status dipertahankan. |

Memindahkan guard fallback ke dalam subquery lateral sudah menurunkan median dashboard menjadi 10,81 ms dan buffer hits menjadi 8.604. [Migrasi indeks parsial](../backend/migrations/0012_history_legacy_latest.sql) menurunkannya lagi menjadi 8,01 ms dan 1.039 blok. Indeks yang sama sudah dipakai pada tuning DEV. Migrasi menggunakannya kembali jika sudah tersedia dan membatasi waktu perolehan lock DDL menjadi dua detik. Pembuatan indeks pada fixture yang memiliki satu chunk terkompresi juga berhasil.

## Pengukuran lock

Replay SQL serentak memakai tiga klien scheduler, satu klien yang mengambil pengunci commit history, satu pembaca history, dan satu pembaca dashboard. Setiap transaksi scheduler mengambil `config_state FOR UPDATE`, memilih job jatuh tempo dan menjalankan enam pemeriksaan kapasitas sebelum rollback. Klien commit mengambil `FOR SHARE` lalu row lock domain dan menahannya selama sekitar dua milidetik. Job dan hasil asli tetap ditangani transaksi AppMon pada tes regresi.

| Ukuran elapsed pada replay | Sampel per versi | Median sebelum → sesudah | P95 sebelum → sesudah |
|---|---:|---:|---:|
| Perolehan guard scheduler | 36 | 255,83 → 12,40 ms | 406,90 → 132,77 ms |
| Pekerjaan scheduler saat memegang guard | 36 | 125,58 → 3,73 ms | 175,50 → 33,71 ms |
| Perolehan guard commit history | 20 | 368,34 → 11,78 ms | 474,86 → 22,06 ms |
| Pembacaan history | 12 | 15,71 → 1,79 ms | 191,83 → 96,93 ms |
| Pembacaan dashboard | 12 | 137,46 → 4,39 ms | 464,92 → 111,57 ms |

Waktu perolehan guard mencakup eksekusi statement, perjalanan klien, serta waktu scheduler sistem operasi. Log PostgreSQL dengan ambang 1 ms mengonfirmasi antrean row lock pada kedua guard dan tidak mencatat tunggu lock pada kedua query baca. Angka replay menggambarkan persaingan dalam fixture tersebut.

Pada uji terkontrol, transaksi lain menahan guard konfigurasi dan row lock pada satu observasi serta hasil terbaru selama 1,5 detik. Pembacaan history selesai dalam 72,26 ms sebelum perubahan dan 30,70 ms sesudahnya. Dashboard selesai dalam 105,00 ms dan 41,95 ms. Kedua pembaca memakai `lock_timeout=50ms` dan selesai sebelum transaksi penahan melepas lock. Guard scheduler dan guard commit tetap menunggu sekitar 1,44 detik seperti yang diharapkan.

## Verifikasi

- Sebanyak 67 tes library Rust, lima tes integrasi scheduler, digest dan fencing history, serta dua tes endpoint history lulus.
- Tes endpoint memverifikasi empat bentuk filter history, pagination dan total, hasil kosong, hasil terbaru native, dan fallback legacy.
- Tes scheduler mempertahankan pembatasan antrean, penghitungan parent dengan beberapa child, lease, fencing konfigurasi, serta pemrosesan saat SSL digest gagal.
- Pada saat pengukuran BE-04, kapasitas masih dihitung per calon job terjadwal. Penghitungan satu kali per batch dan penyisipan atomik kemudian diverifikasi pada [BE-05 di roadmap](OFI-ROADMAP.md).
