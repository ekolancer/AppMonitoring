# AppMon Rust — paket produksi internal

Paket ini finalisasi lokal. Tidak ada perintah yang menghentikan NetWatch, mengubah server DEV, memindahkan port produksi, atau menghapus volume NetWatch.

## Memeriksa dan menyiapkan

Gunakan Python3.9+ dan Docker Compose v2 di host Linux AMD64. Semua image disertakan offline dan dipin dengan image ID. Ekstrak paket ke direktori milik operator, bukan di atas appmon-dev atau folder NetWatch.

```
python3 production.py verify
python3 production.py load
python3 production.py init
```

Init membuat key sekali, private/runtime.env mode0600 dan direktori0700. Jangan hapus file ini sesudah data/secret dienkripsi; pengulangan init ditolak. Paket, backup NetWatch dan environment/key merupakan file terpisah. Simpan file key sesuai kebijakan lokal yang telah dipilih pengguna. Jangan lampirkan private/ atau normalized snapshot ke tiket/repo.

## Memulihkan backup NetWatch

Backup .dump memuat SQL yang akan dieksekusi pada fixture; gunakan hanya backup NetWatch yang diketahui. prepare-netwatch.py menjalankannya dalam container sementara network-none tanpa mount direktori host (hanya file backup disalin masuk). Jadwal Timescale fixture dinonaktifkan. Role katalog netwatch dibuat NOLOGIN. Decompression scalar dipakai untuk menghindari error bulk decompression pada backup terbaru. Schema asing/unknown config tetap ditolak; tidak ada skip-error saat restore custom dump.

Contoh untuk backup yang diuji:

```
python3 prepare-netwatch.py --backup /path/netwatch-backup-20261215-065330.dump --output /path/private-netwatch-stream --naive-timezone Asia/Jakarta --captured-at 2026-12-15T06:53:30Z
python3 production.py restore --snapshot /path/private-netwatch-stream
```

Timestamp filename backup NetWatch terbaru memakai UTC; kolom timestamp tanpa zona pada backup yang diuji berisi WIB. Jangan menyamakan kedua zona tersebut. Untuk backup lain, gunakan timestamp/checkpoint yang benar, bukan menyalin tanggal contoh. Adapter format2 menggunakan revision kontrak schema legacy yang tetap; bukan mengklaim commit source deployment terbaru. Snapshot normalisasi dibatasi manifest importer (metadata50MiB, history2GiB/10jutarow); hasil di luar budget ditolak.

Restore memerlukan tujuan baru/kosong; existing installation dan proses backend/frontend aktif ditolak. Tidak menimpa history yang sudah dipakai. Setelah migrate/dry-run/apply, seluruh field history dibandingkan dengan stream sumber setelah normalisasi timezone. Indeks partial legacy diterapkan; pending outbox impor tetap hold. Telegram dan backup-on-startup dinonaktifkan khusus target Rust agar tidak mengirim ulang atau langsung bertabrakan saat awal; konfigurasi sumber tidak diubah. File private/installed.json hanya dibuat setelah pemeriksaan lulus. Perintah restore belum menyalakan monitoring/sender.

Kalau restore terputus/gagal, jangan menghapus key atau mencoba memaksa apply ke tujuan berisi data. Pertahankan bukti lokal dan gunakan tujuan DB baru yang ditinjau. Importer menolak target berisi data. Tidak ada opsi reset/delete data otomatis.

## Membuka layanan sesudah verifikasi

Tahap berikut hanya dijalankan operator saat memang akan memakai Rust. Untuk akses kantor, edit hanya APPMON_BIND_IP dan APPMON_HTTP_PORT di private/runtime.env. Misalnya IP host internal dengan port3223; nilai default127.0.0.1. DB dan metrics tidak dipublish ke host. HTTP internal diizinkan sesuai keputusan pengguna; domain publik/TLS/proxy eksternal tidak diwajibkan.

```
python3 production.py start
python3 production.py status
```

Start menyalakan namespace appmon-prod saja. Ini tidak menghentikan NetWatch; hindari dua scheduler/sender yang melayani tujuan produksi sama. Peralihan produksi bukan bagian uji lokal yang sudah dilakukan. Login memakai akun/hash password hasil import, tidak mereset akun. Agent registry/data ikut dipindahkan sesuai kontrak, tetapi credential protocol baru mungkin perlu enrollment ulang; itu tidak mempengaruhi kontinuitas history monitoring.

```
python3 production.py stop
python3 production.py backup
```

Backup menghentikan writer Rust sementara dan meninggalkannya berhenti sampai operator menjalankan start. Backup native Rust selanjutnya memakai backup-create/backup-verify/backup-restore ke DB baru dan key yang sama; backup NetWatch masuk melalui prepare+import, bukan dikirim ke backup-restore Rust. Histori yang telah dibuang oleh retention NetWatch dan tidak ada dalam backup tidak dapat diciptakan kembali. SLA lama dapat partial karena rekaman lifecycle lama tidak tersedia; angka coverage tidak dipalsukan.
