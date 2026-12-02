# Melanjutkan pemeriksaan pilot final

Run aktif: `appmon-phase10-pilot-1795992359`. **Kontinuitas mixed sudah gagal** karena lima gapwall/monotonic; timer tetap berjalan dan tidak dihentikan. Bukti: `evidence/pilot-continuity-review.json`. Run ini tidak dapat lulus enam jam kontinu meskipun timer aktif akhirnya lengkap. Jangan memulai runner kedua atau menghapus namespace sebelum memeriksa status run ini.

Normal60menit telah selesai lulus. Mixed mulai29November23:48:29.489813UTC /30November06:48:29WIB. Perkiraan awal selesai12:48WIB sudah tidak berlaku setelah gap host/VM. Jangan menyatakan menunggu hingga12:55WIB sebagai bukti enam jam selesai; gunakan duration/status aktual dan review kegagalan kontinuitas.

## Selama menunggu

Biarkan Codex dan OrbStack tetap terbuka, komputer menyala, dan tutup laptop tetap terbuka. Jangan menekan Stop atau menghentikan proses/task. Assertion `caffeinate -is` dibatasi lifetime runner; hal ini tidak menjamin kelangsungan ketika aplikasi ditutup, VM dimatikan atau mesin direboot.

PID runner63908, sessiontool46302, UnixSID/PGID63908; caffeinatePID63917. AgentcontrollerPID64096, volumeledgerPID64055; empat observer readonlyPID64189/64190/64209/64218. Proses mempunyai Unixsession tersendiri dan tidak mempunyai TTY, tetapi masih anak toolserver; belum ada bukti kontraktual bahwa penutupan Codex aman. Tidak ada perubahan startup/launchd atau konfigurasi daya permanen.

## Pemeriksaan saat kembali

Baca `evidence/pilot-progress.json` dan pastikan runID sama. Cocokkan `pilot-results.json`, `pilot-cleanup.json`, `agent50-results.json` serta `agent50-cleanup.json` dengan run baru. Hasil lama tetap disimpan; status file dari run berbeda tidak menjadi hasil run ini. Bukti gagal sebelumnya berada pada `evidence/interrupted-amd64-1795927993/`.

Jika masih RUNNING, periksa timestamp terakhir, `pilot-run.log` dan `pilot-events.jsonl`; jangan menganggap waktu enam jam di kalender berarti workload sudah selesai. Gap pengamatan >120detik atau driftwall-monotonic>5detik menggagalkan kontinuitas. Status FAILED_OR_INTERRUPTED atau FAIL_LOCAL_PILOT harus ditinjau, bukan diubah menjadi PASS.

Sesudah profile dan agent drain selesai, jalankan analyzer `pilot-evaluate.py` dan `pilot-longrun-review.py`, tinjau `pilot-workload-audit.json` serta empat bukti tail/drain. Periksa semua mandatorychecks, socket/capacity proofs dan kesesuaian image/source. Kandidat produksi `63320f6f…`, pilot `0632f5a7…` dan frontend `1be3c1c…`; digest penuh ada pada `pilot-release-build-source.json`.

Cleanup hanya resource dalam ledger run ini. State credential berada di `/private/tmp/appmon-phase10-pilot-1795992359-state.json` dengan mode600 dan akan dihapus runner; jangan menyalinnya ke Git atau laporan. Tidak gunakan global Docker prune. Jika resource masih berjalan setelah kegagalan, simpan bukti lalu hentikan hanya namespace milik run.

Terakhir, review G10 terhadap `implementation-plan.md` dan laporkan batas lingkungan lokal/emulasi. Tidak melanjutkan Fase11 atau mengakses produksi sebelum konfirmasi pengguna.

Postprocessor terbatas `pilot-unattended-review.py` menunggu PID63908 keluar (maksimal8jam), menjalankan analyzer, memeriksa sourcebinding serta cleanup volume anonim milik run. Output `evidence/pilot-unattended-review.json` tidak menyetujui G10 otomatis.
