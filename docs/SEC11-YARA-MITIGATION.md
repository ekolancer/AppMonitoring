# SEC-11 · Mitigasi YARA pada WebShield

29 Desember 2026, Linux AMD64. Tindak lanjut [hasil pemindaian sebelumnya](SEC11-BUILD-SCAN.md). Status [paket Debian](https://security-tracker.debian.org/tracker/source-package/yara) tetap terbuka. Mitigasi ini berlaku untuk image baru yang dibangun dari repository.

| Advisory | Dampak potensial pada YARA klasik | Jalur di AppMon |
|---|---|---|
| [CVE-2026-88340](https://security-tracker.debian.org/tracker/CVE-2026-88340) | Kesalahan pengelolaan memori saat memuat aturan terkompilasi | API menerima teks. Uji lama membaca hasil kompilasinya sendiri. Validator baru tidak memuat aturan terkompilasi. |
| [CVE-2026-88341](https://security-tracker.debian.org/tracker/CVE-2026-88341) | Proses dapat berhenti ketika memuat aturan terkompilasi | Tidak ada endpoint unggah berkas aturan biner. Pembacaan hasil kompilasi di uji image sudah dihapus. |
| [CVE-2019-19648](https://security-tracker.debian.org/tracker/CVE-2019-19648) | Pemrosesan Mach-O oleh libyara | Backend tidak memindai berkas pengguna. Agent sudah menggunakan YARA-X. |

## Preserve

API tetap memerlukan admin. Batas publikasi tetap 256 sumber, 64 KiB per sumber dan 1 MiB total. Kompilasi berlangsung di proses anak dengan batas tiga detik, lingkungan kosong dan satu kompilasi per proses backend. Transaksi hanya menerbitkan manifest setelah validasi. Tidak ada migrasi atau penulisan ulang otomatis pada aturan lama.

## Optimize

Dockerfile menghapus unduhan Debian yara dan libyara10 beserta CLI, dependensi khusus dan metadata keduanya. Validator `appmon-rule-check` memakai fungsi Rust yang sama dengan agent, YARA-X 1.24.0 tanpa fitur default. Masukan berupa array JSON teks melalui stdin. Tidak ada berkas .yarc atau mode pemindaian. Penolakan mencakup include, peringatan compiler, simbol ganda dan byte NUL.

## Extend

Untuk build lokal di luar Docker, jalankan `cargo build --locked --release -p appmon-agent --bin appmon-rule-check` dan pasang biner tersebut di `/usr/local/bin/appmon-rule-check`. Jika lokasi berbeda, tetapkan `APPMON_RULE_CHECK_PATH` ke jalur absolut biner tepercaya. Variabel lama `APPMON_YARAC_PATH` tidak lagi digunakan.

Sebelum upgrade produksi, periksa aturan aktif pada salinan database. Sintaks atau modul yang hanya diterima YARA klasik dapat menahan publikasi berikutnya. Untuk memeriksa seluruh batch aktif, jalankan dari shell dengan koneksi psql terkonfigurasi ke salinan tersebut dan variabel IMAGE berisi tag backend baru.

```bash
set -o pipefail
psql -XAt -v ON_ERROR_STOP=1 -c "SELECT json_agg(content ORDER BY name) FROM yara_rules WHERE is_active HAVING count(*) > 0" |
  docker run --rm -i --network none --read-only --entrypoint /usr/local/bin/appmon-rule-check "$IMAGE"
```

Lewati pemeriksaan batch jika tidak ada aturan aktif. Jika validasi gagal, periksa kompatibilitas aturan di staging sebelum aktivasi. Image lama masih memuat paket terdampak jika digunakan untuk rollback.

## Verifikasi lokal

```bash
bash deploy/ci/scan-build-stages.sh artifacts/tests/sec11-yara/stages
bash deploy/ci/scan-dependencies.sh rust artifacts/tests/sec11-yara/rust
bash deploy/ci/scan-dependencies.sh image artifacts/tests/sec11-yara/backend "$IMAGE"
bash deploy/ci/check-runtime-image.sh backend "$IMAGE"
python3 -B deploy/production/tests/rule-validator.py "$IMAGE"
```

- [x] Mitigasi CVE-2026-88340, CVE-2026-88341 dan CVE-2019-19648 pada image baru. Ekspor filesystem backend tidak berisi yara, yarac, libyara atau berkas .yarc. Loader validator hanya melaporkan libc, libgcc_s dan loader glibc. Metadata Debian hanya mencakup klien PostgreSQL dan libpq5.
- [x] Trivy 0.77.0 dengan basis advisory 28 Desember 2026 pukul 01.20 UTC menghasilkan nol P0–P3 pada delapan tahap build serta empat runtime. Inventaris runtime mencakup 45 paket backend, 25 agent, 46 database dan 71 frontend. Pemindaian ini terbatas pada paket yang terdeteksi. Trivy memperingatkan Alpine 3.25 belum ada di daftar EOL.
- [x] Scan 498 paket Cargo.lock tidak melaporkan YARA-X. Tetap ada satu P2 terpisah pada rsa 0.9.10 (CVE-2023-49092), sesuai [catatan dependensi](DEPENDENCY-MONITORING.md).
- [x] 30 tes pustaka agent dan 10 uji validator lulus. Aturan bawaan, batas ukuran dan jumlah, penolakan format nonteks serta perlindungan aturan terakhir yang valid teruji.
- [x] Compose baru, build ulang dan pembuatan ulang container lulus. API menolak sintaks salah, simbol duplikat dan NUL tanpa perubahan manifest. Pemeriksaan batch dari psql lulus pada fixture.
- [x] Upgrade dari image YARA 4.6.0 dengan satu aturan sintetis aktif, publikasi aturan kedua, restart dan rollback snapshot lulus. Aturan produksi belum diperiksa.
- [ ] Perbaikan ketiga CVE di paket Debian YARA klasik masih menunggu konfirmasi vendor. Tidak ada pengecualian CVE yang ditambahkan.

Bukti lokal tersimpan di `artifacts/tests/sec11-yara-20261229/`. Verifikasi dilakukan pada fixture terisolasi tanpa aktivasi produksi.
