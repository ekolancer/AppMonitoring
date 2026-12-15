# Diagnosis backup dan I/O G10 — 12 Desember 2026

## Sumber pg_dump 02:00

Database NetWatch produksi mencatat backup ID 353, `netwatch-backup-20261211-190000.dump`, sukses dengan 25.323.607 byte pada `2026-12-12T02:00:00.001092+07:00`. Dua backup sebelumnya juga tepat pukul 02:00 WIB. Konfigurasi NetWatch adalah mode daily, waktu 02:00, zona Asia/Jakarta. Ini cocok dengan proses pg_dump PID 3861484 yang menghentikan run malam sebelumnya.

Pada pemeriksaan 12 Desember sekitar 08:19 WIB, `netwatch-db-prod.app_config.auto_backup_enabled` sudah false, sesuai perubahan operator. Agent tidak mengubah konfigurasi maupun menghentikan layanan produksi. Log scheduler tetap dapat menampilkan “Next auto-backup” saat disabled: implementasi NetWatch memeriksa enabled setelah waktu tunggu berakhir, sebelum menjalankan backup. Log tersebut sendiri bukan bukti backup masih aktif.

AppMon dev merupakan sumber backup terpisah: enabled true, interval 24 jam, startup false, last scheduled `2026-12-11T07:01:00.456521Z`. Karena itu, jendela sebelum backup 12 Desember 14:01 WIB tidak cukup untuk G10 penuh. Pilihan ulang adalah setelah slot tersebut: 14:30 WIB, dengan anggaran sembilan jam dan deadline 13 Desember 00:00 WIB. Launcher harus memeriksa clock aktual kembali; proyeksi check-only bukan bukti slot backup sudah selesai.

Cron akun pc memuat webmon pukul 07:00/14:00; jadwal ini juga berada di luar jendela ulang. System timers dan `/etc/crontab` diperiksa. Crontab privat root tidak dapat dibaca tanpa password sudo, sehingga inventaris jadwal host tidak diklaim lengkap. Detektor proses backup tetap aktif sepanjang run. Tidak ada jadwal diubah untuk menyembunyikan bentrok.

## Penyebab tekanan I/O mixed

Run malam memperlihatkan peningkatan iowait segera setelah agent bergabung pada mixed pukul 21:03 WIB, jauh sebelum backup pukul 02:00. Rata-rata per jam UTC 14–18 sekitar 13,68–16,82%; normal sekitar 0,46%.

Reproduksi baseline memakai kandidat lama, namespace `appmon-dev-io-diag-20261212011836-1438f7`, mode smoke. Satu agent menghasilkan 97 versi health.json dalam 10 detik. Scanner memanggil health_file setiap poll 100 ms; atomic_json melakukan fsync file dan direktori. Lima puluh agent di satu disk menghasilkan hampir 1.000 sync/detik hanya untuk snapshot health.

Pada dua interval baseline berurutan, cgroup agent menambah sekitar 30,8 dan 31,4 MB write serta sekitar 7.500 operasi write per interval. Container lain yang diamati jauh lebih kecil. Delta CPU yang bersamaan menunjukkan iowait sekitar 34%. Ini menguatkan kontribusi snapshot health terhadap tekanan disk; bukan bukti bahwa seluruh I/O host selalu berasal dari agent.

## Perbaikan dan pengujian

`agent/src/runtime.rs`: publikasi health berkala dibatasi sekali per detik. Publikasi awal, rekonsiliasi dan shutdown tetap tersedia. Spool, baseline, receipt, rename atomik, dan semua fsync tetap dipertahankan. Perubahan hanya membatasi frekuensi snapshot; jalur pengiriman event dan scan tidak diperlambat.

Tes regresi menjalankan scanner nyata: snapshot tidak berubah selama 400 ms idle, lalu tetap diperbarui setelah interval publikasi. Sebelum fix, 29 tes lolos dan tes ini gagal. Setelah fix, seluruh 30 tes agent lulus pada Docker Linux AMD64 di Mac (emulasi). Seluruh 68 tes harness lulus secara native di Ubuntu. Percobaan harness lokal terkena larangan bind loopback sandbox; hasil native Ubuntu menjadi bukti yang dipakai.

Image agent release: `sha256:9b0c5d86986fbed93dcdc3bbbb0c5fef44d3020a99d1c41a7ef5c803e7d2f8b2`.
Image verification: `sha256:e7d3e9f97ec7c793806bbb89e6422f54ee2c525c7641b9612721ad5450af182e`.
SHA256 arsip transfer image: `d022b56cf1ecba12002b50f7c6b852ba63f2e133945a435750ee1fa1243085c6`, cocok di Mac dan Ubuntu.

