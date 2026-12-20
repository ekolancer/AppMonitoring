# BE-06 — Cadangan koneksi API dan worker

## Pengukuran awal

Fixture TimescaleDB sementara berisi 500 domain dan 200.000 observasi native serta legacy. Backend dijalankan dengan dua thread Tokio dan kuota dua CPU. Database memakai dua CPU pada pengujian awal. Selama 15 detik per profil, 24 klien menjalankan handler AppMon yang terautentikasi untuk history, history beserta total, status scheduler, dan hasil terbaru. Scheduler menjalankan probe HTTPS sintetis dengan jeda respons 750 ms. Setiap profil menggunakan schema baru dan workload yang sama.

Satu tugas per pool mencatat penggunaan dan waktu akuisisi langsung. Sampel mencakup waktu antre, koneksi baru jika diperlukan, dan waktu penjadwalan tugas. Akuisisi sampel dilepas segera. Sampel jenuh berarti tidak ada koneksi idle pada saat diamati dan pool sudah mencapai batas. Jumlah request API dihitung hingga request terakhir yang sudah diajukan selesai. Hasil scheduler dihitung dalam jendela tetap 15 detik.

| Profil | P95 akuisisi API | P95 akuisisi worker | Sampel jenuh API / worker | API sukses | P95 respons API | Hasil scheduler |
|---|---:|---:|---|---:|---:|---:|
| Bersama 10 | 48,20 ms | Pool bersama | 257/261 | 5.438 | 102,22 ms | 80 |
| API 6 + worker 6 | 59,06 ms | 9,13 ms | 236/237 · 5/483 | 4.977 | 107,93 ms | 128 |
| API 8 + worker 6 | 55,65 ms | 9,50 ms | 243/244 · 11/466 | 5.021 | 108,56 ms | 120 |
| API 8 + worker 8 | 59,85 ms | 15,24 ms | 226/230 · 0/458 | 4.648 | 117,73 ms | 112 |

Tidak ada respons API gagal atau timeout akuisisi pada sampel keempat profil. Puncak koneksi sibuk mengikuti batas API di semua profil. Puncak worker adalah 6 pada masing-masing profil terpisah, termasuk saat pool worker menyediakan 8 koneksi.

## Kebijakan runtime

- API mendapat maksimal **6 koneksi** dengan batas akuisisi **1.200 ms**. Worker mendapat maksimal **6 koneksi** dengan batas akuisisi **800 ms**. Pool terpisah mencadangkan kapasitas untuk tiap peran. Total maksimum runtime adalah 12 koneksi per proses.
- Profil 6+6 dipilih karena menghasilkan paling banyak observasi scheduler pada pengukuran awal. Dibandingkan pool bersama, throughput API turun sekitar 8,5% dan P95 respons API naik sekitar 5,7 ms. Profil 8+6 memakai dua koneksi tambahan dan hanya menambah 44 respons API pada run ini.
- Batas waktu akuisisi menyisakan jarak dari P95 yang terukur sekaligus membatasi waktu antre ketika pool penuh. Timeout statement 5 detik dan timeout lock 2 detik tetap dipakai. Koneksi dibuka sesuai kebutuhan dan kedua pool ditutup setelah drain.
- Monitoring, pemindaian keamanan, backup terjadwal, dan worker alert menggunakan pool worker. API, autentikasi dan readiness memakai pool API. Perintah CLI masih memakai pool tersendiri dengan kebijakan sebelumnya.
- Endpoint metrik internal memiliki gauge `app_mon_db_pool_connections` dengan label `role` dan `state` untuk `open`, `idle`, `in_use` dan `limit`. `app_mon_db_connections` menunjukkan total koneksi terbuka runtime.

## Verifikasi

Pengukuran ulang membandingkan pool bersama dengan factory pool produksi dan jalur pemilihan pool yang dipakai runtime. Kuota database pada uji ulang disamakan dengan Compose, yaitu 1,5 CPU dan RAM 3 GiB. Pool runtime juga diuji dengan menahan keenam koneksi pada satu peran, meminta satu koneksi tambahan, lalu menjalankan query pada pool peran yang lain.

Untuk mengulang test fixture, siapkan TimescaleDB disposable dan sertifikat HTTPS sintetis sesuai [panduan BE-01](OFI-BE-01-BASELINE.md). Jalankan pengujian secara sekuensial.

```sh
cargo test --locked -p app-mon-backend --lib scheduler_api_pool_be06 -- --ignored --nocapture --test-threads=1
cargo test --locked -p app-mon-backend --lib runtime_pool_reserve_and_acquire_timeouts_be06 -- --ignored --nocapture
```

### Hasil pada kuota database Compose

| Profil | P95 akuisisi API | P95 akuisisi worker | Sampel jenuh API / worker | API sukses | P95 respons API | Hasil scheduler |
|---|---:|---:|---|---:|---:|---:|
| Bersama 10 | 67,03 ms | Pool bersama | 243/245 | 4.987 | 111,24 ms | 77 |
| Runtime API 6 + worker 6 | 65,67 ms | 12,03 ms | 223/224 · 2/477 | 4.676 | 112,48 ms | 120 |

Kedua profil selesai tanpa respons gagal atau timeout akuisisi pada beban ukur. Profil terpisah menghasilkan 43 observasi scheduler tambahan dan menyelesaikan 311 request API lebih sedikit. Pool API masih jenuh pada hampir semua sampel. Hasil ini menunjukkan manfaat cadangan bagi worker pada workload yang diuji, dengan tradeoff pada jumlah request API yang selesai.

Pada uji kejenuhan terkontrol, akuisisi tambahan di pool API berakhir dengan timeout setelah 1.203 ms, sementara probe worker selesai dalam 20 ms. Akuisisi tambahan di pool worker berakhir setelah 801 ms, dengan probe API selesai dalam kurang dari 1 ms. Setelah koneksi yang ditahan dilepas, kedua pool bisa melayani query lagi. Tes juga memverifikasi label kedua peran pada endpoint metrik.

Sebanyak 67 tes library Rust, tujuh tes regresi TimescaleDB, serta dua tes verifikasi kebijakan pool runtime lulus.
