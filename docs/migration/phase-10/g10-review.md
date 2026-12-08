> Review terbaru 5 Desember 2026: [G10 COMMITFIX dan diagnosis storage](g10-review-20261205.md). P95 commit sudah lulus; mixed masih gagal. G10 belum disahkan dan Fase11 ditahan.

> Review terbaru 4 Desember 2026: lihat [hasil run tujuh jam dan perbaikan COMMITFIX](g10-review-20261204.md). G10 belum lulus; bukti historis di bawah tetap dipertahankan.

# Review G10 — 1 Desember 2026

**Keputusan: G10 BELUM LULUS. Fase 11 belum dimulai.** Pengujian terakhir sudah berakhir dan fixture telah dibersihkan. Masih ada syarat wajib yang gagal serta penerimaan produksi yang belum dilakukan.

Dasar keputusan adalah gerbang pada [implementation-plan.md](../implementation-plan.md): seluruh tes wajib lulus, tidak ada P0/P1 terbuka untuk lingkup rilis, selisih dijelaskan, resource sesuai anggaran dan rollback dapat dijalankan operator. [Keputusan terstruktur](evidence/g10-review.json) mengikat hasil dan checksum bukti utama.

## Pembaruan setelah review

Perbaikan agent dan diagnostik serta regresi kandidat1Desember2026 sudah dikerjakan. Regresi terbaru105tes normal+30PostgreSQL lulus. [Handoff dev server](devserver-handoff.md) merinci pekerjaan yang selesai dan bukti panjang/operasional yang masih wajib. Bukti pilot gagal di bawah tetap historis; tidak diubah menjadi PASS. Pernyataan98tes/82checksum pada tabel berikut mengacu kandidat historis, bukan source terbaru.

## Hasil yang lulus secara lokal

| Pengujian | Hasil |
|---|---|
| Source final | Fmt/clippy lulus; 98 tes Rust normal dan 30 PostgreSQL lulus; checksum 82 file masih cocok saat review |
| Frontend dan kontrak | 14 tes frontend; 69 operasi, 96 kasus role, 13 request negatif, 5 kelompok persistence dan 16 kelompok nested; 10 workflow browser, pembacaan state alert serta 6 workflow UI03 lulus |
| Aksesibilitas terukur | 26 audit axe tanpa violation; tanpa JavaScript error. Batas manual/incomplete tetap berlaku |
| Backup terpilih | 570.670 baris histori dan rekonsiliasi 14 tabel lulus; pembacaan SQL COPY asli mengonfirmasi jumlah metadata/histori secara independen |
| Restore setelah write | 570.671 baris dipertahankan; raw/hourly/daily, 35 tabel, schema, sequence dan audit lulus |
| Replay/rollback lokal | Isolasi pending/sent dan sumber lama lulus; pemulihan Python/PostgreSQL/proxy lokal lulus. Tidak membuktikan rollback produksi atau delta balik Rust ke Python |
| Storage dan fault terfokus | Delapan pemeriksaan storage, perlindungan checkpoint, deadline commit/pool/ack terlambat dan batas socket Linux lulus |
| Normal 60 menit | 3.001/3.001 pemeriksaan selesai, 0 gagal; 8.979 pembacaan API tanpa error; p95 205,358 ms dan p99 410,117 ms; maksimum freshness 1,973 detik |

Normal berlangsung 30 November 2026 pukul 05:48:28–06:48:29 WIB pada 50 domain/60 detik, lima pembaca API, dan seed 2.160.000 baris. CPU normal rata-rata 7,45% dari anggaran empat core. Nilai ini berasal dari container Linux AMD64 melalui emulasi pada host ARM64, bukan server Ubuntu target.

## Penghambat kelulusan

### 1. Soak mixed tidak memenuhi kontinuitas

Run `appmon-phase10-pilot-1795992359` menghasilkan [FAIL_LOCAL_PILOT](evidence/pilot-results.json). Timer aktif mencapai 21.600 detik, tetapi tersebar dalam sekitar 14 jam 39 menit kalender karena **10 jeda waktu host/VM**. Mixed berlangsung 30 November 06:48:29–21:27:47 WIB. Ini tidak memenuhi penerimaan enam jam mixed yang kontinu.

Terdapat 245 pembacaan API gagal: 118 HTTP503 dan 127 kegagalan transport yang dicatat sebagai status0. [Audit workload](evidence/pilot-workload-audit.json) menempatkan **134 di luar jendela gangguan terencana**. Korelasi dengan jeda host tidak mengubahnya menjadi error yang dibolehkan. Penyebab rinci perlu dipisahkan melalui lingkungan stabil dan diagnosis yang sesuai; tidak semua kegagalan boleh dinyatakan semata-mata akibat sleep.

