# Validasi G10 pada dev server

Paket ini menjalankan fixture baru milik validator, bukan deployment produksi. Proses panjang berjalan di dev server dan tidak bergantung pada chat atau koneksi SSH. Default G10 adalah 120 detik warmup, 60 menit normal, enam jam mixed dan drain. Mode smoke selalu `SMOKE_NOT_G10`; durasi pendek tidak dapat menghasilkan penerimaan G10.

## Penyimpanan artefak

Source runner, skrip packaging, pengujian, panduan dan checksum kecil tetap dilacak Git. Direktori `/artifacts/` adalah output lokal yang diabaikan Git; clone baru tidak menyertakan arsip handoff, image bundle atau hasil smoke. Salinan lokal yang sudah ada tidak dihapus.

Paket final saat ini berada di `artifacts/devserver-validation/` pada mesin pembuat. Belum ada lokasi unduhan bersama yang ditetapkan. Untuk dev server, ambil paket dari operator pembuat melalui kanal tepercaya atau bangun ulang dengan prosedur di bawah. Jika dibagikan, gunakan penyimpanan artefak privat atau release yang sudah diperiksa aman untuk publik, catat lokasi distribusinya, lalu verifikasi checksum. Paket hasil build ulang mempunyai identitas dan checksum sendiri; jangan memakai pin paket lama.

Metadata paket 1 Desember 2026:

- [SHA-256 arsip handoff](appmon-g10-devserver-handoff-final-20261201.tar.gz.sha256).
- [SHA-256 manifest handoff](handoff-manifest-final.sha256), pin manifest untuk `package.py load`, bukan checksum arsip.
- [SHA-256 arsip hasil smoke](smoke-final-20261201-evidence.tar.gz.sha256).
- [Panduan singkat operator](JALANKAN-DI-DEVSERVER.md).

Jalankan pemeriksaan checksum arsip dari direktori yang memuat arsip dan salinan file `.sha256` terkait. Bukti mentah historis di dokumentasi belum dipindahkan dalam perubahan ini; path absolut pada hasil pengujian lama tetap merupakan catatan run asli. Penghapusan tracking artefak tidak membersihkan binary dari riwayat commit sebelumnya.

## Isi dan batas pengukuran

- Hub memakai image pilot dengan CA fixture khusus, handler/worker/storage produksi, 50 domain sintetis dan seed 30 hari/2.160.000 row. Image produksi dipakai untuk migration/bootstrap. Kedua image mempunyai pin terpisah.
- Lima API reader memodelkan polling UI. Paket ini tidak memasang browser/frontend; parity browser dibuktikan terpisah.
- Lima puluh proses agent nyata mempunyai key, watch root dan spool masing-masing; setiap proses memantau 10 file dengan 10 perubahan/menit. Ini simulasi 50 host dalam satu container, bukan pengujian 50 mesin terpisah. Simulator agent berbagi dev server dan dapat memengaruhi resource fisik; budget container Hub tetap dicatat terpisah.
- Fixture network hanya berada di jaringan Docker internal. API/metrics memakai port loopback dinamis. Tidak ada URL atau database produksi sebagai input. Sender Telegram tidak diaktifkan.
- Host Ubuntu24.04/x86_64, CPU/memory, mount data Docker, ruang disk dan probe IO64MiB dicatat dari observasi. Nilai yang tidak dapat dibuktikan tetap pending. Mesin dengan storage nominal200GB dapat memiliki filesystem lebih kecil; angka hasil pengamatan tidak dinaikkan agar lolos.

## Siapkan dev server

Diperlukan Ubuntu24.04 AMD64, Docker Engine lokal yang dapat diakses operator, Python3.10+, OpenSSL dan systemd user manager. Gunakan host dev yang khusus untuk profil ini; jangan menjalankan build atau workload lain selama normal. Namespace wajib dimulai `appmon-dev-` dan tidak memakai nama deployment existing.

Aktifkan linger untuk user operator agar service tetap berjalan setelah logout:

```sh
loginctl enable-linger "$USER"
```

Paket tidak memasang service atau mengubah produksi otomatis. Lihat [checklist operasi](ops-checklist.md) dan [review offline](offline-review.md) untuk bukti yang harus dilengkapi operator.

## Bangun dan pindahkan handoff offline

Pada mesin build, siapkan JSON dengan lima **image ID immutable**: `backend`, `pilot_backend`, `agent`, `fixture`, `database`. Semuanya harus tersedia lokal dan LinuxAMD64; tag floating ditolak. Image agent harus menyertakan binary nyata `/usr/local/bin/appmon-agent` dan Python3 untuk supervisor. Image fixture memerlukan Python3.

