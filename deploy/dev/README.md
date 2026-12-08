# Instalasi dev Ubuntu permanen (Fase 10)

Paket privat ini berisi data pengguna, hash password dan konfigurasi dari backup terpilih. Simpan dengan permission terbatas dan jangan unggah ke Git atau kirim sebagai evidence publik.

## Kebutuhan
Ubuntu 24.04 AMD64, Docker Engine aktif, plugin `docker compose`, Python 3, minimal 4 vCPU/8 GB RAM dan ruang kosong setidaknya 20 GB. Dev 100 GB diperbolehkan; ini bukan penerimaan produksi 200 GB. Tidak perlu source, Node, Rust atau internet untuk memuat image. Monitoring memerlukan koneksi keluar ke target.

## File upload
Upload arsip `appmon-dev-ubuntu-20261206.tar.gz` dan sidecar `.sha256` ke `~/appmon-dev-upload`. Jangan ekstrak ke folder paket G10 atau menimpa instalasi lama.

```bash
mkdir -p ~/appmon-dev-upload
cd ~/appmon-dev-upload
sha256sum -c appmon-dev-ubuntu-20261206.tar.gz.sha256
mkdir -m 700 ~/appmon-dev
# Folder ini harus baru/kosong.
tar -xzf appmon-dev-ubuntu-20261206.tar.gz -C ~/appmon-dev
cd ~/appmon-dev
python3 dev.py verify
python3 dev.py install
python3 dev.py status
```

Installer memulihkan 59 domain dan 570.670 histori dari backup 18 Juni 2026, dengan timestamp lama WIB. Backup asli disertakan pada `data/original-backup.sql.gz`; data setelah checkpoint tidak termasuk. Seluruh akun dan hash password lama dipertahankan. Jangan menjalankan importer Python lama pada database ini. Installer menolak menimpa kunci atau mengimpor ulang instalasi yang sudah ada. Jika instalasi terhenti, simpan `private/runtime.env` dan log lokal; jangan menghapus volume atau key untuk mencoba ulang.

Setelah start, worker melakukan monitoring nyata terhadap domain aktif dari backup. Hasil baru disimpan pada database DEV. Telegram dinonaktifkan pada salinan dev, outbox imported tetap hold, dan allowlist internal kosong sampai Anda mengisinya melalui konfigurasi. Otomatisasi backup mengikuti pengaturan UI; jangan menjalankan G10 soak bersamaan dengan instalasi dev aktif. Tidak ada agent sintetis; agent nyata perlu didaftarkan secara terpisah melalui UI.

## Akses UI dari komputer Anda
Jalankan pada terminal komputer Anda (bukan terminal SSH server):

```bash
ssh -N -L 3223:127.0.0.1:3223 pc@IP_DEV_SERVER
```

Buka http://localhost:3223 di browser. Gunakan akun admin/password dari aplikasi lama pada tanggal backup. Tidak ada password default atau reset otomatis. Jika password lama tidak diketahui, laporkan untuk prosedur reset akun dev terkontrol. SSH tunnel ini harus tetap hidup selama akses browser; aplikasi tetap berjalan jika tunnel/SSH ditutup. Port 3223 hanya loopback server; database dan metrics tidak dipublikasikan.

## Container dan penyimpanan
Container Compose: `appmon-dev-db-1`, `appmon-dev-backend-1`, `appmon-dev-frontend-1`. Volume: `appmon-dev_database`, `appmon-dev_backups`. Project Compose terpisah dari seluruh `appmon-dev-pilot-*` pengujian. Restart policy `unless-stopped` menghidupkan kembali service setelah Docker/server restart, kecuali sengaja dihentikan. Rootless Docker memerlukan user service/linger sesuai konfigurasi server.

```bash
cd ~/appmon-dev
python3 dev.py status
python3 dev.py logs
python3 dev.py stop
python3 dev.py start
```

`stop` mempertahankan seluruh data. Jangan gunakan `down -v`, volume prune atau menghapus `private/runtime.env`. File itu memuat password database dan kunci untuk membaca konfigurasi terenkripsi. Simpan salinan terenkripsi/terbatas terpisah dari server; jangan kirim isinya ke chat.

## Backup dan latihan pemulihan
Command berikut menghentikan backend/UI sementara agar tidak ada writer/sender berjalan bersamaan, kemudian menyalakannya lagi. Gunakan saat Anda siap menerima jeda dev.

```bash
python3 dev.py backup
python3 dev.py drill
```

`backup` menyimpan arsip pada volume backup dan laporan privat `private/latest-backup.json`. `drill` membuat backup lalu restore ke database baru `appmon_restore_dev_<timestamp>` pada server database dev yang sama, memeriksa table/checksum, sequence dan audit, tanpa mengganti database aktif. Laporan `private/restore-drill.json` dapat direview setelah disanitasi. Database drill sengaja dipertahankan untuk pemeriksaan, sehingga membutuhkan ruang tambahan; bukan simulasi kehilangan seluruh server. Pemulihan server baru tetap memerlukan salinan arsip dan key di luar server. Arsip backup bisa diunduh lewat menu Backup UI; simpan bersama prosedur dan key terpisah.

## Uji penggunaan Anda
Login, buka dashboard/domain/histori, periksa data lama; jalankan pemeriksaan manual pada domain yang Anda kelola; pastikan hasil baru muncul; tambah/edit/nonaktifkan satu domain dev melalui UI. Periksa Settings, Reports/PDF dan Backup. Target private harus dimasukkan secara spesifik ke allowlist; jangan izinkan seluruh private network secara umum. Daftarkan agent nyata saat host dan koneksinya tersedia. Hasil penggunaan ini adalah penerimaan operator Fase 10, bukan izin cutover.

Fase 11 tidak dimulai. Kelulusan dev tidak otomatis mengesahkan hardware, jaringan dan pemulihan produksi.
