# Pemantauan dependensi AppMon

Workflow **Dependency monitoring** berjalan setiap Senin pukul 02.23 UTC, saat pull request atau push ke `main` menyentuh manifest, lockfile, definisi image, atau konfigurasi CI, dan melalui pemicu manual. Trivy memindai `Cargo.lock` workspace Rust serta `package-lock.json` frontend, termasuk dependensi pengembangan. Job image membangun backend, frontend, PostgreSQL/TimescaleDB, dan agent untuk Linux AMD64, menjalankan smoke test, lalu memindai paket dalam image hasil build. [Cakupan Rust Trivy](https://trivy.dev/docs/dev/guide/coverage/language/rust/) · [Cakupan npm Trivy](https://trivy.dev/docs/dev/guide/coverage/language/nodejs/)

Setiap job menyimpan JSON lengkap dan ringkasan Markdown selama 30 hari. Ringkasan mencatat komponen dan versi terpasang, severity, versi perbaikan yang dilaporkan, dan 25 temuan pertama menurut prioritas. Job gagal jika pemindaian gagal, inventaris yang diharapkan kosong, atau smoke test gagal. Temuan advisory masuk ke antrean triage. CI aplikasi dan ambang `npm audit --audit-level=high` tetap berlaku.

Dependabot memantau pembaruan Cargo, npm, Dockerfile, Compose fixture, dan GitHub Actions setiap minggu. Versi dan SHA-256 arsip TimescaleDB serta kedua skrip inisialisasi di `deploy/production/Dockerfile.db` diperiksa manual bersama pin service TimescaleDB pada CI. Scan image database tetap memakai hasil build aktual. [Ekosistem Dependabot](https://docs.github.com/en/code-security/reference/supply-chain-security/supported-ecosystems-and-repositories) · [Batas pemrosesan Dockerfile Dependabot](https://docs.github.com/en/code-security/how-tos/secure-your-supply-chain/manage-your-dependency-security/configure-private-registries)

## Urutan triage

| Prioritas | Kriteria | Tindakan |
| --- | --- | --- |
| P0 | CRITICAL atau dukungan reguler OS berakhir | Tinjau segera. Prioritaskan image yang terekspos atau dependensi aktif saat runtime dan gunakan perbaikan vendor atau image berbasis OS yang masih didukung. |
| P1 | HIGH | Tinjau pada siklus patch berikutnya. Jalankan ulang pemindaian setelah memperbarui versi dan digest. |
| P2 | MEDIUM | Jadwalkan setelah P0/P1. Periksa jalur dependensi, fitur, dan target platform yang memakai paket. |
| P3 | LOW atau UNKNOWN | Evaluasi saat pemeliharaan rutin, termasuk penilaian vendor untuk severity yang belum tersedia. |

Periksa apakah paket dan lokasi yang dilaporkan dipakai pada runtime sebelum menentukan tindakan. Jika versi perbaikan kosong, lacak status vendor dan dokumentasikan mitigasi atau penerimaan risiko. Pada PR pembaruan, catat komponen, versi atau digest lama dan baru, advisory yang ditangani, tautan hasil scan, serta hasil tes yang relevan. Perbarui image database pada major PostgreSQL yang sama selama upgrade tersebut kompatibel dengan TimescaleDB dan data yang ada. Verifikasi kesiapan database, migrasi, histori, backup, serta restore pada salinan terisolasi sebelum rollout.

## Baseline 21 Desember 2026

Scan lokal memakai workflow helper yang sama dan database advisory Trivy yang diperbarui pada 21 Desember 2026 pukul 07.15 UTC. Hitungan merupakan entri temuan per paket dan target. Satu advisory dapat muncul pada lebih dari satu paket atau image.

| Komponen | Paket terinventaris | P0 | P1 | P2 | P3 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Workspace Rust | 466 | 0 | 0 | 1 | 0 |
| npm frontend | 345 | 0 | 0 | 0 | 0 |
| Backend | 161 paket OS | 4 | 142 | 346 | 243 |
| Frontend | 71 paket OS | 0 | 19 | 23 | 12 |
| PostgreSQL/TimescaleDB | 103 paket OS | 40 | 328 | 364 | 228 |
| Agent | 155 paket OS | 4 | 142 | 340 | 241 |

1. **P0 database**. Image yang memuat PostgreSQL 16.6 dan TimescaleDB 2.17.2 memakai Alpine 3.21.2. Dukungan reguler cabang Alpine 3.21 berakhir 1 November 2026. Utamakan pin database pada basis OS yang didukung. Periksa juga komponen bawaan yang terdeteksi scanner dan pastikan paket yang dilaporkan memang masuk dalam jalur runtime. [Siklus rilis Alpine](https://alpinelinux.org/releases/)
2. **P0 backend dan agent**. Tinjau basis PostgreSQL Bookworm bersama. Trivy melaporkan temuan kritis pada paket `zlib1g`, `libsqlite3-0`, `libxml2`, dan dependensi biner `gosu`. Bandingkan hasil scan dengan image kandidat dan status perbaikan vendor sebelum mengganti digest.
3. **P1 frontend**. Tinjau digest Nginx/Alpine yang memuat perbaikan untuk paket yang dilaporkan, termasuk BusyBox dan libxml2. Ulangi tes HTTPS, SSE dan upload NetWatch sebelum rollout.
4. **P2 Rust**. Baseline mencatat satu advisory medium untuk `rsa 0.9.10`. [Remediasi CVE-2023-49092](SEC11-RSA.md) memperbarui dependensi induk dan mencatat hasil pengujian autentikasi. Scan Trivy npm dan `npm audit` menghasilkan nol temuan pada baseline ini.

## Hasil regresi

- Validasi workflow dengan `actionlint` dan tiga tes generator laporan lulus. Tes mencakup urutan prioritas, status akhir dukungan, inventaris kosong, dan batas isi ringkasan.
- Dua lockfile dan empat image dipindai melalui helper yang sama dengan CI. Keempat image berhasil dibangun dan lulus smoke test runtime.
- `cargo fmt --all -- --check` lulus setelah normalisasi format pada `Settings::load`. Sebanyak 85 tes unit backend lulus. Lint frontend, 40 tes frontend, build produksi, dan `npm audit --audit-level=high` lulus.
- Drill dengan image hasil build meluluskan HTTPS, HSTS, API, SSE, dan verifikasi unggahan NetWatch.

Verifikasi ini berjalan lokal dengan komponen CI yang ada di repository. GitHub Actions akan menghasilkan run dan artefak hosted setelah workflow dipublikasikan. Baseline ini mencatat prioritas pembaruan, sementara versi aplikasi dan pin image produksi tetap seperti semula.

<a id="sec11-runtime"></a>

## SEC-11 · Verifikasi pra-produksi 28 Desember 2026

[Hasil per image, advisory dan SHA-256](SEC11-RUNTIME-SCAN.md) mencatat scan ulang image lama dan kandidat Linux AMD64 dengan Trivy 0.77.0 dan database advisory yang sama. Jalankan `bash deploy/ci/scan-dependencies.sh image <direktori-per-image> <image>` dan `bash deploy/ci/check-runtime-image.sh <database|backend|agent> <image>`. Periksa inventaris, jumlah CRITICAL dan status EOSL secara terpisah karena exit code scanner saja tidak membuktikan nol P0.

- [x] Database 40 → 0 entri kritis. Alpine 3.21.2 → 3.25.1, tanpa penanda akhir dukungan pada hasil akhir.
- [x] Backend 4 → 0 dan agent 4 → 0. Smoke test ketiga image lulus, termasuk kompilasi aturan bawaan agent sebagai UID 65532.
- [x] Instalasi baru, migrasi, upgrade volume lama, rollback, backup dan kedua jalur restore lulus pada fixture lokal terisolasi.

**Preserve** [Database](../deploy/production/Dockerfile.db) memakai PostgreSQL 16.16 menggantikan 16.6. Stage lama hanya memasok pustaka ekstensi, SQL dan skrip inisialisasi TimescaleDB 2.17.2. Image 2.32.3 hanya memasok timescaledb-tune 0.19.1. Tidak ada ALTER EXTENSION. Backend mempertahankan path pg_dump dan pg_restore 16, age, YARA dan UID runtime. Simpan ketiga volume secara konsisten sebelum rollout. Untuk membatalkan, hentikan penulisan dan gunakan image terdahulu dengan salinan database, konfigurasi dan backup pra-upgrade. Rekonsiliasi perubahan setelah snapshot sebelum membuka trafik.

**Optimize** Database memakai su-exec untuk beralih ke pengguna postgres. Runtime tidak lagi membawa gosu lama, paket Python tertinggal atau timescaledb-parallel-copy. Kandidat backend berbasis server PostgreSQL Trixie masih memuat libxml2 yang ditandai CVE-2026-6653. [Backend](../Dockerfile) kini hanya mengambil dua alat klien dari image PostgreSQL dan memasang dependensi runtime pada Debian Trixie slim. [Agent](../agent/Dockerfile) memakai basis minimal yang sama dengan sertifikat CA. Alat server dan psql tidak tersedia di kedua image aplikasi. Gunakan container database untuk administrasi SQL.

**Extend** [Uji Compose](../deploy/production/tests/repository-compose-smoke.cjs) memeriksa build ulang dan force-recreate. Database baru melaporkan server_version_num 160016, ekstensi 2.17.2 dan migrasi 66. Uji upgrade terpisah pada skema 66 memeriksa login MFA, histori, domain, konfigurasi, kunci, backup, WebShield, target SLA, insiden dan outbox setelah upgrade, restart dan pemulihan snapshot 16.6. Preferensi yang ditulis setelah upgrade bertahan saat restart.

[Drill BE-20](../deploy/production/tests/restore-roundtrip-fixture.py) memakai APPMON_RESTORE_FIXTURE_IMAGE untuk backend dan kini menerima APPMON_RESTORE_FIXTURE_DATABASE untuk database. Uji backend baru pada database lama dan baru meluluskan backup native, restore satu observasi native serta dua NetWatch termasuk satu terkompresi, observasi baru, interupsi, aktivasi, rollback, audit dan kebijakan jaringan.

**Batas bukti** Hasil berlaku pada image runtime yang dipindai. Trivy tidak menjamin cakupan seluruh biner salinan, termasuk pustaka TimescaleDB. Pin lama masih dipakai untuk sumber ekstensi dan service CI. Tahap build, image pengujian, frontend, CI hosted dan produksi di luar verifikasi ini. Tahap P0 menyisakan 124 entri P1. [Remediasi P1 berikutnya](SEC11-P1-SCAN.md) menurunkan hasil pemindaian ketiga runtime menjadi nol P0 dan P1. Periksa juga paket sumber berkas salinan dan ulangi scan pada digest yang akan dirilis.