Build-source proof juga memuat Dockerfile produksi, Dockerfile pilot, Cargo source dan lockfile. Jalankan pada checkout rilis setelah native regression selesai; status pending tidak dapat dipakai untuk membuat handoff final. Mesin build membutuhkan ripgrep untuk mencocokkan inventory source native.

```sh
python3 capture_source.py --repository /absolute/path/App-Mon-Rust \
  --native-proof /absolute/path/final-regression-results.json \
  --output /absolute/path/release-source-proof.json
python3 package.py build --config /absolute/path/release-images.json \
  --build-source-manifest /absolute/path/release-source-proof.json \
  --output /absolute/path/appmon-validation-handoff.tar.gz
```

`release-source-proof.json` berisi `source_sha256` dari source rilis yang diuji. Output memberikan SHA256 archive dan manifest. Simpan pin tersebut melalui kanal yang dipercaya. Paket memuat scripts, manifest dan `images.tar`; tidak memuat backup DB, token, key runtime atau log privat.

Setelah memverifikasi SHA256 archive terhadap pin, ekstrak pada dev server. Periksa dan load seluruh byte sebelum mulai:

```sh
tar -xzf appmon-validation-handoff.tar.gz
cd appmon-devserver-validation
python3 package.py load --directory "$PWD" --expected-manifest-sha256 MANIFEST_SHA_DARI_BUILD
```

Load memakai images yang dibawa paket; runner tidak melakukan pull jaringan.

## Mulai tanpa chat aktif

Pilih run root di luar direktori paket. Setiap launch membuat run directory baru dan menolak pemakaian ulang output.

```sh
python3 runner.py launch --config "$PWD/profile.json" \
  --run-root "$HOME/appmon-validation-runs" --namespace appmon-dev-pilot
```

Default supervisor adalah systemd user unit dengan linger dan `Restart=no`. Sistem tidak melanjutkan hitungan jam setelah restart/reboot. Launch mencetak `run_dir`, `run_id` dan PID. Anda dapat menutup SSH/chat setelah unit aktif. Untuk smoke pendek pada host non-Ubuntu/emulasi, gunakan `--mode smoke --supervisor session`; hasilnya bukan bukti G10 native.

```sh
python3 runner.py status --run-dir /absolute/path/run-dir
python3 runner.py stop --run-dir /absolute/path/run-dir
```

Stop mengizinkan pengumpulan bukti dan cleanup. Jangan memakai `kill -9` untuk menghentikan run biasa. Jika worker atau boot terputus, status menjadi interrupted; analisis bukti yang tersisa dan bersihkan resource miliknya:

```sh
python3 runner.py recover --run-dir /absolute/path/run-dir
```

Recovery tidak meneruskan durasi atau mengubah run terputus menjadi PASS. Profil timed harus diulang dalam run baru. Resource hanya dibersihkan melalui label namespace run; container/network/volume lain tidak dihapus.

## Ambil bukti

Worker selalu menjalankan postprocessor, termasuk saat health/fase gagal. Expected/actual500file hash, final health dan seluruh pemeriksaan tetap dicatat sebelum cleanup. Jika resource tidak tersedia, pemeriksaan gagal dengan alasan; tidak dilewati sebagai sukses. Agent dan Hub memakai handshake agar database tidak dibersihkan sebelum collection agent selesai.

Setelah terminal, `evidence.tar.gz` dibuat otomatis di run directory. `public/status.json` tersedia tanpa membuka log/key privat. Archive evidence hanya memuat `bundle-manifest.json` dan file regular `public/*`; tidak ada directory privat, log, symlink atau certificate private key.

```sh
python3 runner.py collect --run-dir /absolute/path/run-dir \
  --output /absolute/path/another-evidence-copy.tar.gz
```

Output collect berisi hash archive/manifest, run/source/image pins untuk review offline. Jangan menyalin direktori `private/`. [Verifier](offline-review.md) membutuhkan expected pins yang diterima reviewer; tanpa pin, hasil pending. Long workload yang lulus tidak otomatis menyetujui cutover: native host, disk, key recovery, allowlist dan keputusan owner tetap memerlukan bukti masing-masing. Runner tidak membuka writer produksi atau mengaktifkan sender.

## Peta output

`public/run-manifest.json` mengikat source, image, mode dan durasi; `host-observations.json` menyimpan pengukuran mentah; `pilot-*` dan `agent50-*` menyimpan timeline/checks/hash proof; `analysis.json` dan role proof merangkum acceptance; `cleanup.json` memeriksa resource tersisa. Setiap bundle mempunyai manifest SHA256/size perfile. File historis Fase10 tidak ditimpa karena tiap launch memakai run root baru.
