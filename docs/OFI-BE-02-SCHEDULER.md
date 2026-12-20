# Scheduler dan metrik antrean

## Pengisian slot worker

Worker mengecek antrean kembali setelah probe selesai. Jeda 25 ms memberi kesempatan beberapa probe yang selesai berdekatan untuk berbagi satu siklus pengisian. Rekonsiliasi jadwal dan pemulihan lease tetap berjalan berkala pada interval satu detik. Pemeriksaan konsistensi pada admission dan claim, batas delapan slot, batas dua slot manual, serta urutan jadwal terlama tetap berlaku.

## Cara membaca metrik

- **Lag jadwal** adalah waktu dari slot yang dijadwalkan hingga job mulai diklaim. Histogram merekam klaim job terjadwal, termasuk klaim ulang setelah kegagalan. Bucket mencapai 900 detik dan memiliki bucket tak terbatas untuk nilai yang lebih besar. Hasil P95 dari histogram adalah perkiraan.
- **Jadwal jatuh tempo** di `GET /monitor/status` terdapat pada `schedule.due_domains`. `schedule.overdue_slots` menghitung interval yang sudah lewat di belakang slot berikutnya untuk jadwal aktif. `schedule.coalesced_slots` menjumlahkan counter penggabungan pada baris jadwal yang masih aktif.
- **Ukur antrean** melalui `pending_jobs`, `running_jobs`, dan `queue.oldest_pending_seconds`. Umur dihitung sejak job tertua diajukan dan bernilai `null` ketika antrean monitoring kosong. Domain yang sudah jatuh tempo bisa belum memiliki job. Periksa `schedule.due_domains` bersama kedalaman antrean.
- **Utilisasi worker** ada di `queue.worker_utilization_ratio`, yaitu jumlah job monitoring berjalan dibagi kapasitas delapan slot.
- **Penolakan kapasitas** ada di `queue.capacity_rejections_total` dan `app_mon_job_queue_capacity_rejections_total`. Counter mencakup pemeriksaan kapasitas antrean bersama yang mengembalikan `QUEUE_FULL`, termasuk admission terjadwal yang ditunda. Counter dihitung per proses dan kembali ke nol saat restart.

P95 lag jadwal selama lima menit dapat dihitung dari endpoint metrik dengan PromQL berikut. Persentil diperkirakan menggunakan batas bucket histogram.

```promql
histogram_quantile(
  0.95,
  sum by (le) (rate(app_mon_scheduler_start_lag_seconds_bucket[5m]))
)
```

## Perbandingan dengan baseline BE-01

Metode dan batas uji mengikuti [baseline BE-01](OFI-BE-01-BASELINE.md). Hasil di bawah membandingkan dua run pada build debug dengan jendela 30 detik per skenario. P95 tunggu hanya mencakup job yang mulai dalam jendela uji.

| Domain | Profil | Domain teramati sebelum → sesudah | P95 tunggu sebelum → sesudah (detik) | P95 probe sesudah (ms) | Puncak antrean sebelum → sesudah | Puncak CPU / RAM backend | Puncak CPU / RAM DB |
|---:|---|---:|---:|---:|---:|---:|---:|
| 100 | normal | 100 → 100 | 23.15 → 24.63 | 21.4 | 7 → 1 | 4.4% / 27.1 MiB | 10.4% / 270.4 MiB |
| 100 | slow | 100 → 100 | 25.50 → 23.31 | 763.5 | 7 → 39 | 10.0% / 26.8 MiB | 16.9% / 256.7 MiB |
| 100 | timeout | 16 → 16 | 20.72 → 20.77 | 10209.7 | 85 → 88 | 33.0% / 27.7 MiB | 7.5% / 244.2 MiB |
| 500 | normal | 224 → 500 | 28.16 → 24.90 | 17.6 | 8 → 6 | 33.3% / 28.3 MiB | 50.9% / 300.4 MiB |
| 500 | slow | 224 → 288 | 28.59 → 28.92 | 761.5 | 0 → 92 | 12.0% / 28.1 MiB | 21.7% / 308.9 MiB |
| 500 | timeout | 16 → 16 | 21.03 → 20.82 | 10197.8 | 92 → 92 | 3.0% / 28.4 MiB | 30.3% / 301.8 MiB |
| 1000 | normal | 224 → 1000 | 28.50 → 26.12 | 16.8 | 3 → 8 | 76.7% / 28.7 MiB | 69.9% / 372.4 MiB |
| 1000 | slow | 216 → 288 | 28.17 → 29.02 | 760.4 | 2 → 93 | 11.2% / 28.7 MiB | 22.7% / 362.6 MiB |
| 1000 | timeout | 16 → 16 | 21.20 → 20.63 | 10219.9 | 92 → 92 | 7.0% / 28.7 MiB | 14.9% / 320.3 MiB |

Pengisian slot yang lebih cepat meningkatkan cakupan pada domain yang merespons normal. Pada profil lambat, throughput membaik sambil mendorong antrean tertunda mendekati kapasitas. Pada profil timeout, kedelapan slot tetap terisi dan jumlah domain teramati tetap 16. CPU yang tersampel pada skenario 1.000 domain normal juga naik seiring lebih banyak pekerjaan diproses dalam jendela yang sama.

