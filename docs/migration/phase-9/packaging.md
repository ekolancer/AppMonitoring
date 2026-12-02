# Paket dan operasi agent Linux

Tanggal: 2026-11-29. Target awal Linux; binary macOS hanya untuk development. Paket ini tidak memasang service atau mengubah server produksi. Hasil runtime, arsitektur build dan batas bukti dicatat pada [laporan Fase 9](README.md).

## Onboarding

1. Admin membuat agent pada Hub melalui UI atau `POST /api/v2/webshield/agents` memakai JWT admin. Simpan API key sekali tampil melalui kanal operasi yang aman. Credential agent tidak dapat membuat identitas agent baru.
2. Pada host Linux, buat system user/group `appmon-agent` tanpa login, direktori root-owned `/opt/appmon-agent/releases/<version>` serta `/etc/appmon-agent`. Gunakan executable hasil build untuk arsitektur host tersebut, bersama checksum release yang diperiksa operator. Jangan memakai binary ARM64 pada AMD64.
3. Salin binary sebagai `/opt/appmon-agent/releases/<version>/appmon-agent`, owner root, mode 0755. Buat symlink `/opt/appmon-agent/current` ke release terpilih. User agent tidak boleh dapat menulis release atau direktori induknya.
4. Salin [config.example.json](../../../agent/deploy/config.example.json) ke `/etc/appmon-agent/config.json`, owner root:appmon-agent, mode 0640. Isi `hub_url`, root dan exclusions yang benar. Hub lewat proxy memakai URL dasar `https://host/api`; direct backend memakai `https://host` tanpa `/api`. Agent menambahkan `/v2/webshield/...`; jangan mengulang prefix endpoint.
5. Tulis key mentah ke `/etc/appmon-agent/api-key` melalui editor atau secret-management host, owner root:appmon-agent, mode 0640. Jangan taruh key dalam argumen CLI, environment, Git, screenshot, history shell atau contoh JSON. Config hanya menyimpan lokasi credential. Rotasi memakai file baru dengan permission yang sama dan atomic rename, lalu restart agent; key lama tetap tidak valid sesudah rotasi Hub.
6. Berikan user agent akses **baca dan traverse** hanya ke root yang ditentukan, misalnya ACL `r-X` pada tree yang disetujui. Jangan memberi akses tulis, root login, capability DAC override atau mengubah permission publik webroot demi scanner. Permission denied harus terlihat sebagai evidence/health, bukan clean.
7. Jalankan `appmon-agent check-config --config /etc/appmon-agent/config.json`, lalu `appmon-agent scan-once --config /etc/appmon-agent/config.json` pada fixture staging. Siapkan jaringan HTTPS/CA yang valid. `allow_insecure_loopback` tetap false dalam produksi; opsi lokal ini hanya untuk HTTP loopback fixture, bukan TLS bypass.
8. Salin [appmon-agent.service](../../../agent/deploy/appmon-agent.service) ke `/etc/systemd/system/`, jalankan `systemd-analyze verify`, `systemctl daemon-reload`, lalu enable/start setelah operator menyetujui host/root/credential. Verifikasi heartbeat Hub, spool dan log. Dokumen ini bukan bukti perintah tersebut sudah dilakukan pada server pengguna.

`StateDirectory=appmon-agent` membuat state `/var/lib/appmon-agent` dengan mode 0700. State memuat spool, baseline dan rule cache yang harus bertahan restart/reboot. Jangan menggunakan `/tmp` sebagai state produksi. Root watch tidak boleh mencakup state atau credential. `ProtectHome=yes` berarti root di `/home` memerlukan unit override yang ditinjau; template awal memang untuk `/var/www`.

## Budget yang dapat diperiksa

Fase 1 menyatakan file count/churn dan angka CPU/RSS agent belum ditetapkan. Fase 9 menetapkan pilot terbatas berikut; ini tidak mengubah budget Hub 2 vCPU/4 GB dan bukan klaim kapasitas seluruh workload produksi.

| Resource | Nilai pilot | Penegakan |
|---|---:|---|
| File content | 2 MiB/file | Config cap; file besar tidak dinyatakan clean |
| Baseline inventory | 10.000 path teramati, termasuk tombstone deleted | Cap eksplisit; overflow menjadi degraded/rescan |
| Watch directories / pending watcher paths | 1.024 direktori dan antrean 1.024 path | Bounded queue; overflow memicu reconciliation |
| Spool | 64 MiB dan 10.000 item | Kedua cap berlaku; tidak membuang item belum ack agar terlihat sehat |
| Scan timeout | 2 detik/file | Deadline analyzer; timeout bukan hasil clean |
| Scan pacing | 10 ms/file | Scan serial untuk menahan burst CPU |
| Debounce | 500 ms | Coalesce path burst |
| Reconciliation/rule sync | 300 detik | Full coverage/rules update berkala |
| Heartbeat | 60 detik | Online dihitung memakai waktu terima server |
| CPU service | 25% satu core | systemd CPUQuota; bukan 25% seluruh host dua-core |
| Memori | MemoryHigh 192 MiB, MemoryMax 256 MiB | Linux cgroup; OOM tetap failure/restart, bukan pass |
| Task / descriptor | 32 / 256 | systemd TasksMax / LimitNOFILE |

Baseline menyimpan tombstone path untuk mencegah kehilangan jejak event; batas 10.000 ini mencakup path historis yang dihapus. Churn nama file dapat memenuhi baseline walaupun file aktif lebih sedikit. Saat penuh, agent menjadi degraded; tidak ada pruning tombstone otomatis yang belum mempunyai replay cutoff. Evaluasi kebijakan retensi pada pilot Fase 10.

