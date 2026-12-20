# Baseline BE-01 — Lonjakan pemeriksaan terjadwal

## Metode

- Sembilan skenario berurutan menggunakan 100, 500, dan 1.000 domain. Semua domain pada setiap skenario jatuh tempo bersamaan saat worker dimulai. Jendela pengukuran 30 detik dihitung dari waktu database sebelum worker dimulai. Setiap skenario memakai schema kosong tersendiri.
- Profil HTTPS memberi respons valid setelah jeda 10 ms untuk profil normal dan 750 ms untuk profil lambat. Profil timeout menahan header selama 30 detik agar klien mencapai batas tunggunya. Semua domain sintetis diarahkan ke fixture loopback dalam proses tes dengan sertifikat wildcard tepercaya. Fixture memakai jalur TCP, TLS dan HTTP yang sama dengan probe biasa. Waktu DNS jaringan nyata tidak tercakup.
- Interval jadwal 60 detik, timeout job 20 detik, 8 slot scheduler dan pool maksimum 10 koneksi. Hanya job terjadwal yang digunakan. CPU dan memori kedua container disampel dengan `docker stats --no-stream` selama skenario.
- Lingkungan uji menggunakan Apple M5 10 core dan RAM 16 GB dengan OrbStack. Container Linux AMD64 berjalan pada host ARM64. Batas CPU 2 vCPU per container. Batas RAM 1 GiB untuk backend dan fixture, serta 1,5 GiB untuk TimescaleDB 2.17.2. Backend dibangun menggunakan Rust 1.100.0 dalam profil tes debug. Data historis, trafik pengguna, restore, dan pengiriman notifikasi eksternal tidak disimulasikan.

**P95 tunggu** dihitung dari awal skenario sampai job mulai. Hanya job yang sudah mulai dalam jendela yang masuk persentil. **P95 probe** berasal dari durasi pemeriksaan yang tersimpan dalam history. Domain yang belum mendapat hasil tetap tercermin pada kolom hasil. Puncak antrean diambil dari sampling tiap detik sehingga lonjakan di antara sampel bisa terlewat.

## Menjalankan ulang

Gunakan TimescaleDB disposable dengan nama database berawalan `phase3_`. Siapkan sertifikat TLS mandiri dengan SAN `DNS:*.fixture.example` dan `CA:FALSE`. Berikan sertifikat DER lewat `APPMON_BASELINE_CERT` dan private key PKCS#8 DER lewat `APPMON_BASELINE_KEY`. Gunakan kunci fixture yang baru setiap kali dan simpan di luar repository. Siapkan `TEST_DATABASE_URL` dan jalankan dari root repository.

```sh
cargo test --locked -p app-mon-backend --lib scheduler_baseline_be01 -- --ignored --nocapture
```

Default `APPMON_BASELINE_SECONDS` adalah 30 detik. Jalankan sembilan skenario secara sekuensial. Catat profil mesin dan image, serta kumpulkan sampel CPU dan RAM sepanjang pengujian. Untuk mengukur dampak optimasi, gunakan kembali setup, interval, dan jendela yang sama.

## Hasil

| Domain | Profil | Hasil / domain teramati | Timeout | P95 probe (ms) | P95 tunggu (dtk) | Antrean / job aktif puncak | CPU / RAM backend | CPU / RAM DB |
|---:|---|---:|---:|---:|---:|---:|---:|---:|
| 100 | normal | 133 / 100 | 0 | 36.8 | 23.15 | 7 / 3 | 19.1% / 24.7 MiB | 38.2% / 256.5 MiB |
| 100 | slow | 134 / 100 | 0 | 771.8 | 25.50 | 7 / 8 | 34.8% / 27.5 MiB | 44.5% / 242.5 MiB |
| 100 | timeout | 16 / 16 | 16 | 10197.2 | 20.72 | 85 / 8 | 8.8% / 28.3 MiB | 14.7% / 195.8 MiB |
| 500 | normal | 224 / 224 | 0 | 19.6 | 28.16 | 8 / 5 | 7.0% / 28.3 MiB | 8.5% / 237.6 MiB |
| 500 | slow | 224 / 224 | 0 | 761.5 | 28.59 | 0 / 8 | 8.5% / 28.4 MiB | 69.7% / 251.9 MiB |
| 500 | timeout | 16 / 16 | 16 | 10203.7 | 21.03 | 92 / 8 | 7.0% / 26.1 MiB | 12.6% / 195.8 MiB |
| 1000 | normal | 224 / 224 | 0 | 19.3 | 28.50 | 3 / 5 | 6.5% / 28.3 MiB | 49.8% / 268.6 MiB |
| 1000 | slow | 216 / 216 | 0 | 761.2 | 28.17 | 2 / 8 | 8.5% / 28.3 MiB | 24.6% / 267.9 MiB |
| 1000 | timeout | 16 / 16 | 16 | 10215.0 | 21.20 | 92 / 8 | 2.8% / 27.8 MiB | 19.9% / 253.7 MiB |

Sampel sumber daya per skenario: 7, 8, 7, 7, 8, 7, 8, 7, 7.

Hasil menghitung seluruh observasi yang tersimpan selama jendela, termasuk pemeriksaan ulang pada domain yang sama. Karena jadwal berkala memiliki offset per domain, jumlah hasil pada skenario 100 domain dapat melebihi jumlah domain unik. Puncak CPU dan RAM pada tabel berasal dari sampel dan dapat terjadi pada waktu yang berbeda.

## Optimasi berikutnya

1. **BE-02 — Perbaiki cadence scheduler.** Dahulukan jalur admission dan dispatch. Pada profil normal, 500 dan 1.000 domain sama-sama menghasilkan 224 observasi dalam 30 detik dengan P95 probe sekitar 20 ms. Angka itu konsisten dengan batas batch 8 dan jeda scheduler 1 detik. Ukur waktu slot menganggur dan jumlah job yang masuk per siklus sebelum mengubah cadence. Pertahankan queue guard, lease, idempotensi, serta urutan domain yang sudah lama menunggu. Uji refill ketika slot kosong dan penyebaran jadwal awal agar lonjakan registrasi massal mereda.
2. **BE-15 dan BE-16 — Tambahkan metrik saat mengerjakan scheduler.** Gunakan durasi dari `scheduled_for` ke `started_at`, umur job tertua, slot yang terisi, penolakan dan slot yang digabung. Pada pengujian ini antrean job hanya mencakup domain yang sudah mendapat job, sehingga antrean pendek masih bisa menyembunyikan banyak domain yang sudah jatuh tempo.
3. **BE-03 — Uji batas concurrency setelah itu.** Pada profil timeout, kedelapan slot penuh dan P95 probe sekitar 10 detik. Percepatan admission sendiri tidak menambah slot untuk beban ini. Uji beberapa batas concurrency dengan profil yang sama sambil memeriksa beban DB, kehilangan lease dan kapasitas yang tersedia saat ada pemeriksaan manual.
4. **BE-04 dan BE-05 — Profilkan query sebelum mengubahnya.** Ukur lock wait dan biaya admission per batch, terutama saat antrean mendekati 100. Data baseline ini belum mengisolasi biaya query atau lock.

Pada pengukuran ulang, bandingkan domain unik yang mendapat hasil, P95 tunggu, penggunaan CPU/RAM serta jumlah job ganda atau tertahan. Jalankan pengujian durasi lebih panjang pada build release dan jaringan yang representatif sebelum menarik kesimpulan kapasitas produksi.