Putaran pengisian slot ini mempertahankan pemeriksaan awal yang segera jatuh tempo dan urutan jadwal terlama. Kebijakan akhir pada bagian berikut menyelesaikan penyebaran, prioritas, dan pemicu rekonsiliasi. Perubahan berikutnya perlu menguji ukuran refill terhadap jumlah slot yang tersedia, terutama untuk profil lambat, sambil menjaga kapasitas pemeriksaan manual.

Kesembilan skenario lulus. Sebanyak 66 tes library backend dan empat tes integrasi scheduler serta SSL digest pada TimescaleDB sementara juga lulus. Tes integrasi mencakup lease dan batas concurrency, job yang digabung, antrean penuh, serta penyimpanan hasil saat SSL digest gagal.

## Penyelesaian kebijakan jadwal BE-02

- **Jadwal awal.** Domain baru atau domain yang revisi jadwal maupun generasinya berubah mendapat slot otomatis pertama 1–15 detik setelah rekonsiliasi. Identitas domain menentukan offset. Slot berikutnya memakai fase berulang yang disebarkan sepanjang interval domain. Rekonsiliasi tanpa perubahan tetap memakai slot yang sudah ada. Tombol pemeriksaan manual tetap dapat digunakan segera setelah domain didaftarkan.
- **Prioritas kritis.** Tambahkan tag `monitor-critical` di kolom Tags pada Domain Management, dipisahkan dengan koma dari tag lain. Huruf besar dan kecil diperlakukan sama. Tag memberi keuntungan urutan setara lima detik saat admission. Domain tetap harus jatuh tempo sebelum dapat masuk antrean. Domain reguler yang jatuh tempo lebih dari lima detik lebih awal tetap diproses terlebih dahulu. Prioritas tidak membatalkan job yang sudah mengantre atau sedang berjalan.
- **Perubahan konfigurasi.** Mutasi pengaturan dan perubahan domain memberi sinyal ke scheduler setelah transaksi berhasil. Worker merekonsiliasi jadwal pada kesempatan berikutnya dan tetap memeriksa secara berkala untuk menangani perubahan dari proses lain. Job otomatis dari revisi lama ditolak saat claim dan dibatalkan pada rekonsiliasi. Pemeriksaan yang sudah berjalan tetap mengikuti aturan lease dan validasi hasil yang ada.

Uji pembanding di bawah mempertahankan kondisi [baseline BE-01](OFI-BE-01-BASELINE.md) dengan memaksa semua domain jatuh tempo bersama pada awal jendela 30 detik. Jadwal disiapkan sebelum stopwatch dimulai agar skenario tidak ikut tersebar oleh aturan baru. Penyebaran alami diuji terpisah dalam regresi integrasi, bersama prioritas terbatas, kemajuan domain reguler, dan perubahan interval lewat API.

| Domain | Profil | Domain teramati BE-01 → refill → final | P95 tunggu BE-01 → final (s) | P95 probe final (ms) | Puncak antrean final | Puncak CPU / RAM backend | Puncak CPU / RAM DB |
|---:|---|---:|---:|---:|---:|---:|---:|
| 100 | normal | 100 → 100 → 100 | 23.15 → 26.04 | 21.5 | 1 | 9.8% / 25.6 MiB | 14.6% / 263.0 MiB |
| 100 | slow | 100 → 100 → 100 | 25.50 → 25.70 | 763.3 | 56 | 10.5% / 26.2 MiB | 22.8% / 256.9 MiB |
| 100 | timeout | 16 → 16 → 16 | 20.72 → 20.68 | 10217.4 | 85 | 9.7% / 27.0 MiB | 117.4% / 257.0 MiB |
| 500 | normal | 224 → 500 → 500 | 28.16 → 25.04 | 17.8 | 8 | 40.9% / 28.0 MiB | 50.1% / 313.8 MiB |
| 500 | slow | 224 → 288 → 288 | 28.59 → 28.92 | 761.2 | 93 | 11.0% / 28.5 MiB | 16.8% / 299.8 MiB |
| 500 | timeout | 16 → 16 → 16 | 21.03 → 20.70 | 10207.7 | 92 | 7.3% / 28.5 MiB | 51.1% / 290.6 MiB |
| 1000 | normal | 224 → 1000 → 1000 | 28.50 → 24.25 | 16.6 | 8 | 70.8% / 28.9 MiB | 56.2% / 379.5 MiB |
| 1000 | slow | 216 → 288 → 288 | 28.17 → 28.89 | 760.8 | 92 | 11.7% / 27.9 MiB | 75.8% / 370.3 MiB |
| 1000 | timeout | 16 → 16 → 16 | 21.20 → 20.61 | 10214.9 | 92 | 8.6% / 27.8 MiB | 15.4% / 361.6 MiB |

Hasil akhir mempertahankan cakupan yang dicapai pada putaran pengisian slot. Untuk 1.000 domain normal, P95 waktu tunggu turun dari 28,50 detik pada BE-01 menjadi 24,25 detik pada versi akhir. Profil lambat mencapai 288 domain, dengan 92 job tertunda pada puncak sampel. Profil timeout tetap memberi hasil untuk 16 domain dengan delapan slot worker. Persentase CPU mengikuti satuan Docker, dengan 100% setara satu inti CPU.

Verifikasi akhir mencakup 66 tes library Rust, empat tes integrasi TimescaleDB, dan satu tes benchmark dengan sembilan skenario. Regresi menguji jarak jadwal awal, fase berulang, urutan domain kritis dan reguler, sinyal setelah perubahan interval lewat API, penolakan klaim dengan revisi lama, dan pembatalan job usang saat rekonsiliasi.