Kandidat `/home/pc/devserver-validation/appmon-iofix-20261212` mempertahankan backend/pilot/database/fixture sebelumnya. Hanya agent image dan hash source agent diperbarui; derivasi dicatat di agent-derivation.json. Profile SHA256 `4e8b88eca298f31b08d685277bba08016fd618bae52fe6e60fe02ac1f2470ac9`.

Smoke kandidat baru: `appmon-dev-iofix-smoke-20261212012514-805376`, terminal `SMOKE_NOT_G10`. Seluruh pemeriksaan agent selain durasi enam jam lulus: 50 hidup, 500/500 hash cocok, spool final nol, health pulih, minimum event dan collection lengkap. Cleanup PASS. Seluruh 34 hash bukti cocok. Pengamatan langsung menunjukkan 11 versi health dalam 10 detik.

Tujuh interval mixed sekitar 15 detik memberi iowait rata-rata 8,4644%, maksimum 27,8333%; interval lain 1,51–11,64%. Ini mencakup startup 50 agent serta fault test singkat, bukan pengukuran steady state enam jam. Baseline dua interval sekitar 34% adalah pembanding diagnosis singkat, bukan benchmark berpasangan yang membuktikan angka perbaikan persis.

Normal smoke lima detik memuat nol slot scheduler, sehingga lag/freshness dan p95 commit null, bukan terukur gagal. Audit asli mempertahankan penandaan gagal untuk terminal kosong, lag/freshness kosong dan p95 kosong. Launcher membedakan kekurangan sampel ini hanya jika jumlah job normal dan observasi commit sama-sama nol; kegagalan yang benar-benar terukur serta kegagalan lain tetap menolak launch. Tidak ada gate atau auditor G10 yang diubah. Normal satu jam pada run penuh tetap wajib membuktikan p95 ≤250 ms. Smoke tidak dapat mengesahkan G10.

## Pengamanan ulang

Launcher `deploy/dev/g10-iofix-window-20261212.py` mensyaratkan smoke kandidat selesai tanpa kegagalan operasional (kekurangan sampel normal dijelaskan di atas), pin image/profile cocok, jadwal cron sesuai review, backup NetWatch disabled, backup dev selesai dan next backup di luar anggaran run atau otomatisnya sudah dinonaktifkan operator, nol backup job outstanding, tidak ada proses dump/restore atau validator lain, serta headroom disk/memori.

Normal tetap 3.600 detik, mixed 21.600 detik, warmup 120 detik, seed 2.160.000 row, 50 agent dan churn 10 perubahan/menit/agent. Batas commit p95 250 ms tidak berubah. Sampler mencatat CPU/disk host dan counter I/O per container; reviewer server menunggu terminal lalu memeriksa hash bukti. Kelulusan G10 tetap memerlukan review akhir dan bukti operasional; Fase 11 tidak diotorisasi.

## Status pelaksanaan pukul 08:31 WIB

Check-only lolos pukul 08:30:11 WIB: disk free 38.619.541.504 byte, MemAvailable 5.129.608 KiB, tidak ada proses backup terdeteksi. Lihat [preflight awal](iofix-preflight-initial.json). Waktu next backup pada file ini diproyeksikan setelah start yang direncanakan; launcher aktual wajib memeriksa backup_clock terbaru lagi.

Timer server `appmon-g10-iofix-20261212.timer` sudah terpasang dan ActiveState active, NextElapse 12 Desember 14:30 WIB. Service `appmon-g10-iofix-20261212.service` menjalankan launcher dengan pin profile di atas. Percobaan menjalankan launcher sebelum waktunya ditolak `BEFORE_APPROVED_WINDOW`; tidak membuat full run tambahan. Pada checkpoint ini, full run baru **belum dimulai dan belum selesai**. Perkiraan selesai sekitar 21:40 WIB, dengan anggaran hingga 23:30 WIB.

Setelah launch berhasil, `/home/pc/devserver-validation/iofix-20261212-preflight.json` memuat run_id/run_dir aktual. Unit `<run_id>-io.service` dan `<run_id>-review.service` berjalan di server sampai terminal, terlepas dari koneksi Mac. Laporan akhir berada di sibling `<run_id>-final-review.json`; file ini tidak menyatakan G10 approved. Review akhir hasil mixed, agent, I/O, cleanup dan operasional masih diperlukan.

Pin script saat penjadwalan:

- Launcher: `8fe415ff28b3be53a197dbe445ed9c82438dc57cc3bbe1be78851a10000d31bc`.
- Sampler: `4c5d81df307ae2fc7a9d77c1c8321ce72c3ad0856a5a0b710e3c036ca791df6d`.
- Reviewer: `5e0cda3782311f8ada7a270d757764ec2526c2e47ac8d79fdeb6081aed3e1649`.