Workload ukur lokal yang disepakati: 1.000 PHP file sekitar 2 KiB, burst 200 perubahan. Catat binary/toolchain, arsitektur, fixture bytes, peak RSS, wall time, CPU time dan metode. CPU time/wall time satu proses tidak membuktikan CPU steady-state server nyata. Profil produksi jumlah host/file/churn belum diketahui dan masuk Fase 10. Batas service systemd tetap perlu diuji pada host Linux/systemd aktual; Docker tanpa systemd tidak membuktikan unit aktif.

Unit tidak memberi izin tulis webroot. `MemoryDenyWriteExecute` sengaja tidak dipasang karena runtime YARA-X/Wasmtime dapat memerlukan pemetaan executable; ketiadaan opsi ini bukan izin mengeksekusi file yang dipindai. Unit tidak mengunduh atau menjalankan sample PHP. PID, task dan memori compiler/scan harus ikut budget proses service.

## Upgrade dan rollback

Simpan release lama, checksum dan backup state melalui prosedur host yang aman. Hentikan service, pastikan proses berhenti, salin state dengan permission 0700 dan credential terpisah (jangan masukkan key dalam evidence publik), lalu pasang release baru pada direktori immutable baru. Ganti symlink `current` secara atomic, jalankan check-config dan start. Amati heartbeat, rule version, pending spool dan error; jangan hapus spool yang belum mendapat ack.

Rollback menghentikan service sebelum mengembalikan symlink. Pastikan format state kompatibel dengan binary lama. Bila perlu restore state checkpoint, replay UUID/payload yang sama harus ditangani dedup Hub; restore checkpoint dapat kehilangan event yang dibuat setelah snapshot sehingga jangan menyebut rollback zero-loss. Jangan menjalankan dua versi dengan state yang sama bersamaan. Credential revoked tidak diaktifkan lagi untuk rollback; gunakan key baru yang valid.

## Failure dan keamanan operasional

- Offline, 429, 5xx, ack rusak atau respons yang tidak mengonfirmasi event tidak boleh menghapus spool. Identitas event dan payload dipertahankan pada resend.
- Spool penuh mengharuskan health degraded. Operator memulihkan koneksi/kapasitas atau melakukan ekspor terkontrol; tidak ada purge otomatis accepted evidence hanya untuk mengosongkan disk.
- Key revoked/rotated menyebabkan 401 dan retained spool. Perbarui credential secara aman; jangan melonggarkan autentikasi Hub.
- Rule invalid/checksum salah tidak menggantikan batch known-good. Version/unsupported health harus jujur.
- Agent pilot **hanya deteksi**. Quarantine/restore/remote command tidak tersedia; skor dan triage bukan bukti perubahan filesystem. Hub tetap menolak klaim quarantine sukses tanpa lifecycle dan ack filesystem yang diuji.

## Pengukuran development native

[resource-native-results.json](evidence/resource-native-results.json) mencatat fixture 1.000 × 2 KiB pada macOS ARM64. Run awal memakai peak RSS 34.127.872 bytes, 41,269 detik; rekonsiliasi setelah 200 perubahan memakai 35.176.448 bytes, 22,100 detik. Mean CPU masing-masing 0,2947 dan 0,2613 core, di atas 0,25 core karena run native ini tidak memakai cgroup CPUQuota. Kedua run berada di bawah budget memori 256 MiB; ini bukan bukti penegakan systemd atau kapasitas host Linux produksi. Binary hash dan metode tercatat dalam artifact; pengukuran Linux dibedakan pada laporan fase.

## Verifikasi release Linux final

[linux-package-results.json](evidence/linux-package-results.json) mengikat image release `sha256:423091df7e7a474acdb65429c2f2ac88eb9de12fa0f290842194864d58f14cb0` pada binary SHA-256 `a7eef933d1528080b803839caa63d03a41b4bb25d05abdbd1f21e901b03b7776`. Target yang benar-benar diuji Linux ARM64 pada container OrbStack; AMD64 dan host produksi belum diuji. Image verifikasi menambahkan Python/systemd untuk runner, terpisah dari image release yang dikirim.

`systemd-analyze verify` versi 252 memeriksa unit offline, termasuk executable pada lokasi ExecStart, tanpa error/warning. Pemeriksaan binary terhadap konfigurasi fixture dan credential 0600 juga lulus. Ini tidak menyalakan systemd atau membuktikan service aktif setelah boot host.

[resource-linux-results.json](evidence/resource-linux-results.json) memakai release final, CPU cgroup 0,25 core, memori 256 MiB tanpa swap tambahan, PIDs 32, FD 256, root filesystem readonly, jaringan none dan tmpfs 128 MiB. Run awal 1.000 file × 2 KiB berlangsung 11,276 detik, peak RSS 17.993.728 bytes dan mean 0,0765 core; sesudah 200 perubahan 10,781 detik, RSS 18.186.240 bytes dan mean 0,0480 core. Spool memuat tepat 1.000 lalu 1.200 event tanpa Hub. Nilai CPU diukur sebagai CPUtime/walltime proses, bukan persentase seluruh host. Budget memori dan batas container lulus pada workload ini; bukan benchmark enam jam atau jaminan seluruh filesystem produksi.

Run debug terdahulu disimpan sebagai snapshot terpisah. Runner pertama exit 137 karena implementasi checksum laporan membaca seluruh binary debug 356.817.960 bytes ke memori di dalam cgroup 256 MiB; diagnosis dan batas kesimpulannya ada pada [resource-harness-first-failure.json](evidence/resource-harness-first-failure.json). Checksum diperbaiki menjadi streaming 1 MiB. Run binary debug yang sama dengan batas sama kemudian lulus; release final di atas juga lulus. Kegagalan alat ukur tersebut tidak disembunyikan atau diklaim sebagai OOM agent yang terkonfirmasi.
