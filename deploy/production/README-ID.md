# Produksi internal — restore NetWatch melalui UI

Paket ini mendukung pemulihan backup NetWatch dengan memilih **satu file .dump**, tanpa membuat atau mengunggah manifest sendiri. Deployment Compose memakai satu backend. File asli tetap berada pada perangkat Anda; server membuat manifest internal dan memverifikasi histori secara otomatis.

## Instalasi awal

Ekstrak paket ke direktori operator baru; jangan menimpa folder NetWatch atau appmon-dev. Gunakan Python3.9+ dan Docker Compose v2 pada LinuxAMD64.

```
python3 production.py verify
python3 production.py load
python3 production.py init
python3 production.py setup --admin-username admin
```

Setup meminta password admin awal tanpa mencetak atau menyimpannya di paket. Inisialisasi key hanya dilakukan sekali; pengulangan init/setup menolak mengganti instalasi yang sudah ada. Simpan private/runtime.env (mode0600) karena memuat credential dan key pemulihan. Jangan hapus atau menimpa file ini setelah secret dienkripsi.

Untuk akses kantor, ubah APPMON_BIND_IP ke IP internal host dan APPMON_HTTP_PORT sesuai kebutuhan di private/runtime.env. Default127.0.0.1:3223. IP/domain internal dan HTTP diperbolehkan sesuai keputusan pengguna; domain publik, TLS aplikasi, dan proxy eksternal bukan prasyarat. DB/metrics tidak dipublish ke host.

```
python3 production.py start
python3 production.py status
```

Buka alamat UI dan masuk memakai admin awal. Tidak ada perintah paket yang menghentikan NetWatch atau mengambil alih port3123.

## Memulihkan dari halaman Backup & pemulihan

1. Bila target monitoring memakai IP private, tinjau izin jaringan di Konfigurasi. Untuk BNPB tersedia checkbox bnpb.go.id/subdomain yang sebelumnya sudah disetujui operator. Restore mempertahankan izin jaringan Rust yang sedang berlaku; file backup tidak memberi akses private baru secara diam-diam.
2. Pada **Pulihkan backup NetWatch**, pilih file .dump maksimal50MiB, konfirmasikan sumber file yang dipercaya, lalu klik **Periksa dan pulihkan**. Tidak ada input manifest untuk alur ini.
3. Tunggu pembacaan arsip, penyiapan, import dan verifikasi. Progres tersimpan di server dan dapat dilanjutkan sesudah memuat ulang halaman/masuk kembali. Hanya satu restore yang berjalan pada satu waktu.
4. Halaman menampilkan jumlah histori/domain/pengguna dan rentang waktu setelah verifikasi lulus. Database aktif belum diganti. Anda dapat membatalkan hasil staging.
5. Klik **Gunakan data hasil restore** dan konfirmasikan. Backend mengakhiri worker lama secara terkontrol dan memuat ulang ke database terverifikasi. Compose restart policy harus tetap unless-stopped. Masuk kembali dengan akun/password yang ada dalam backup NetWatch; akun admin awal tidak otomatis ditambahkan ke dataset backup.
6. Histori lama tetap ada dan scheduler menambahkan hasil baru ke dataset tersebut. Telegram tetap nonaktif dan outbox impor ditahan sampai operator meninjau pengiriman. Atur kembali jadwal backup yang diinginkan melalui UI.

Database sebelumnya tidak dihapus. Data yang dibuat setelah checkpoint backup tidak otomatis digabungkan; pemilihan backup adalah keputusan operator. Data yang sudah dibuang retention sumber dan tidak ada dalam backup tidak dapat diciptakan kembali. SLA lama dapat berstatus partial karena lifecycle historis sebelum capture tidak tersedia.

## Apa yang diverifikasi

Arsip hanya diproses untuk admin yang mengonfirmasi sumber tepercaya. Worker membuat database sementara dan tujuan baru. Seluruh job internal Timescale hasil salinan dinonaktifkan sebelum mode restore ditutup; scalar decompression dipakai untuk arsip2.17.2 yang diuji. Jumlah histori dibandingkan dengan count fisik chunk mentah dan _ts_meta_count compressed, sehingga histori terkompresi tidak terlewat.

Adapter menolak schema/config yang belum dikenal, menghasilkan manifest internal, dan menjalankan atomic streaming importer. Seluruh field setiap history dibandingkan sesudah normalisasi timezone. Key target dipertahankan, secret diimport terenkripsi; antrean non-sent tetap hold. Import/validasi gagal tidak mengganti pointer database aktif dan kandidat yang gagal dibersihkan. Tidak ada Docker socket dipasang ke aplikasi; worker memakai tool PostgreSQL dalam image.

Nama file backup NetWatch standar memakai UTC, sedangkan timestamp naive pada backup yang diuji memakai WIB/Asia-Jakarta. UI menangani mapping ini otomatis untuk kontrak NetWatch yang diuji. Manifest internal/history stream/arsip upload sementara dihapus setelah proses; ringkasan job dan pointer database aktif disimpan pada volume backups yang persisten. Pertahankan volume database, backups dan runtime.env bersama instalasi.

## Backup AppMon Rust dan operasi lanjutan

Formulir **Unggah backup AppMon Rust** yang terpisah tetap memakai dump+manifest native Rust. Formulir itu bukan alur migrasi NetWatch. Backup native mempunyai pasangan <nama>.dump.json yang dibuat otomatis oleh Rust. Pemulihan native saat ini tetap memakai maintenance CLI ke database baru.

```
python3 production.py stop
python3 production.py backup
python3 production.py start
```

Backup CLI memilih database aktif dari pointer yang sama dengan backend, termasuk setelah restore UI. Backup meninggalkan worker berhenti sampai start. Menghapus pointer/volume atau menimpa key bukan cara rollback; simpan database sebelumnya dan tinjau checkpoint sebelum maintenance. Ini bukan mekanisme penggabungan delta kembali ke Python.

Jalur CLI prepare-netwatch.py→production.py restore masih tersedia untuk operator yang memilih migrasi offline sebelum setup UI. Tidak diperlukan untuk pemulihan NetWatch melalui halaman di atas.

Paket berisi image AMD64 dan tooling, tanpa dump pelanggan, runtime.env, password atau key. Pengujian release dilakukan lokal; deployment/peralihan server harus dilakukan secara terpisah atas instruksi pengguna.
