# Penyelesaian lokal dan handoff G10 — 1 Desember 2026

**G10 belum disahkan; Fase 11 belum dimulai.** Pengguna mengarahkan pengujian berdurasi panjang ke dev server. Chat dan koneksi SSH tidak perlu terus aktif; supervisor server menjalankan profil dan menghasilkan arsip untuk review.

## Tujuan durasi enam jam

Profil normal 60 menit mengukur kondisi steady-state. Profil mixed 6 jam menguji akumulasi antrean, kebocoran memory/koneksi, ketahanan spool dan pemulihan setelah gangguan terencana. Timer yang selesai saja tidak cukup: kontinuitas waktu, error di luar fault, terminal job, hash500 file dan resource harus memenuhi kriteria. Batas ini tidak dilonggarkan oleh mode smoke.

## Perbaikan yang diuji lokal

- Status `scan_unknown` kini dilacak perfile, dibatasi anggaran file dan diagregasi dengan alasan statis yang aman. Scan sukses/penghapusan terkonfirmasi menyelesaikan file terkait; file lain yang masih unknown tetap terdeteksi. Overflow tetap fail-closed sampai rekonsiliasi lengkap.
- Baseline menyimpan status ketidakpastian, termasuk pemuatan ulang; perubahan kelengkapan analyzer menerbitkan perubahan meskipun hash sama. Tidak ada event unknown yang dipaksa menjadi clean.
- Watch root yang tidak tersedia menghasilkan unreadable, bukan bukti penghapusan. Dua reproduksi awal gagal sesuai prediksi sebelum koreksi; bukti merah tetap disimpan.
- Pembatalan monitoring mempertahankan fencing/fail-closed, ditambah kode alasan statis untuk membedakan storage, lease dan lifecycle. Ini menyediakan bukti berikutnya; tidak menetapkan penyebab134 error lama yang tidak memiliki detail cukup.
- Collector agent tetap mencoba seluruh500 hash dan jumlah event ketika pemeriksaan health gagal. Pembatalan `COALESCED` hanya diterima sebagai terminal bila job belum pernah di-claim/start. Jeda host tidak menjadi jendela fault yang dibolehkan.
- Cleanup tes sequence memakai FORCE hanya pada database fixture acak milik tes setelah pool ditutup. Pemeriksaan sequence tidak dihapus.

Bukti baru di [candidate-2026-12-01](evidence/candidate-2026-12-01/final-regression-results.json): fmt/clippy lulus,105 tes normal dan30 tes PostgreSQL lulus;82 file source stabil. [Cleanup fixture](evidence/candidate-2026-12-01/final-regression-cleanup.json) lulus. Reproduksi [scan recovery](evidence/scan-recovery-red.log) dan [root unavailable](evidence/scan-root-red.log) tetap disimpan bersama [hasil hijau](evidence/scan-recovery-green.log). Seluruh28 tes agent native dan29 tes agent Linux AMD64 lulus. Fixture HTTP tes menangani EINTR dan header terfragmentasi setelah reproduksi gagal pada emulasi; ini tidak mengubah transport produksi.

## Matriks pekerjaan Fase10

| Kriteria implementation-plan | Bukti/status |
|---|---|
| Import salinan, count/ID/sequence/FK/latest/report | Rehearsal backup terpilih dan verifikasi SQL asli lokal lulus; lihat import-rehearsal.md |
| Delta source Python | Baseline/delta dan keputusan parity tercatat di source-delta.md dan parity-release-ledger.md; source lama tidak dimodifikasi |
| Regresi role/contract/browser | Bukti lokal lintas role, kontrak dan browser tersedia; kode backend/agent terbaru mendapat regresi lengkap105+30 |
| Load/soak/fault dan50 agent | Harness serta pemeriksaan diperbaiki; hasil durasi penuh pada dev server masih WAJIB. Hasil lama tetap gagal |
| CPU/RSS/connection/API/lag/queue/commit/outbox/spool | Pengumpul metrik dan evaluator tersedia; budget wajib dievaluasi dari run dev server baru |
| Shadow scheduler/sender off | Replay/isolation lokal lulus; tidak ada pengiriman Telegram nyata atau shadow target produksi |
| Restore/rollback | Drill fixture lokal lulus; keputusan pengguna18+6 jam tercatat; drill key dan bukti operator native masih diperlukan |
| Runbook deploy/incident/schema/credential/backup | Dokumen tersedia; prasyarat lingkungan nyata tercatat di production-acceptance.md dan checklist handoff |
| Tidak ada P0/P1, resource sesuai budget | Belum dapat disahkan sampai uji penuh dan prasyarat operasi mempunyai bukti |

