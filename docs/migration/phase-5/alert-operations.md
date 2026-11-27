# Operasi alert Fase5

Pengguna menyetujui aktivasi sender bersyarat pada2026-11-27. Verifikasi tidak memakai Telegram nyata.

## Aktivasi

Default `telegram_alerts_enabled=false`. Simpan `telegram_bot_token` dan `telegram_chat_id` melalui konfigurasi secret admin yang write-only, lalu aktifkan fitur melalui PATCH/config dengan revision terbaru. Worker membaca konfigurasi committed sebelum claim dan sebelum I/O. Menonaktifkan fitur menghentikan pengiriman berikutnya; pesan yang sudah diterima provider tidak dapat ditarik kembali.

`GET /alerts/outbox` menampilkan `delivery_enabled` jika fitur dan credential tersedia. Field ini bukan bukti provider bisa dihubungi. Payload pesan, token dan chat ID tidak ditampilkan pada endpoint inspeksi. Event impor `import_hold=true` tidak dikirim dan tidak dilepas oleh retry admin.

## Job dan retry

`POST /alerts/test` dan `POST /alerts/ssl-digest/trigger` menerima body kosong/{} serta Idempotency-Key opsional. Credential inline ditolak. Respons202 berarti job committed; baca status_url sampai completed/failed. Saat fitur disabled, job tetap pending. Digest tanpa domain yang perlu perhatian dapat selesai tanpa pesan.

Sender memegang satu lease global aktif, timeout10detik, lease30detik, dan jeda minimal3detik antar pengiriman. Retry maksimum8attempt; provider429 menghormati retry_after, timeout/5xx memakai backoff+jitter, permanent4xx/redirect menjadi failed. Retry admin hanya untuk failed nonheld, diaudit dan mengaktifkan kembali status alert job terkait.

Jika proses mati sesudah provider menerima pesan tetapi sebelum ack lokal, event dapat terkirim ulang. EventID yang sama disertakan pada pesan dan outbox untuk investigasi; tidak ada janji exactly-once Telegram.

## Webhook

Simpan `telegram_webhook_secret` write-only dan isi setting admin `telegram_command_allowlist` berupa daftar `{chat_id:string,user_id:string,role:"user"|"admin"}` dengan ID numerik. Default daftar kosong. Set webhook provider secara terpisah dengan secret header `X-Telegram-Bot-Api-Secret-Token`; endpoint backend `/alerts/telegram-webhook`.

`/status` dan `/help` tersedia bagi mapped user/admin. `/check domain`, `/pause domain`, `/resume domain` memerlukan mapped admin. Worker memeriksa ulang mapping/role sebelum efek command; sender memeriksa ulang sebelum reply. UpdateID dideduplikasi untuk command yang diterima, body maksimal64KiB; update unsupported diabaikan tanpa efek. Semua accepted command dan mutation diaudit. Retry update dengan isi berbeda ditolak409.

Setting allowlist tidak dikembalikan kepada role user biasa. Perubahan pause/resume menulis generation dan lifecycle; command check hanya menerima job, hasil mengikuti policy jaringan normal. Tidak ada command yang mengubah allowlist jaringan atau membaca secret.
