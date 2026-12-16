# Agent Linux

Agent Rust WebShield adalah layanan terpisah di host yang file-nya dipantau; bukan pengganti backend Compose. Gunakan `agent/deploy/config.example.json` dan `agent/deploy/appmon-agent.service` sebagai sumber konfigurasi.

Buat akun service `appmon-agent` tanpa hak root, simpan credential file mode0600/0640, dan gunakan state persisten `/var/lib/appmon-agent` mode0700. Watch roots harus disetujui dan dapat dibaca service, tidak mencakup credential/state. Jalankan `appmon-agent check-config --config /etc/appmon-agent/config.json` sebelum start. Hub produksi memakai HTTPS/CA yang valid; `allow_insecure_loopback` hanya untuk fixture lokal, bukan bypass TLS.

Unit systemd membatasi CPU25%, MemoryHigh192MiB, MemoryMax256MiB, TasksMax32 dan LimitNOFILE256. Cap konfigurasi meliputi file2MiB, baseline10000path, queue1024 serta spool64MiB/10000item. Overflow/timeout adalah kondisi degraded, bukan klaim clean. Tinjau budget terhadap workload aktual.

Agent hanya mendeteksi dan mengirim evidence; quarantine, remote command dan eksekusi sample tidak tersedia. Spool, baseline dan rule cache harus bertahan restart. Offline/429/5xx tidak boleh menghapus event yang belum diakui Hub. Saat key revoked, perbarui credential; jangan melonggarkan autentikasi.

Untuk upgrade/rollback, hentikan service, cadangkan state/credential, pastikan kompatibilitas state, ganti binary/current symlink lalu start dan periksa heartbeat serta spool. Jangan menjalankan dua binary pada state yang sama atau membuang spool yang belum mendapat ack. Runner resource, packaging dan integration berada di `agent/tests`; konfigurasi Compose aplikasi utama tetap pada root repository.
