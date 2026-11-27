# Fase5 — Scheduler, incident dan alert

Status: **G5 selesai pada verifikasi lokal ARM64, 2026-11-27**. Fase6 menunggu konfirmasi pengguna. Pengguna menyetujui implementasi dan aktivasi sender bersyarat; fitur defaultfalse dan tidak ada Telegram nyata yang dikirim selama verifikasi.

## Implementasi

- Registry `jobs` menyimpan satu status authoritative untuk monitoring dan alert. `alert_jobs` adalah SQL view, bukan tabel status kedua. Kontrak202 mengembalikan canonical kind, submitted_at, request_id dan status_url; replay key mengembalikan job yang sama.
- Semua producer memakai admission transaksi bersama: global100 outstanding rows, manual20 top-level submissions. Monitoring memakai batas DB active8/manual2, FIFO, fixed-rate latest-slot catch-up, phase offset deterministik, pending coalescing dan terminal due advance.
- Lease45detik/heartbeat10detik, fence monoton dan sequence per generation mencegah hasil stale. Maksimal dua claim monitoring; exhaustion terminal. History/latest/ledger/completion/incident/state/outbox committed bersama. Tidak ada sessionDB detached di luar pool10.
- Retry probe maksimal dua attempts dengan jitter dan policy revalidation, tetap di bawah absolute deadline. Transisi debounce/recovery/flapping/mute/maintenance, MAD/multiplier sustained/cooldown/recovery grace, serta SSL daily digest07WIB tersimpan lokal secara atomik. Digest catch-up hanya hari berjalan dan menghitung ulang masa berlaku dari expiry.
- Sender independen memakai satu lease global aktif30detik, timeout10detik, minimal3detik antar pesan, maksimal8attempts, provider retry-after, backoff/jitter, dead-letter dan admin retry yang diaudit. Import hold tetap ditolak. Telegram fixed TLS endpoint tanpa proxy/redirect; respons dibatasi16KiB dan pesan terlalu panjang gagal eksplisit.
- API test/digest manual menjadi job durable. Status completed baru setelah seluruh event sent, kecuali digest tanpa target yang selesai tanpa pesan. Webhook memeriksa secret header, exact chat/user/role allowlist, batas64KiB, dedup update_id dan audit. Role/destination diperiksa ulang saat command dan saat reply. Pause/resume menulis generation+lifecycle; check mengikuti worker/policy normal.
- Admin reset membersihkan kontrol notifikasi sambil mempertahankan incident terbuka dan historical outbox. Inline credential override ditolak; GET config user dan endpoint inspeksi tidak memaparkan secret/payload/allowlist bot.

Migrasi F5:0005 scheduler/incident/outbox,0006 indeks window/dedup slot,0007 registry alert view/delivery clock. Migrasi sebelumF5 tidak diubah. Panduan aktivasi dan semantics ada pada [operasi alert](alert-operations.md).

## Bukti G5

**41 tes workspace dan 15 tes PostgreSQL lulus**, beserta fmt, clippy, native build, image build dan Compose smoke. Delapan pemeriksaan proses crash/restart dan enam pemeriksaan socket proses lulus.

- [Hasil verifier](evidence/verification-results.json), [commands](evidence/commands.json), [tes](evidence/tests.log), [tes PostgreSQL](evidence/database-tests.log), [Compose](evidence/compose-results.json).
- [Crash/restart](evidence/process-recovery-results.json): accepted pending sesudah SIGKILL, rollback sebelum commit, lease/fence recovery ke satu hasil, committed result reload, dan SIGTERM saat SQL commit.
- [Socket aktif](evidence/active-socket-results.json): backend mengirim TLS ClientHello ke fixture Docker milik tes; SIGTERM menutup socket, hasil belum committed tetap durable, restart merekonsiliasi generation tanpa duplicate/redial. Hash binary dipin selama tes.
- Race lifecycle dibuktikan dengan pg_blocking_pids: hasil menunggu transaksi lifecycle, generation berubah, writer ditolak tanpa side effect, dan unpause memperoleh sequence1.
- Sender sink lokal membuktikan no-monitor backlog,429/5xx/4xx, retry-after, exhaustion, claim race, stale ack, shutdown dan ambiguous provider acceptance. EventID tetap pada replay. Transport live diblokir sebelum DNS/socket pada unit test.
- [Kontrak OpenAPI](openapi.json), [schema](evidence/schema-columns.csv), [inventaris kriteria](open-items.md), [manifest hash](evidence/artifact-manifest.json).

## Batas verifikasi

Telegram tidak menawarkan exactly-once: crash setelah provider menerima pesan sebelum ack lokal dapat menghasilkan pesan ganda. EventID disertakan untuk investigasi. Pengiriman provider nyata, data/target produksi, hostedCI dan AMD64 belum diuji. Beban50domain/60detik, RSS enam jam dan resource server2vCPU/4GB tetap gate kapasitas fase berikutnya, bukan hasil benchmark F5.

Lease/deadline pada beberapa tes dipercepat melalui timestamp hanya di DB disposable. Uji socket menahan handshake TLS, bukan seluruh variasi network/OS produksi. Hambatan bind443 native pada artefak active-network-process-attempt.json telah diatasi dengan fixture Docker eksklusif; hasil final berada pada active-socket-results.json.