## Cara menyerahkan hasil

Ikuti [petunjuk paket](devserver-validation/README.md) untuk load image offline, launch melalui systemd user+linger, status dan collect. Gunakan run directory baru; jangan memakai database/token produksi. Default profil penuh adalah120 detik warmup,60 menit normal,6 jam mixed serta drain. Worker tidak meneruskan run terputus menjadi PASS.

Serahkan `evidence.tar.gz` beserta SHA256 dan identitas run/image/source yang dicetak collect. Jangan menyerahkan folder `private/`. Reviewer menggunakan [verifier offline](devserver-validation/offline-review.md), memeriksa metrik mentah dan [checklist operator](devserver-validation/ops-checklist.md). Tidak perlu endpoint publik baru.

Mode singkat hanya menguji orkestrasi dan bertanda `SMOKE_NOT_G10`. Bahkan arsip yang valid secara checksum tidak otomatis meluluskan profil, keaslian host maupun izin cutover. Hasil penuh akan direview kembali sebelum meminta konfirmasi melanjutkan Fase 11.

## Hasil validasi paket final

- Regresi source final:105 tes Rust normal,30 PostgreSQL;28 tes agent native dan29 tes agent Linux AMD64. Seluruh 58 tes tooling portable lulus.
- Smoke final menjalankan 50 agent:500 hash expected/actual cocok, seluruh agent hidup/initial-complete, pending spool 0, health pulih, dan jumlah event minimum terpenuhi. Mode tetap `SMOKE_NOT_G10`.
- Izin fixture diperiksa pada volume Linux nyata dengan direktori 0700 milik UID 1000: user 65532 ditolak, fixture user 0 dapat membaca/menulis. Backend/agent produksi tetap UID 65532. Volume probe dibersihkan.
- Review offline dengan seluruh pin tepercaya menerima identitas source/image/run dan checksum arsip; hasil `PENDING`, tanpa kegagalan integritas. Durasi penuh serta host/operator belum dibuktikan.

Mulai dari [petunjuk yang siap disalin ke dev server](devserver-validation/JALANKAN-DI-DEVSERVER.md). [Ringkasan smoke](evidence/candidate-2026-12-01/portable-smoke-final-results.json) dan [review offline](devserver-validation/verifier-final-smoke-integration.json) menyimpan batas bukti secara eksplisit. Arsip hasil smoke tersimpan di artifacts/devserver-validation, terpisah dari paket image untuk server.

Paket final image (935.623.356 byte) telah lulus ekstraksi, seluruh 21 file inventory, koreksi UID fixture dan docker load lokal. Lihat [hasil roundtrip](evidence/candidate-2026-12-01/handoff-final-results.json). Paket final disimpan lokal di `artifacts/devserver-validation/appmon-g10-devserver-handoff-final-20261201.tar.gz`, bukan dalam checkout Git. [Checksum paket](devserver-validation/appmon-g10-devserver-handoff-final-20261201.tar.gz.sha256) tetap dilacak bersama petunjuk operator; lihat [kebijakan artefak](devserver-validation/README.md#penyimpanan-artefak). Cleanup independen memastikan tidak ada container/network/volume milik lima run smoke yang tersisa. G10 tetap menunggu profil penuh dan penerimaan host/operator.
