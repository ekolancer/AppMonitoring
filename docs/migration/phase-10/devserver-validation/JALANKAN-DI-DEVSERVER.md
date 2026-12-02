# Menjalankan validasi G10 di dev server

Pengujian berjalan mandiri di server; chat dan SSH boleh ditutup setelah service aktif. Profil penuh membutuhkan sekitar 7 jam ditambah persiapan/pengumpulan: 60 menit normal dan 6 jam mixed. Ini memakai data dan layanan fixture baru, bukan database produksi.

## Lokasi paket

Arsip merupakan output lokal di `artifacts/devserver-validation/` pada mesin pembuat dan tidak disertakan dalam clone Git. Ambil arsip dari operator pembuat; gunakan [checksum yang dilacak](appmon-g10-devserver-handoff-final-20261201.tar.gz.sha256). Belum ada lokasi unduhan bersama. [Kebijakan penyimpanan dan cara build ulang](README.md) menjelaskan distribusi paket; build ulang memerlukan checksum/pin baru.

## Persiapan

Gunakan Ubuntu 24.04 AMD64 dengan Docker Engine lokal, Python 3.10+, OpenSSL dan systemd user. Operator harus dapat mengakses Docker. Salin arsip berikut beserta file `.sha256` ke direktori kosong pada server:

`appmon-g10-devserver-handoff-final-20261201.tar.gz`

## Verifikasi dan muat image

Jalankan dari direktori tempat arsip disalin:

```sh
sha256sum -c appmon-g10-devserver-handoff-final-20261201.tar.gz.sha256
tar -xzf appmon-g10-devserver-handoff-final-20261201.tar.gz
cd appmon-devserver-validation
python3 package.py load --directory "$PWD" --expected-manifest-sha256 1fc4b7a683f49401d7a0c4fc2c69d9a44073c006e1e608b0bbe1bf30663d7086
```

Lanjutkan hanya bila checksum dan load berhasil. Load memakai image dalam arsip; tidak membutuhkan pull image dari internet.

## Mulai pengujian

Aktifkan proses user agar tetap hidup setelah logout, lalu mulai run baru:

```sh
sudo loginctl enable-linger "$USER"
python3 runner.py launch --config "$PWD/profile.json" --run-root "$HOME/appmon-validation-runs" --namespace appmon-dev-pilot
```

Perintah mencetak `run_dir`. Simpan nilainya. Service tidak meneruskan run yang terputus/reboot menjadi hasil lulus. Anda dapat menutup SSH/chat setelah launch berhasil.

## Lihat status dan ambil hasil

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
