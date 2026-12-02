# Pemeriksaan dependency untuk scope rilis Fase 10

Tanggal 2026-11-29. npm audit pada lockfile frontend melaporkan0 vulnerability. Pencocokan463versi crate registry terhadap OSV menemukan6advisory; pencocokan nama/versi bukan bukti jalur exploitable. JSON mentah dan detail advisory tersimpan pada evidence/cargo-advisories.json dan cargo-advisory-details.json.

| Advisory | Penilaian source scope rilis |
|---|---|
| [RUSTSEC-2025-0141](https://rustsec.org/advisories/RUSTSEC-2025-0141.html) bincode | Informasional unmaintained, dipakai transitif YARA-X. Agent tidak memuat serialized Rules dari jaringan atau disk tak tepercaya; rule dikompilasi dari manifest tervalidasi. Risiko pemeliharaan P2, bukan bukti vulnerability yang telah dieksploitasi. |
| [RUSTSEC-2026-0543](https://rustsec.org/advisories/RUSTSEC-2026-0543.html) chrono | Informasional unmaintained; seluruh versi terdampak, tidak ada patched version dalam advisory. P2 untuk strategi penggantian dependency; parsing/timezone dibatasi dan memiliki tes kasus batas. |
| [RUSTSEC-2026-0555](https://rustsec.org/advisories/RUSTSEC-2026-0555.html) chrono-tz | Informasional unmaintained; tidak ditutup dengan menaikkan versi yang tidak memperbaiki status. P2 pemeliharaan. |
| [RUSTSEC-2026-0387](https://rustsec.org/advisories/RUSTSEC-2026-0387.html) crypto-bigint | Jalur dependency aktif berasal dari elliptic-curve/p256/p384 dalam jsonwebtoken. Auth aplikasi hanya menerbitkan/memverifikasi HS256 dan menolak algoritme lain sebelum decode; tidak ada operasi private-key EC/RSA atau material private integer ini pada scope aplikasi. Tidak ada dampak timing secret-integer yang dibuktikan pada jalur rilis saat ini. Menambah algoritme JWT memerlukan review ulang. |
| [RUSTSEC-2023-0071](https://rustsec.org/advisories/RUSTSEC-2023-0071.html) rsa | Advisory private RSA decryption timing. Backend tidak memiliki RSA decryption/signing atau RSA JWT mode yang dapat dipilih pengguna; HS256 dipaksa di server. Jalur yang terdampak tidak reachable dalam scope konfigurasi ini. |
| [RUSTSEC-2026-0459](https://rustsec.org/advisories/RUSTSEC-2026-0459.html) libsqlite3-sys | Package hadir pada lockfile, tetapi cargo tree --edges normal -i libsqlite3-sys tidak menemukan dependency aktif untuk build saat ini. Aplikasi memakai PostgreSQL, tidak membuka SQLite dari pengguna. Periksa ulang bila feature SQLx/SQLite berubah. |

Ini review terfokus, bukan audit keamanan menyeluruh dan bukan klaim bebas vulnerability. P0/P1 ditentukan dari jalur aplikasi yang dapat dijangkau dan dampaknya; risiko pemeliharaan P2 tetap dicatat. Advisory dapat berubah setelah tanggal ini, sehingga pemeriksaan harus diulang sebelum build rilis/cutover baru. Artifact memakai metadata crate publik dan tidak mengirim source, credential atau data backup ke layanan advisory.

## Runtime image

Inventaris actualbackend mencatat PostgreSQL16.16, glibc2.36-9+deb12u14, OpenSSL3.0.22-1~deb12u2 dan YARA4.2.3-4. Backend memakai `yarac` untuk compile source rule, tidak memuat binary `.yrc` dari pengguna. AdvisoryYARA [CVE-2026-88341](https://security-tracker.debian.org/tracker/CVE-2026-88341) berkaitan dengan pemuatan compiledrules; jalur tersebut tidak digunakan. Ini tidak mengklaim seluruhOSpackage bebasadvisory.

Runtime frontend lama Nginx1.27.5/Alpine3.21.3 diperbarui ke stableNginx1.30.8 dengan digestimmutable dari registryofficial. [Advisory upstream](https://nginx.org/en/security_advisories.html) dan [stable release](https://nginx.org/en/download.html) dipakai sebagai dasar pin, bukan tagfloating. Konfigurasi tetap nonroot/read-only dan proxy8080. Metadata OCI tersimpan pada evidence/nginx-runtime-descriptor.json; baseimageindex8eb04fe3b385090e9aa02961f77398ad09b6bf33ab07f6669a5bb7acce22c0d3.

Build/runtime AMD64 sudah diverifikasi pada sidecar terbatas0,25CPU/128MiB, user101, filesystemreadonly, capdropALL dan no-new-privileges. Binary aktual melaporkanNginx1.30.8, Alpine3.24.4 dan OpenSSL3.5.9. Imagebuilt sama dengan image yang diamati berjalan; inventorypackage dan configureflags disimpan dalam [runtime metadata](evidence/nginx-amd64-runtime-metadata.json). Ini bukan audit menyeluruh seluruhOSpackage.

[Proof final](evidence/nginx-amd64-results.json): proxyhealth/stats authenticated200, anonymoushealth401, securityheaders/requestID/cachepolicy sesuai,6workflowUI dan14auditaxe dengan0violation/0JavaScripterror. Build dimulai hanya setelah fase normal60menit selesai; semua aktivitas build/UI dicatat pada pilot-events sebagai beban eksternal fase mixed. Satu temporaryreader dan sidecar dibersihkan tanpa menghentikan atau mengubah domain/scheduler/settings pilot.

Runtime-only build awal mempunyai seluruhstaticassets identik dengan image ARM64 sebelumnya. Pengujian tambahan menemukan Secured badge gagal kontras1,74 pada snapshot50hasilnormal; perbaikan terbatas foregroundstatus serta format angka membuat bundle final sengaja berbeda. [Ledger perubahan](evidence/nginx-amd64-color-fix.json) dan [assets comparison](evidence/nginx-amd64-assets.json) menjelaskan selisihnya, bukan menyebut bundle final identik. Cabang Secured kemudian lulus6,994:1 dari warna browser aktual. Replay historicalnormal hanya mengubah response pada browser test, bukan data/API live.

Percobaan awal sidecar tidak mendapat hostport karena hanya bergabung dengan jaringan pilot internal. Nginxconfig/listener/upstream internal sebenarnya lulus; runner kemudian memakai bridge untuk loopbackport dan juga bergabung dengan internalnetwork, sama seperti backend pilot. Diagnosis dan kegagalan awal dipertahankan; tidak ada pelonggaran user/readonly/resourcecap untuk meluluskan runtime.


## Final bundle verification after stale copy correction

Final AMD64 frontend `23394eb0883dfa73967ca116fea50abeab8d308bf568bd670007c741ed27b0c4` replaces two obsolete phase references in Dashboard/Incidents with the actual SLA & time-series menu. Backend remains `67476f0fbda734d5c41af135b11ee586c51df0b12b2550e64a6ce5b5c927a44f`. [Final image/source proof](evidence/browser-final-image-proof.json) confirms running equals built. [Ten workflow regression](evidence/browser-final-amd64-results.json) passes all10,11axe audits0violations and0JavaScript errors; [UI03 repeat](evidence/ui-03-final-amd64-results.json) passes6workflows/14axe audits0violations. Earlier proof remains archived. [Cleanup](evidence/browser-final-cleanup.json) confirms owned containers/volumes/private state removed; pilot resources untouched. Browser checks use an isolated disposable database. External build/browser activity is recorded in pilot-events.


## Verifikasi bundle rilis final 30 November 2026

Bukti terbaru adalah backend63320/frontend1be3 pada [canonical runtime result](evidence/final-runtime-regression-results.json), menggantikan proof63320 yang masih gagal pada harness gabungan serta proof frontend23394/3417 yang historis. Sepuluh workflow browser plus pembacaan aktual envelope alert, enam workflow UI03 dan26audit axe lulus0violation/0JavaScripterror. UI03 akhir memakai fixture terpisah pada image sama setelah kombinasi awal menyentuh login-rate guard yang sah; seluruh attempt dan kedua cleanup dipertahankan, bukan dihapus agar terlihat lulus. Adapter API alert adalah satu-satunya perubahan bundle frontend setelah23394; layout/theme tetap sama. [Contract review](contract-review.md) menjelaskan69field contracts, perbaikan kompatibilitas dan batas bukti lokal.
