# Review G10 penuh dan perbaikan port restart

G10 belum lulus. Status historis run `appmon-dev-pilot-20261203082944-e2c827` tetap FAIL. Fase 11 ditahan.

## Integritas bukti

Arsip SHA256: `fb40ebe87e9a9d5a5c317fa9ca38d1042b57b4f577fb5fd9ffcbb6a98e97039d`. Manifest: `f77742637a3fb31c78fe64ff68b6190ad364f78a47f340e432080c1875e72ee4`. Seluruh 38 file terverifikasi; run, source, dan image cocok dengan identitas yang diharapkan.

## Hasil yang terbukti

Fase normal berjalan 3 Desember 2026 pukul 15.32–16.32 WIB selama 3.600 detik. Sebanyak 3.000 job selesai tanpa kegagalan; 9.000 pembacaan API tidak menghasilkan error. Latensi API p95 0,152269 detik dan p99 0,222769 detik. Start lag p95 1,046905 detik, maksimum 3,638362 detik. Freshness p95 1,158352 detik, maksimum 3,940949 detik.

Angka tersebut berasal dari ringkasan fase normal dan raw job. Ini belum merupakan penerimaan seluruh G10. Audit historis menandai empat kolom timing normal gagal karena ringkasan akhir pilot-results.json tidak terbentuk setelah mixed gagal. Ringkasan pilot-normal-results.json dan raw job tersedia; angka timing yang tersedia tidak melewati batas. Status historis tidak diubah menjadi PASS.

Fase mixed dimulai pukul 16.32 WIB. Pada pukul 17.02.39, fixture sengaja SIGKILL backend ketika tiga job sedang berjalan. Tidak ada event backend_sigkill_end. Pilot gagal sekitar 17.04.41; agent menyelesaikan pengumpulan sekitar 17.05.55 setelah dependency pilot gagal. Durasi agent sekitar 32 menit, sehingga belum memenuhi enam jam.

Lima puluh agent tetap sehat, 500 hash cocok, antrean akhir kosong, dan minimum 340 event per node tercatat. Backend tercatat berjalan tanpa OOM ketika diagnosis dikumpulkan. Cleanup berhasil tanpa container, network, atau volume tersisa. Tidak ada continuity gap yang tercatat. Bukti ini tidak mendukung kesimpulan bahwa agent crash atau host sleep menjadi penyebab awal.

## Penyebab dan perubahan

Probe Docker dengan urutan network internal, publikasi port otomatis, koneksi bridge, lalu SIGKILL/start mereproduksi perubahan port API/metrics dari 32821/32822 menjadi 32823/32824. Runner tetap menghubungi URL lama, sehingga readiness timeout walaupun backend berjalan. Ini sesuai dengan timeline run; exception publik lama hanya mencatat RuntimeError tanpa kode lebih rinci.

Perbaikan memilih dua port host kosong secara eksplisit dan tetap membatasi binding pada 127.0.0.1. Kedua port diperiksa kembali setelah restart. Jika berubah atau backend tidak siap, diagnosis memakai BACKEND_RESTART_PORTS_CHANGED atau BACKEND_RESTART_NOT_READY. Bila port direbut proses lain antara alokasi dan Docker run, startup ditolak; runner tidak menghubungi layanan lain. Izin CA, private key, dan user backend tetap seperti perbaikan sebelumnya.

Smoke sekarang memakai fase mixed 120 detik dengan SIGKILL backend dan penghentian database 45 detik. Kedua event pemulihan wajib tercatat. Durasi dan jadwal fault G10 penuh tetap sama; tidak ada pengurangan kriteria penerimaan.

## Verifikasi

- 64 tes tooling lulus.
- Tiga restart probe mempertahankan kedua port dan menghasilkan HTTP 200 pada URL yang sama; resource probe dibersihkan.
- Rantai CAFIX ke DRAINFIX ke RESTARTFIX diuji pada salinan arsip asli. Updater menolak file korup sebelum menulis, membuat backup, dapat dijalankan ulang, memverifikasi seluruh file, dan berhasil melakukan offline load. Seluruh 64 tes pada paket hasil update lulus; salinan uji dibersihkan.
- Smoke terintegrasi selesai SMOKE_NOT_G10 dengan failure null. SIGKILL dan stop database 45 detik pulih; API kembali HTTP 200. Seluruh 50 agent sehat, 500 hash cocok, pending 0, dan cleanup independen lulus. Bukti tersimpan di evidence/restart-ports-2026-12-04/.

## Handoff

Gunakan [panduan RESTARTFIX](../../../artifacts/devserver-validation/JALANKAN-UPDATE-RESTARTFIX-20261204.md). Update kecil tidak mengubah image dan membutuhkan paket DRAINFIX yang sudah terverifikasi. Run lama tetap dipertahankan sebagai bukti kegagalan.

G10 masih memerlukan pengujian penuh yang selesai, kapasitas dan mount storage yang sesuai, bukti pemulihan key, serta penerimaan operator. Filesystem Docker dev server sebelumnya terukur sekitar 105 GB, belum memenuhi target 200 GB. Fase 11 menunggu G10 dan konfirmasi pengguna.
