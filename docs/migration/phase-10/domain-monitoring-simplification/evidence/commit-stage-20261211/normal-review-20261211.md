# Review benchmark normal — 11 Desember 2026

## Keputusan

Syarat commit fase normal pada kandidat optimasi LULUS tanpa perubahan batas G10. Kandidat siap untuk pengulangan G10 penuh pada jendela yang sesuai, setelah preflight ulang. G10 keseluruhan belum disahkan dan Fase 11 tetap ditahan.

Run appmon-dev-opt-normal-20261211003001-75ebd3 memakai dataset 2.160.000 baris, 50 domain/60 detik. Normal berlangsung 11 Desember 07:33:01–08:33:01 WIB. Run keseluruhan berstatus FAIL/InterruptedError karena supervisor sengaja menghentikannya setelah normal, sesuai tujuan benchmark normal-only. Ini bukan kegagalan SLO normal dan bukan kelulusan mixed.

## Hasil

- 3.000 job terjadwal selesai, nol gagal; 9.000 API read, nol non-200. API p95 142,9 ms dan p99 229,5 ms.
- Histogram commit: p95 upper bucket 250 ms, rata-rata 86,87 ms, nol commit failure, nol durasi commit di atas lima detik. Seluruh pemeriksaan sampled metrics normal lulus.
- Timing individual pada 3.000 commit normal: p95 total 200,31 ms; mean pool 0,529 ms, BEGIN 0,247 ms, query lock revision/domain 3,348 ms, job fence 2,165 ms, SQL 76,555 ms, COMMIT 3,989 ms. p95 tiap tahap tidak dapat dijumlahkan. Timing lock mencakup query dan roundtrip.
- Counter histogram mencakup 2.986 observasi karena resolusi polling batas fase; ledger job mencatat seluruh 3.000 selesai dan log timing mencakup 3.000. Tidak menyatakan selisih polling sebagai kehilangan hasil.
- I/O normal: 239 interval CPU tick 15 detik, rata-rata iowait 0,787%, puncak 20,362%. Peak singkat tetap dicatat; rata-rata rendah bukan jaminan seluruh mixed bebas stall.
- Cleanup PASS, semua resource fixture serta credential state dihapus. Checksum evidence_files analysis cocok; seluruh anggota bundle-manifest juga diverifikasi secara lokal.

## Interpretasi optimasi

Dua UPDATE redundan dihapus: metadata job digabung ke update histori, dan sequence latest tidak ditulis ulang setelah upsert yang sudah menyimpannya. Regresi 81 tes non-database dan enam PostgreSQL lulus. Ledger, fencing, durability, deadline lima detik, serta batas p95 250 ms dipertahankan. Run normal sebelumnya gagal pada bucket 500 ms; run kandidat sekarang lulus bucket 250 ms. Hasil ini mendukung kesiapan kandidat, tetapi bukan uji kausal berpasangan dengan kondisi host identik atau bukti mixed enam jam.

Kandidat belum dipasang mengganti layanan DEV/produksi aktif. Backend fixture d6f389e30c7b236f410425eaa32736dffeb3bacdec9cec340ea63ee5149b0640; pilot 5c25c8c616169995ba7c5b46c5c53ae066bfaf1adf071a87f8ad976e0fc29202. Source manifest bdfc610586a20785fec9e9d80c0fae6d71b849c271ccbee4343713a8bcbb9739.

## Kesiapan pengulangan penuh

Paket kandidat berada di /home/pc/devserver-validation/appmon-commitopt-20261211. Gunakan run ID baru dan manifest yang sama setelah memeriksa source/image. Pada pengecekan sekitar 10:24 WIB, waktu sebelum backup 14:00 tidak cukup untuk normal satu jam + mixed enam jam. Jendela malam sekitar 20:00–05:00 menghindari backup DEV 14:00 dan cron WebMon 07:00/14:00 yang diketahui; wajib periksa ulang backup manual, snapshot, build berat, kapasitas, dan proses aktif sebelum mulai. Guard tidak dinonaktifkan.

Pengulangan harus mencakup normal satu jam, mixed enam jam, 50 agent/500 hash, nol error tak terklasifikasi, resource, integritas bukti, dan cleanup. Checklist operasi dan key recovery oleh operator tetap terbuka. Tidak memulai pengulangan penuh dalam pemeriksaan ini.

## Bukti

normal-dataset-evidence.tar.gz SHA-256: 43477cf648c59697d1b0cde851b26b3916b526d08946b8a14185061e66a3c3b2. Ekstrak JSON normal-pilot-normal-results.json, normal-pilot-metrics-evaluation.json, normal-cleanup.json dan normal-run-manifest.json tersedia dalam direktori ini. Sampel host disimpan terpisah di normal-host-io.jsonl; normal-io-summary.json berisi ringkasannya.
