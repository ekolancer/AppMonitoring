# BE-10 · Evaluasi penyimpanan history TimescaleDB

Simulasi memakai PostgreSQL 16.6 dan TimescaleDB 2.17.2 di container Linux amd64 sementara dengan batas 2 CPU, 3 GiB RAM, filesystem database di tmpfs, dan tanpa jaringan. Seluruh migrasi backend diterapkan. Fixture sintetis berisi 504.000 observasi AppMon pada 1.000 domain dan 14.400 observasi dengan bentuk data impor NetWatch pada 100 domain yang sama. Rentang uji mencakup 21 chunk harian dari 1 sampai 21 Januari 2025 UTC. Enam chunk memuat kedua jenis observasi. Backup pengguna dan database operasional berada di luar simulasi.

## Metode

- Isi dan refresh agregat per jam serta per hari sebelum pengukuran. Gunakan `hypertable_size('check_history')` untuk ukuran tabel history beserta indeks dan TOAST. Ukuran agregat, WAL, dan backup berada di luar angka tersebut.
- Kompres 15 chunk pertama dengan batas 16 Januari, memakai pengaturan dari migrasi (`segmentby = domain` dan `orderby = checked_at DESC`). Verifikasi history NetWatch dengan membandingkan jumlah baris dan sidik seluruh kolom yang diurutkan berdasarkan ID dan timestamp.
- Bandingkan waktu eksekusi query SQL dengan `EXPLAIN (ANALYZE, BUFFERS)`. Setiap query memakai satu pemanasan dan 25 pengulangan per kondisi. Angka berlaku untuk fixture lokal dan mencerminkan eksekusi SQL tanpa transport HTTP atau beban tulis.
- Jalankan dua simulasi `drop_chunks` dalam transaksi dengan savepoint terpisah. Skenario pertama memakai batas 16 Januari. Skenario kedua memakai awal chunk harian pertama yang berisi baris NetWatch (5 Januari). Identifikasi bentuk baris lama memakai `result_json IS NULL`, sesuai fallback history aplikasi. Ukur ukuran sebelum rollback dan verifikasi bahwa rollback memulihkan fixture.

## Hasil

| Skenario | Ukuran history (MiB) | Observasi tersisa | Baris NetWatch tersisa |
| --- | ---: | ---: | ---: |
| Baseline | 255,14 | 518.400 | 14.400 |
| Kompresi 15 chunk | 104,95 | 518.400 | 14.400 |
| Kompresi dan retensi sampai 16 Januari | 71,79 | 144.000 | 0 |
| Kompresi dan retensi sampai 5 Januari | 96,11 | 422.400 | 14.400 |

Kompresi menghemat 58,9% untuk seluruh hypertable dan 82,5% pada 15 chunk yang dikompresi. Batas 5 Januari menghapus empat chunk yang hanya berisi 96.000 observasi AppMon dan menghemat 8,84 MiB lagi atau 8,4% dari ukuran setelah kompresi. Sidik seluruh kolom history NetWatch identik setelah kompresi, setelah retensi dengan batas 5 Januari, dan setelah rollback. Simulasi 16 Januari menghapus 15 chunk, termasuk enam chunk yang memuat seluruh fixture NetWatch. Ringkasan harian sebelum 16 Januari tetap memuat 374.400 observasi pada kedua skenario sebelum refresh berikutnya. Setelah rollback, seluruh 518.400 observasi tersedia kembali dan job kompresi maupun retensi absen.

| Query | Baseline median / P95 (ms) | Kompresi median / P95 (ms) | Kompresi dan batas 5 Januari median / P95 (ms) |
| --- | ---: | ---: | ---: |
| 100 baris history per domain, 5–11 Januari | 0,073 / 0,082 | 0,335 / 0,389 | 0,332 / 0,353 |
| 100 baris history per domain, 16–21 Januari | 0,094 / 0,105 | 0,092 / 0,104 | 0,091 / 0,096 |
| History NetWatch terakhir per domain | 0,074 / 0,088 | 0,542 / 0,663 | 0,494 / 0,524 |
| Tren harian per domain, 5–21 Januari | 0,035 / 0,044 | 0,041 / 0,050 | 0,036 / 0,040 |

Biaya kompresi paling terlihat pada history lama dan pencarian hasil NetWatch terakhir. Median blok yang dibaca dari shared buffers naik dari 87 ke 246 untuk history lama dan dari 25 ke 468 untuk hasil NetWatch terakhir. Median blok yang perlu dimuat ke shared buffers adalah nol pada semua skenario.

Sepuluh tes integrasi di database sementara kedua lulus, mencakup analytics TimescaleDB, history dan fallback dashboard, importer NetWatch reguler dan streaming, serta regresi konfigurasi dan domain. Uji importer memakai fixture tersendiri dari benchmark penyimpanan.

## Keputusan operasional

Pertahankan retensi otomatis dalam keadaan nonaktif selama history NetWatch berada di hypertable yang sama. Retensi berbasis umur bekerja pada rentang waktu chunk. Seiring waktu, batas berjalan dapat melewati chunk yang memuat history NetWatch. Batas tetap yang diuji hanya membuktikan skenario pada fixture. Opsi operator `storage-policy --raw-days` memasang retensi berbasis umur dan dapat menjangkau data impor. Simulasi ini hanya menetapkan keputusan operasional untuk mempertahankan seluruh history. Pengamanan teknis sebelum aktivasi memerlukan mekanisme yang mengecualikan data impor secara permanen. [Referensi TimescaleDB untuk drop_chunks](https://www.tigerdata.com/docs/api/latest/hypertable/drop_chunks)

Untuk uji kompresi lanjutan, gunakan salinan data yang terisolasi dan ukur query history lama dengan distribusi observasi aktual. Ukuran per chunk dan jumlah observasi per domain memengaruhi tingkat kompresi. Uji retensi selanjutnya perlu memastikan history NetWatch sudah berada di penyimpanan yang terlindungi dan dapat dibaca kembali. Jendela refresh agregat harus berada di luar rentang data yang sudah dihapus agar materialisasi lama tetap tersedia. [Dokumentasi retensi dan continuous aggregates](https://www.tigerdata.com/docs/learn/data-lifecycle/data-retention/data-retention-with-continuous-aggregates)