### 2. Penerimaan 50 agent gagal

[Controller agent](evidence/agent50-results.json) berakhir `FAILED_LOCAL_AGENT50` dengan alasan `agent health remains degraded`. Sampel terakhir milik run ini menunjukkan 50 proses hidup, pending spool0 dan 3.600 putaran perubahan; **lima agent** masih memiliki `scan_unknown` (node20,29,31,43,49). Artinya hasil scan tertentu belum dapat dipastikan, walaupun antrean pengiriman kosong.

Assertion kesehatan gagal sebelum verifikasi akhir hash seluruh500file dan jumlah event dijalankan. Karena itu kedua verifikasi tersebut belum dibuktikan, bukan dinyatakan memiliki hash yang berbeda. Data terakhir difilter berdasarkan `domain_pilot_run`; file timeseries juga memuat run terdahulu yang tidak boleh tercampur dalam penilaian.

Review terbatas pada `agent/src/runtime.rs::scan_one` menemukan penambahan flag `scan_unknown` tanpa jalur penghapusan flag tersebut. Ini menunjukkan kebutuhan pengujian pemulihan per file. Penyebab awal unknown dan apakah seluruh kondisi sudah pulih belum dibuktikan oleh agregat yang tersimpan; diperlukan reproduksi terfokus dan pengujian ulang yang mempertahankan detail diagnostik aman.

### 3. Penerimaan produksi masih terbuka

Pengguna mengonfirmasi server Ubuntu target belum tersedia. Arsitektur/hardware aktual, ruang/IO volume database, inventory allowlist internal, proxy/TLS produksi dan pemulihan key oleh operator belum diverifikasi. Anggaran keputusan pengguna adalah18jam mencoba perpindahan dan6jam cadangan pemulihan dalam downtime24jam; ini keputusan rencana, bukan hasil ukur RTO server target. Lihat [prasyarat produksi](production-acceptance.md).

## Koreksi interpretasi hasil

- Dari17.578 job monitoring mixed:17.508 completed,2 failed (`CHECK_CANCELLED`) dan68 cancelled (`COALESCED`, belum pernah di-claim). Seluruh job yang diekspor terminal; tidak ada68job pending yang hilang. Predicate awal `mixed_terminal` hanya menjumlah completed+failed sehingga terlalu sempit. Koreksi interpretasi ini tidak menghapus kegagalan kontinuitas/API/agent.
- Dua `CHECK_CANCELLED` terjadi di luar jendela SIGKILL/stopDB terencana; penyebabnya belum ditetapkan sebagai bug aplikasi atau gangguan host saja.
- `PASS_SAMPLED_METRICS` hanya meluluskan pemeriksaan metrik tertentu, terutama profil normal. `COMPLETE_PROFILE_REVIEW` atau `READY_FOR_HUMAN_REVIEW` menyatakan analisis selesai, bukan kelulusan G10. Hasil utama pilot dan agent tetap FAIL.
- Whole-window pilot memakai image final `0632f5a7…` dengan tools produksi `63320f6f…`; frontend terverifikasi `1be3c1c2…`. Restart proses yang direncanakan bukan pergantian image. CA fixture hanya berada pada binary `cfg(test)`.

## Keputusan lanjut

G10-P1-SOAK, G10-P1-AGENTS dan G10-P1-OPS tetap terbuka. Reproduksi/perbaikan `scan_unknown`, diagnostik pembatalan, dan smoke50agent/500hash kini lulus lokal. Paket offline final lulus roundtrip ekstraksi/checksum/load. Berikutnya adalah pengulangan profil penuh pada dev server dengan kontinuitas terjaga; error lama tidak diberi penyebab atau kelulusan baru tanpa bukti. Bukti native/operasional diselesaikan ketika server tersedia. Jangan mengulang uji panjang tanpa menangani sumber jeda lingkungan terlebih dahulu.

Cleanup milik run ini lulus [verifikasi independen](evidence/pilot-cleanup-independent-results.json): tidak ada container/network/volume milik run yang tersisa, state credential sudah dihapus dan pemeriksaan Docker tidak menghasilkan error. Cleanup agent juga lulus. Backup asli dan source Python tidak diubah; produksi dan Telegram nyata tidak diakses.

**Fase 11 ditahan.** Setelah syarat G10 benar-benar terpenuhi, hasilnya harus dilaporkan kembali dan konfirmasi pengguna diperoleh sebelum cutover.
