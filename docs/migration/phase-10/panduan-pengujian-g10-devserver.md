> Pembaruan 3 Desember 2026: paket20261201 mempunyai bug izin CA. Gunakan [paket cafix dan panduan terbaru](../../../artifacts/devserver-validation/JALANKAN-ULANG-G10-CAFIX-20261203.md) untuk pengujian berikutnya. Petunjuk lama di bawah dipertahankan sebagai riwayat.

# Panduan operator pengujian G10 pada dev server

Dokumen ini memandu upload paket, pemeriksaan awal, pengujian penuh, dan pengiriman hasil untuk review. Target adalah Ubuntu 24.04 LTS AMD64/x86_64, 4 vCPU, RAM 8 GB, storage 200 GB. Docker Engine lokal, Python 3.10+, OpenSSL, dan systemd user harus tersedia. Windows/Podman Desktop bukan lingkungan penerimaan runner ini.

## 1. File yang perlu diupload

Arsip handoff adalah output lokal yang diabaikan Git, bukan isi clone repository. Ambil dari operator pembuat melalui kanal tepercaya; belum ada lokasi unduhan bersama. [Checksum paket](devserver-validation/appmon-g10-devserver-handoff-final-20261201.tar.gz.sha256) dan [kebijakan artefak](devserver-validation/README.md#penyimpanan-artefak) tetap tersedia dalam repository. Build ulang memerlukan checksum dan pin manifest baru.

Dari folder Mac `/Users/yodhi/Project Odin/App-Mon-Rust/artifacts/devserver-validation/`, upload dua file berikut ke `~/appmon-g10/` pada server:

- `appmon-g10-devserver-handoff-final-20261201.tar.gz` (935.623.356 byte).
- `appmon-g10-devserver-handoff-final-20261201.tar.gz.sha256`.

Source code, backup database, dan token Telegram tidak diperlukan. Paket memakai data sintetis terisolasi. Jangan mengubah script atau profil di dalam paket karena identitas sumber pengujian harus tetap cocok.

Jalankan pada terminal Mac; ganti `USER_SERVER` dan `IP_SERVER`:

```sh
ssh USER_SERVER@IP_SERVER 'mkdir -p ~/appmon-g10'
scp \
  "/Users/yodhi/Project Odin/App-Mon-Rust/artifacts/devserver-validation/appmon-g10-devserver-handoff-final-20261201.tar.gz" \
  "/Users/yodhi/Project Odin/App-Mon-Rust/artifacts/devserver-validation/appmon-g10-devserver-handoff-final-20261201.tar.gz.sha256" \
  USER_SERVER@IP_SERVER:~/appmon-g10/
```

SFTP juga dapat dipakai untuk mengirim kedua file tersebut.

## 2. Periksa server

Masuk sebagai user operator yang memiliki akses Docker. Jangan menjalankan runner dengan user berbeda di tengah pengujian.

```sh
ssh USER_SERVER@IP_SERVER
cat /etc/os-release
uname -m
nproc
free -h
df -h
docker info
python3 --version
openssl version
cd ~/appmon-g10
```

Pastikan Ubuntu 24.04, arsitektur `x86_64`, resource tersedia, dan `docker info` berhasil. Docker harus lokal, bukan remote context. Hindari build/workload berat lain; cegah sleep dan reboot selama pengujian. Spesifikasi yang diinginkan tidak menggantikan pengukuran kapasitas dan ruang kosong aktual.

## 3. Verifikasi dan muat image

Jalankan dari direktori tempat arsip disalin:

```sh
sha256sum -c appmon-g10-devserver-handoff-final-20261201.tar.gz.sha256
tar -xzf appmon-g10-devserver-handoff-final-20261201.tar.gz
cd appmon-devserver-validation
python3 package.py load --directory "$PWD" --expected-manifest-sha256 1fc4b7a683f49401d7a0c4fc2c69d9a44073c006e1e608b0bbe1bf30663d7086
```

Lanjutkan hanya bila checksum dan load berhasil. Load memakai image dalam arsip; tidak membutuhkan pull image dari internet.

## 4. Mulai pengujian

Aktifkan proses user agar tetap hidup setelah logout, lalu mulai run baru:

```sh
sudo loginctl enable-linger "$USER"
python3 runner.py launch --config "$PWD/profile.json" --run-root "$HOME/appmon-validation-runs" --namespace appmon-dev-pilot
```

Perintah mencetak `run_dir`. Simpan nilainya. Service tidak meneruskan run yang terputus/reboot menjadi hasil lulus. Anda dapat menutup SSH/chat setelah launch berhasil.

## 5. Lihat status dan ambil hasil

Ganti `/lokasi/run_dir` dengan nilai dari hasil launch:

```sh
RUN_DIR="/lokasi/run_dir"
python3 runner.py status --run-dir "$RUN_DIR"
```

Sesudah terminal, arsip `evidence.tar.gz` dibuat otomatis dalam run directory. Untuk membuat salinan hasil beserta checksum/pin yang dicetak:

```sh
python3 runner.py collect --run-dir "$RUN_DIR" --output "$HOME/$(basename "$RUN_DIR")-evidence.tar.gz"
```

Serahkan arsip hasil dan output collect ke chat ini untuk review. Jangan menyerahkan direktori `private/`; log lokal di dalamnya tidak masuk bundle publik. Lengkapi `ops-checklist.md` dan bukti host/key/operator yang diminta. Hasil profil dan checksum tidak otomatis memberi izin cutover.

Jika perlu menghentikan run:

```sh
python3 runner.py stop --run-dir "$RUN_DIR"
```

Run terputus tidak dianggap lulus. Gunakan `recover` sesuai README jika worker/host terhenti paksa, kemudian ulangi profil dalam run baru. Fase 11 tetap menunggu G10 dan konfirmasi pengguna.


## 6. Nama container dan resource

`launch` membentuk RUN_ID dari namespace + waktu UTC + enam karakter acak. Contoh ilustratif: `appmon-dev-pilot-20261202010000-a1b2c3`. Gunakan RUN_ID aktual dari output, bukan contoh ini.

| Nama container | Fungsi |
|---|---|
| `<RUN_ID>-pilot-db` | PostgreSQL/TimescaleDB fixture |
| `<RUN_ID>-pilot-backend` | Hub/API dan worker monitoring yang diuji |
| `<RUN_ID>-pilot-fixture` | Target domain dan layanan jaringan sintetis |
| `<RUN_ID>-agents-relay` | Penghubung agent fixture ke Hub |
| `<RUN_ID>-agents-nodes` | Supervisor dan 50 proses agent nyata dengan key, watch root, dan state masing-masing |

Lima nama di atas adalah container utama, tidak selalu hadir bersamaan pada semua fase. Container sementara untuk migrasi, bootstrap admin, persiapan agent, dan probe IO memakai nama otomatis Docker lalu dihapus. Tidak ada frontend/browser atau sender Telegram nyata dalam runner ini. Lima API reader memodelkan polling UI. Lima puluh proses agent dalam satu container bukan 50 mesin terpisah.

Network: `<RUN_ID>-pilot-network`. Volume: `<RUN_ID>-dbdata` dan `<RUN_ID>-agents-data`; probe IO dapat membuat volume sementara milik run. API/metrics hanya dipublikasikan ke loopback dengan port dinamis; jangan membuka port publik untuk pengujian ini.

Lihat container milik run setelah mengisi RUN_ID aktual:

```sh
RUN_ID="GANTI_DENGAN_RUN_ID_AKTUAL"
docker ps -a --filter "label=appmon.validation.run=$RUN_ID" \
  --format 'table {{.Names}}	{{.Status}}	{{.Ports}}'
```

Setelah selesai, runner membersihkan container/network/volume milik run dan menyimpan bukti cleanup. Daftar container kosong setelah selesai dapat merupakan hasil cleanup normal. Docker image tetap tersimpan. Jangan memakai `docker system prune` atau menghapus container manual selama run.

## 7. Unduh dan kirim hasil review

Setelah status terminal, dari direktori paket buat salinan hasil sekaligus simpan output collect:

```sh
python3 runner.py collect --run-dir "$RUN_DIR" \
  --output "$HOME/$(basename "$RUN_DIR")-evidence.tar.gz" \
  > "$HOME/$(basename "$RUN_DIR")-collect.txt"
cat "$HOME/$(basename "$RUN_DIR")-collect.txt"
```

Jika perintah gagal, simpan pesan kesalahannya; jangan menganggap file output kosong sebagai hasil berhasil. Unduh dua file melalui SFTP, atau jalankan dari terminal Mac dengan mengganti NAMA_RUN sesuai nama aktual:

```sh
scp USER_SERVER@IP_SERVER:~/NAMA_RUN-evidence.tar.gz ~/Downloads/
scp USER_SERVER@IP_SERVER:~/NAMA_RUN-collect.txt ~/Downloads/
```

Kirim ke chat:

1. `NAMA_RUN-evidence.tar.gz`.
2. `NAMA_RUN-collect.txt`, berisi checksum dan identitas run/source/image.
3. Catatan apakah ada reboot, penghentian, pekerjaan berat lain, atau perubahan konfigurasi selama run.
4. Hasil checklist operator `ops-checklist.md` yang ada di paket. Template host/operator yang disediakan tetap PENDING sampai observasi aktual tersedia; jangan mengisi PASS hanya berdasarkan spesifikasi pesanan server. Simpan catatan tambahan terpisah dari arsip asli agar checksum bukti tidak berubah.

Checklist mencakup host/CPU/RAM, mount/kapasitas/ruang kosong disk dan IO, allowlist internal, bukti pemulihan key, freeze writer/sender, dan owner pemulihan. Keputusan pengguna tetap 18 jam percobaan + 6 jam pemulihan. Bila bukti belum tersedia, tulis “belum diverifikasi”. Jangan lampirkan password, token, key, isi folder `private/`, atau inventaris jaringan privat; cukup hasil/identitas keputusan dan hash inventaris jika diperlukan.

Reviewer memeriksa checksum dan pin, kontinuitas normal 60 menit + mixed 6 jam, error/latensi monitoring dan API, kesehatan 50 agent, kecocokan 500 file, resource, dan cleanup. Pengujian gagal atau terputus tetap perlu dikirim untuk diagnosis. Run terputus harus diulang dari awal dalam run baru, bukan disambung agar durasi memenuhi syarat.

Pengujian beban yang berhasil belum otomatis meluluskan G10. Bukti host, storage, pemulihan key, dan kesiapan operator tetap diperiksa. Hasil VM/dev server berlaku pada lingkungan yang diuji; target produksi berbeda memerlukan verifikasi lingkungan aktual. Fase 11 menunggu keputusan G10 dan konfirmasi pengguna.

## Referensi lokal

- `README.md`, `ops-checklist.md`, dan `offline-review.md` di dalam paket.
- [Panduan singkat](devserver-validation/JALANKAN-DI-DEVSERVER.md) pada proyek.
- Ringkasan handoff: `docs/migration/phase-10/devserver-handoff.md` pada proyek.

Dokumen pendamping ini tidak mengubah isi atau checksum paket final yang sudah diekspor.
