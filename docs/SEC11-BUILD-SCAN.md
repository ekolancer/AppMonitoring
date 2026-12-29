# SEC-11 · Paket YARA dan tahap build

28 Desember 2026 · Linux AMD64 · Trivy 0.77.0 · basis advisory 01.20 UTC. Lanjutan [baseline P1](SEC11-P1-SCAN.md). Angka per image dalam urutan P0/P1/P2/P3. Jangan menjumlahkan baris sebagai CVE unik karena lapisan dan paket dipakai bersama.

> Pembaruan 29 Desember 2026. [Mitigasi AppMon](SEC11-YARA-MITIGATION.md) menghapus YARA klasik dari image baru. Angka dan status paket di bawah adalah baseline sebelum mitigasi.

## Preserve

- [x] WebShield menerima aturan teks valid dan menolak aturan salah dengan HTTP 422 tanpa mengganti versi manifest. Versi bertahan setelah container dibuat ulang. Agent tetap memakai YARA-X.
- [x] Frontend lulus 117 pengujian pada host dan builder, termasuk pergantian tahun dan hari kabisat WIB. Format tanggal memakai bagian kalender eksplisit agar tidak bergantung pada urutan lokal ICU.

## Optimize

- [x] Debian yara dan libyara10 naik dari 4.5.2 ke 4.6.0-1. [Rilis upstream](https://github.com/VirusTotal/yara/releases/tag/v4.6.0) dan [status Debian](https://security-tracker.debian.org/tracker/source-package/yara) mendukung penutupan CVE-2026-142639, dua entri P2.
- [ ] CVE-2026-88340 dan CVE-2026-88341 (empat entri P2) serta CVE-2019-19648 (dua P3) masih terbuka berdasarkan status vendor. Periksa kembali saat patch tersedia. Jangan memuat aturan biner dari pengguna. Backend hanya menjalankan yarac pada teks aturan, tanpa memindai Mach-O. Uji pembacaan memakai hasil kompilasi sendiri.

Trivy menginventarisasi 82 paket pada image pembanding Debian Forky/sid dan memperingatkan versi ini belum ada dalam daftar EOL. Inventaris apk juga tidak mencakup berkas Debian yang diekstrak. Nol pada dua pemeriksaan ini tidak membuktikan paket bebas CVE. Dockerfile memverifikasi SHA-256 setiap unduhan .deb dan menyimpan metadata paket di /usr/share/appmon/packages. Bandingkan versi terhadap tracker Debian setiap pembaruan.

## Extend

Jalankan `bash deploy/ci/scan-build-stages.sh artifacts/tests/sec11-build` di root repository. Setiap target memakai helper CI yang sama, tanpa filter advisory. Gunakan `bash deploy/ci/scan-dependencies.sh image DIREKTORI IMAGE` untuk runtime. Periksa ringkasan meskipun exit code nol. Cakupan hanya tahap produksi lokal, di luar image khusus pengujian dan service hosted CI.

| Tahap | Sebelum | Sesudah |
|---|---|---|
| Backend build | 24/882/3137/2496 | 0/0/0/0 |
| Agent build | 24/882/3137/2496 | 0/0/0/0 |
| unpack | baru | 0/0/0/0 |
| pgtools | 2/114/204/189 | 0/0/0/0 |
| runtime_tools | 0/64/117/116 | 0/0/0/0 |
| extension | 41/669/551/266 | 0/0/0/0 |
| tools | 0/3/6/3 | 0/0/0/0 |
| Frontend build | 4/68/55/48 | 0/0/0/0 |
| Frontend runtime | 0/19/23/12 | 0/0/0/0 |

- [x] Delapan target selesai dipindai. Builder Rust memakai Wolfi dengan Rust 1.100.0 melalui rustup. Builder frontend memakai Node 26 di Alpine. Ekstensi dikompilasi dari arsip 2.17.2. Pemindaian antara menemukan 1/29/32/4 pada pustaka Go bawaan gosu. Menghapus helper yang tidak dipakai di tahap extension menghasilkan nol temuan pada 73 paket tanpa mengubah ID runtime database.
- [x] Pemindaian runtime Compose mencakup database (46 paket), backend (47), frontend (71) dan pemindaian agent terpisah (25). Masing-masing 0/0/0/0 dalam cakupan Trivy. Trivy juga memperingatkan Alpine 3.25 belum tercantum di daftar EOL. Angka ini tidak mencakup audit kode yang dikompilasi manual atau seluruh rantai pasok.
- [x] SHA-256 yara, yarac dan libyara.so.10 pada backend Compose sesuai dengan berkas paket pembanding. pg_dump, pg_restore dan libpq.so.5 identik dengan baseline P1.
- [x] Instalasi Compose dari sumber, build ulang, pembuatan ulang container, migrasi 66, upgrade dari baseline P1, restart, preferensi pengguna dan rollback snapshot lulus. Ikuti [pemeriksaan volume lama](DEPLOYMENT.md#sebelum-mengganti-image-database) karena hanya pustaka TimescaleDB 2.17.2 yang disertakan.
- [x] Restore AppMon dan NetWatch, pemulihan setelah interupsi, audit, kebijakan jaringan, backup terenkripsi dan penolakan kunci salah lulus. Paket agent lulus verifikasi unit systemd, konfigurasi serta batas sumber daya dalam container.
- [x] HTTPS dan HSTS diuji pada fixture lokal dengan frontend baru. Verifikasi CA dan domain produksi tetap ditunda sampai deployment.

Bukti lokal tersedia di `artifacts/tests/sec11-build-20261228/`. Direktori ext berisi hasil sebelum penghapusan gosu. Hasil akhir tahap tersebut berada di all/extension. Image builder memakai cache BuildKit. Gunakan build bersih saat memperbarui pin atau paket OS untuk rilis berikutnya.
