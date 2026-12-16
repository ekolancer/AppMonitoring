# App-Mon-Rust

Aplikasi monitoring domain mandiri: backend dan agent Rust, PostgreSQL/TimescaleDB, frontend React/nginx. Restore backup NetWatch melalui UI tetap didukung untuk menyambungkan history lama dengan monitoring baru. Runtime aplikasi tidak membutuhkan Python.

## Jalankan aplikasi

Dari root repository, dengan Docker dan Compose v2 aktif:

```sh
docker compose up -d --build --wait
```

Buka http://127.0.0.1:3223. Perintah yang sama digunakan untuk build pertama dan pembaruan source, baik lokal maupun produksi internal. Build pertama membutuhkan internet dan dapat lebih lama; image saat ini Linux AMD64 (Mac Apple Silicon memakai emulasi).

Password awal admin:

```sh
docker compose run --rm --no-deps config-init initial-admin-password
```

Jangan bagikan hasilnya. Ganti password setelah login. Jika port3223 sudah dipakai, salin `.env.example` ke `.env` dan set `APPMON_HTTP_PORT=3224` sebelum menjalankan Compose.

Project default `appmon-repo` menyimpan database, backup dan key dalam named volume. Instalasi pertama kosong; build/up berikutnya pada project yang sama mempertahankan isinya. Data dari instalasi/project lain tidak terhubung otomatis. Jangan gunakan `down -v` pada instalasi berisi data.

## Panduan

- [Deployment, update, backup dan restore](docs/DEPLOYMENT.md)
- [Pengembangan lokal](docs/DEVELOPMENT.md)
- [Pengujian](docs/TESTING.md)
- [Agent Linux](docs/AGENT.md)
- [Status dan batas dukungan](docs/PROJECT-STATUS.md)
- [Spesifikasi shell UI](docs/design/figcraft-shell.md)

Compose root adalah satu-satunya entry point deployment aplikasi. Konfigurasi di `deploy/tests` khusus fixture pengujian. Jangan masukkan dump pelanggan, key, `.env`, ekspor credential, log atau hasil build ke Git.
