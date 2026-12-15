# Update dev BNPB — Fase 10

Paket: `artifacts/dev-install/appmon-dev-bnpb-20261209.tar.gz` beserta `.sha256`. Ini update instalasi `~/appmon-dev` existing pada Ubuntu AMD64. Tidak menjalankan ulang installer/importer. Fase 11 tetap ditahan.

## Perubahan izin yang diterapkan

Menjalankan update mengaktifkan `network_policy.domain_suffix_allowlist: [{"root":"bnpb.go.id"}]`. Root dan subdomain terdaftar dapat memakai IP publik serta RFC1918/IPv6 ULA hasil DNS pada HTTP 80/HTTPS 443, tanpa host/CIDR manual. Loopback, link-local/metadata, unspecified, multicast dan alamat khusus lainnya tetap dibatasi. Jawaban DNS dipin dan setiap redirect divalidasi. HTTP fallback aktif untuk root yang diizinkan; TLS tetap diverifikasi dan kegagalan TLS tetap dicatat. Daftar host/CIDR lama tetap dipertahankan. Port scanner lain tidak otomatis diizinkan.

Konfigurasi umum tetap menggunakan schema lama tanpa izin suffix sampai admin/update mengaktifkannya. Tidak ada penemuan atau pendaftaran subdomain otomatis. Interval tersimpan tidak diubah. Telegram dan outbox impor tidak diaktifkan ulang.

## Jalankan di Ubuntu

Upload arsip dan checksum ke `~/devserver-validation`. Ekstrak ke folder baru, bukan di atas instalasi aktif.

```bash
cd ~/devserver-validation
sha256sum -c appmon-dev-bnpb-20261209.tar.gz.sha256
tar -xzf appmon-dev-bnpb-20261209.tar.gz
cd appmon-dev-bnpb-update
python3 evidence.py --directory "$HOME/appmon-dev" --domain app.bnpb.go.id --output "$HOME/bnpb-before-update.json"
python3 update.py --directory "$HOME/appmon-dev" --check-only
python3 update.py --directory "$HOME/appmon-dev"
```

Command terakhir membuat backup database, menghentikan backend/UI sementara, memuat image baru, menyimpan snapshot kebijakan, lalu mengaktifkan BNPB menggunakan validator/transaksi konfigurasi backend. Revisi, audit, generation dan lifecycle domain mengikuti jalur API admin yang sama. Database, volume, kunci dan histori dipertahankan. Image lama tidak dihapus. `private/before-bnpb-<waktuUTC>` berisi compose/manifest sebelumnya serta `policy-before.json` dan `policy-after.json`.

Jika update gagal, simpan seluruh file tersebut dan periksa log. Jangan menjalankan `install`, menghapus volume atau mengganti runtime.env. Saat gagal sebelum `policy-after.json` tersedia, jangan memakai rollback otomatis; status transaksi perlu diperiksa dahulu. Setelah snapshot tersedia, prosedur rollback di bawah memeriksa revisi untuk mencegah penimpaan konfigurasi baru.

## Bukti monitoring Ubuntu

1. Buka UI melalui tunnel existing. Izin BNPB tampil pada Konfigurasi. Tambah/recheck satu domain BNPB yang Anda kelola tanpa host/CIDR tambahan.
2. Pastikan job terminal dan observasi baru tersimpan, lalu catat baseline sesudah update:

```bash
python3 evidence.py --directory "$HOME/appmon-dev" --domain app.bnpb.go.id --output "$HOME/bnpb-after-update.json"
```

3. Biarkan setidaknya dua siklus scheduler lewat. Untuk interval 300 detik, sediakan lebih dari 10 menit agar kedua job selesai. Gunakan interval domain aktual jika memiliki override. Ambil bukti:

```bash
python3 evidence.py --directory "$HOME/appmon-dev" --domain app.bnpb.go.id --baseline "$HOME/bnpb-after-update.json" --output "$HOME/bnpb-after-two-cycles.json"
```

`two_scheduler_slots_with_online_samples` hanya true bila ada dua slot scheduler berbeda dengan observasi online baru setelah baseline; ini bukan kelulusan G10. `completed` berarti hasil tersimpan, bukan jaminan target online. Klasifikasikan DNS/policy/TLS/timeout/koneksi dari hasil. Evidence bersifat read-only dan berisi hostname/kebijakan internal; permission file 0600, sanitasi sebelum dibagikan.

4. Periksa histori, timeline, SLA, sumber raw/hourly, dan PDF dengan sampel baru. Periksa seluruh domain terdaftar setelah satu target berhasil. Agent nyata, scan target yang diotorisasi, kapasitas dan drill operasional tetap perlu bukti terpisah.

## Rollback image dan kebijakan

Gunakan folder yang dicetak updater, bukan folder SMOKEFIX. Rollback memakai image BNPB untuk memulihkan kebijakan sebelum mengganti image lama. Revisi tetap bertambah dan perubahan diaudit; database tidak diputar mundur sehingga hasil baru tetap ada.

```bash
python3 update.py --directory "$HOME/appmon-dev" --rollback "$HOME/appmon-dev/private/before-bnpb-GANTI_DENGAN_FOLDER_AKTUAL" --check-only
python3 update.py --directory "$HOME/appmon-dev" --rollback "$HOME/appmon-dev/private/before-bnpb-GANTI_DENGAN_FOLDER_AKTUAL"
```

Jika revisi/kebijakan berubah sejak update, rollback menolak dan service tetap dihentikan untuk review. Jangan memaksa menimpa konfigurasi admin lain. Simpan key dan backup terpisah dari server sebagaimana panduan dev existing.

## Reproduksi lokal

Build produksi: `docker build --platform linux/amd64 -t app-mon-rust-backend:phase10-bnpb-20261209 .` dan frontend dari `frontend/netwatch-ui`. Build test: `docker build --platform linux/amd64 -f deploy/dev/Dockerfile.domain-monitoring-tests -t appmon-bnpb-tests .`. Test image memakai fixture terkontrol; tidak melonggarkan validator produksi. Tes database wajib memakai database disposable berawalan `phase3_`, dengan koneksi localhost sesuai guard repository. `pilot_test::serve` merupakan server harness opt-in, bukan tes regresi biasa.
