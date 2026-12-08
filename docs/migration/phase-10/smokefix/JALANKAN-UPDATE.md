# Update dev SMOKEFIX — Fase 10

Paket ini memperbaiki SLA lebih dari 50 domain, Visual Timeline, dan menambah diagnostik worker. Data dan kunci instalasi lama dipertahankan. Tidak ada reimport backup atau perubahan allowlist otomatis. G10 tetap belum disahkan.

Upload arsip update dan `.sha256` ke `~/devserver-validation`. Jangan ekstrak di atas instalasi `~/appmon-dev`.

```bash
cd ~/devserver-validation
sha256sum -c appmon-dev-smokefix-20261208.tar.gz.sha256
tar -xzf appmon-dev-smokefix-20261208.tar.gz
cd appmon-dev-smokefix-update
python3 diagnose.py --directory "$HOME/appmon-dev" --output "$HOME/appmon-before-smokefix.json"
python3 update.py --directory "$HOME/appmon-dev" --check-only
python3 update.py --directory "$HOME/appmon-dev"
python3 diagnose.py --directory "$HOME/appmon-dev" --output "$HOME/appmon-after-smokefix.json"
```

`update.py` memverifikasi checksum, menolak workload validation aktif, membuat backup database melalui installer lama, lalu mengganti image backend/frontend. Database, volume, runtime.env, kredensial, dan network policy tidak diubah. Salinan compose dan manifest sebelumnya disimpan dalam `~/appmon-dev/private/before-smokefix-*`. Jika backup atau start gagal, hentikan langkah lanjutan dan kirim pesan error; jangan jalankan install atau menghapus volume. Tidak perlu mengulang soak G10 sebelum monitoring nyata berfungsi.

Setelah update, biarkan berjalan setidaknya satu interval monitoring (default 5 menit), lalu ambil diagnostik kedua dengan nama baru:

```bash
python3 diagnose.py --directory "$HOME/appmon-dev" --output "$HOME/appmon-after-smokefix-5min.json"
```

Buka tunnel dari komputer lokal, bukan terminal Ubuntu:

```bash
ssh -N -L 3223:127.0.0.1:3223 pc@10.224.18.154
```

Login kembali di http://localhost:3223. Periksa Dashboard → Worker, timestamp hasil, SLA & time-series, serta detail domain → Visual Timeline. Kirim file diagnostik sebelum/sesudah dan beri tahu sesi browser sudah login agar pengujian operasional dapat dilanjutkan.

File diagnostik berisi host/IP internal dan status pekerjaan; simpan privat dan kirim hanya di sesi review ini. Tidak memuat token, password, atau private key. `review_only_private_allowlist_candidates` adalah kandidat host + IP /32 atau /128 + HTTPS 443; belum diberi izin. Review target yang benar-benar Anda miliki sebelum memasukkannya ke Konfigurasi → Allowlist target internal. HTTP fallback/redirect perlu izin terpisah. Jangan memakai allowlist seluruh private network.

Batas bukti: pengujian lokal menggunakan salinan backup dan transport terkontrol. DNS/routing/allowlist Ubuntu harus dibuktikan dari diagnostik server; keberhasilan lokal tidak berarti semua target Ubuntu sudah dapat dipantau.
