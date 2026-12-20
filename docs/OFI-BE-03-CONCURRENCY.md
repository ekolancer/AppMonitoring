# BE-03 — Concurrency scheduler dan pemeriksaan manual

## Konfigurasi dan pembagian kapasitas

- Gunakan `scheduler_max_concurrent` dan `bulk_max_concurrent` pada API konfigurasi AppMon. Nilai default masing-masing 8 probe monitoring dan 2 probe manual. Batas atas masing-masing tetap 8 dan 2 untuk memanfaatkan kapasitas yang sudah tersedia pada worker dan transport.
- Untuk 2–8 slot, batas manual efektif adalah nilai terkecil antara `bulk_max_concurrent` dan total slot dikurangi satu. Slot sisanya tersedia untuk probe terjadwal. Saat slot tersedia, job manual dapat mendahului backlog terjadwal hingga mencapai batas manual. Urutan pengajuan tetap berlaku di dalam setiap jenis job.
- Konfigurasi lama dengan satu slot melayani kedua jenis pemeriksaan secara serial berdasarkan urutan pengajuan. Gunakan minimal dua slot jika perlu memproses kedua jenis pemeriksaan secara bersamaan.
- Claim membaca konfigurasi yang tersimpan dan jumlah job aktif dalam transaksi dengan pengunci antrean yang sama. Jika jumlah job aktif melampaui batas yang baru diturunkan, claim berikutnya menunggu kapasitas tersedia. Validasi revisi dan lease untuk job yang sedang berjalan tetap berlaku.
- Antrean bersama berkapasitas 100 entri. Job monitoring terjadwal dapat memakai paling banyak 96 entri, sehingga masih ada ruang untuk satu batch dengan tiga target manual dan satu parent selama kapasitas tersebut tersedia. Job monitoring manual dapat memakai paling banyak 92 entri, sehingga job manual tidak bisa mengambil delapan entri terakhir. Jenis job lain tetap mengikuti batas antrean bersama.
- `GET /monitor/status` menampilkan batas efektif dan memakai batas total tersebut sebagai penyebut utilisasi worker. Counter penolakan kapasitas juga mencakup saat kelompok job mencapai batasnya.

Contoh payload untuk `PUT /config` dengan sesi admin.

```json
{
  "config": {
    "scheduler_max_concurrent": 6,
    "bulk_max_concurrent": 2
  }
}
```

## Metode benchmark

Setiap skenario menggunakan 500 domain terjadwal yang jatuh tempo serentak dalam TimescaleDB terisolasi. Profil normal memakai respons HTTPS lokal 10 ms selama jendela 30 detik. Profil timeout menahan header 30 detik dan memakai jendela 45 detik. Dalam profil timeout, tes mengirim satu batch manual dengan tiga domain yang juga timeout, sesudah job terjadwal mencapai 96 entri dan seluruh slot aktif. Pengaturan untuk setiap skenario diterapkan lewat API konfigurasi. Target fixture manual dikeluarkan dari jadwal otomatis selama pengukuran.

Lingkungan uji mengikuti [benchmark BE-02](OFI-BE-02-SCHEDULER.md), dengan build Rust debug pada Linux AMD64 di OrbStack dan batas dua CPU per container. Batas RAM backend dan database masing-masing 1 GiB dan 1,5 GiB. Sampling concurrency dan antrean dilakukan setiap satu detik pada profil normal dan setiap 250 ms pada profil campuran. Puncak CPU dan RAM disampel terpisah dengan Docker. Domain teramati adalah domain unik dengan hasil tersimpan dalam jendela. Jumlah observasi bisa lebih besar karena pemeriksaan berkala berikutnya.

Untuk menjalankan ulang, siapkan sertifikat wildcard dan database disposable mengikuti [panduan baseline](OFI-BE-01-BASELINE.md), lalu jalankan:

```sh
cargo test --locked -p app-mon-backend --lib scheduler_concurrency_be03 -- --ignored --nocapture
```

## Hasil

| Slot | Profil | Domain terjadwal teramati | Hasil manual | Terjadwal saat 2 manual aktif | Tunggu manual pertama (s) | Puncak aktif | Puncak pending | P95 probe (ms) | Puncak CPU / RAM backend | Puncak CPU / RAM DB |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 4 | normal | 500 | 0 | — | — | 4 | 94 | 17.6 | 51.4% / 28.7 MiB | 37.4% / 276.0 MiB |
| 4 | timeout | 13 | 3 | 2 | 10.09 | 4 | 95 | 10193.5 | 6.2% / 30.1 MiB | 10.2% / 261.0 MiB |
| 6 | normal | 500 | 0 | — | — | 6 | 45 | 17.6 | 8.8% / 30.6 MiB | 37.7% / 317.8 MiB |
| 6 | timeout | 21 | 3 | 4 | 10.06 | 6 | 93 | 10214.2 | 7.9% / 31.4 MiB | 14.0% / 309.2 MiB |
| 8 | normal | 500 | 0 | — | — | 8 | 3 | 17.5 | 67.2% / 31.9 MiB | 12.0% / 349.5 MiB |
| 8 | timeout | 29 | 3 | 6 | 10.09 | 8 | 91 | 10202.4 | 7.3% / 31.8 MiB | 13.9% / 312.5 MiB |

Kolom terjadwal saat dua manual aktif menunjukkan jumlah maksimum probe terjadwal yang teramati bersamaan pada kondisi itu. CPU dilaporkan dalam satuan Docker, dengan 100% setara satu inti. Karena sampel CPU dan memori berasal dari satu run per profil, gunakan angka tersebut bersama kedalaman antrean dan cakupan hasil.

Pada profil normal, ketiga konfigurasi mencakup 500 domain dalam 30 detik. Pada profil campuran, ketiga pemeriksaan manual menyimpan hasil timeout di setiap konfigurasi. Seluruhnya diselesaikan dalam jendela 45 detik, dan manual pertama mulai sekitar 10,1 detik setelah pengajuan saat semua slot awal terisi. Batas 8 dengan 2 manual memberikan cakupan terjadwal tertinggi pada profil timeout, sehingga 8 total dan 2 manual tetap menjadi default. Batas 4 dan 6 bisa digunakan ketika operator perlu mengurangi jumlah pemeriksaan bersamaan.

Verifikasi akhir mencakup 67 tes library Rust, empat tes integrasi TimescaleDB, dan satu pengujian benchmark dengan enam skenario. Regresi juga memverifikasi bahwa antrean manual pada batas kelasnya masih menyisakan delapan entri untuk job terjadwal.
