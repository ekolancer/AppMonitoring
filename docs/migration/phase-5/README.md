# Fase 5 — Scheduler, incident, alert

> **Status checkpoint:** fondasi database dan worker selesai; pengiriman Telegram aktif menunggu persetujuan khusus setelah auto-review menolak jalur egress. Fase 5 belum ditutup.
> **Tanggal:** 2026-11-26
> **Dependensi:** Fase 4

Fase ini menambahkan jadwal monitoring yang bertahan setelah restart, kepemilikan job dengan lease dan fencing, serta transisi incident dan alert yang tersimpan bersama hasil check. Migrasi baru adalah [0005_scheduler_incidents_outbox.sql](../../../backend/migrations/0005_scheduler_incidents_outbox.sql); migrasi 0001–0004 tidak diubah.

## Yang sudah dibangun

- `monitor_schedules` memakai waktu PostgreSQL dan interval tetap. Slot yang terlewat digabung menjadi satu check terbaru, bukan satu job per interval. Menambah atau mengaktifkan ulang domain menerima check awal durable dalam transaksi yang sama.
- Worker membatasi delapan job monitoring aktif, dua di antaranya dapat berupa job manual. Check terjadwal memakai pool network normal; check manual memakai pool prioritas rendah. DNS, connect, TLS, HTTP dan body tetap tunduk pada deadline F4.
- Claim mengalokasikan `observation_seq`, waktu observasi logis, owner, fence monoton, lease 45 detik dan deadline jaringan. Heartbeat tiap 10 detik memeriksa generation serta owner dan memakai lock order domain → state → job. Hasil stale tidak bisa memperbarui latest/history.
- Lease yang habis direklaim setelah deadline network lama plus lima detik. Maksimum satu recovery claim; exhaustion menjadi `RETRY_EXHAUSTED`. Shutdown yang membatalkan request meninggalkan job berjalan agar direkonsiliasi saat service hidup lagi.
- History, latest, ledger, status job, state alert, incident dan event outbox ditulis dalam satu transaksi. Debounce offline, recovery, deteksi flapping, mute per-domain, maintenance window dan tracking tanggal/grade TLS memakai waktu observasi yang sama.
- `/alerts/state` dan `/alerts/outbox` memerlukan login; `/alerts/outbox/{id}/retry` hanya admin dan menulis audit. API tidak mengembalikan payload pesan atau rahasia. Event impor dengan `import_hold=true` ditampilkan sebagai hitungan terpisah.

## Gerbang yang masih terbuka

Outbox alert saat ini menyimpan event dan menyediakan inspeksi serta retry admin. `delivery_enabled` selalu `false`. Auto-review menolak perubahan yang akan menghubungkan worker Telegram aktif ke credential tersimpan, dengan alasan sender dapat mengirim payload ke luar ketika service berjalan. Saya menghormati penolakan itu dan tidak mengaktifkan sender. Untuk menyelesaikan bagian ini, pengguna perlu menyetujui secara eksplisit pengiriman Telegram menggunakan token/chat ID tersimpan ketika `telegram_alerts_enabled=true`; sesudah itu jalur 429/5xx, retry-after, dead-letter, shutdown dan smoke test sender harus dibuktikan.

Kriteria Fase 5 lain yang belum selesai: latency anomaly berbasis MAD dan SSL daily digest pukul 07.00 WIB belum ditambahkan. Karena pengiriman eksternal tertahan dan kedua jalur tersebut terkait alert policy, Fase 5 belum dinyatakan selesai dan Fase 6 belum dimulai.

## Verifikasi lokal

[verification-results.json](evidence/verification-results.json) mencatat hasil terbaru. Verifikasi memakai container PostgreSQL/Timescale baru dan database berawalan `phase3_`; tidak mengakses database produksi, target monitoring pengguna, Telegram, atau backup produksi. Smoke Compose memakai `127.0.0.1`; kebijakan F4 menolaknya sebelum socket dibuat. CI hosted dan AMD64 belum dijalankan.

Batas yang belum diukur: beban 50 domain setiap 60 detik, kestabilan RSS enam jam, server target 2 vCPU/4 GB, dan kelakuan TCP blackhole pada OS produksi. Tes lease/reclaim serta stale-fence memakai PostgreSQL disposable, tetapi belum menjadi chaos test lintas proses/mesin.

## Artefak

- [OpenAPI Fase 5](openapi.json)
- [hasil tes normal dan PostgreSQL](evidence/verification-results.json)
- [log Compose](evidence/compose-results.json)
- [schema kolom migrasi](evidence/schema-columns.csv)
