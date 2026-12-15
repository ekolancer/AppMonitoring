# Review penutupan G10 — 15 Desember 2026

**Kesimpulan teknis: G10 dapat ditutup untuk scope internal sementara yang disepakati.** Ini rekomendasi review, bukan mengarang konfirmasi pemilik atau izin Fase 11. Profil penuh 12 Desember dan drill operasional 15 Desember tetap bukti utama; bukti mentah tidak diubah. Batas scope pada checklist konsolidasi (50 proses satu host, pemulihan key satu server, HTTP internal, detection-only dan rollback Rust/fix-forward) tetap berlaku.

## Dua siklus scheduler pascadeploy

Job source_kind=scheduled app.bnpb.go.id pertama selesai 12:17:28.534 WIB (job 34b4eb30-390b-4c6b-bb7a-0ea2a3a174e4), berikutnya 12:22:28.906 WIB (job d7c7ef26-c1e5-4536-9abe-7b3c5e0c5cbb). Keduanya completed, HTTP 200, history terhubung melalui job_id. Sampel ketiga 12:27:28 juga completed/200. Manual check 12:15:25 dikecualikan dari hitungan dua siklus. Pada 16:11 WIB ada 2853 scheduled completed dan 1 manual completed sesudah deploy, tanpa status failed/cancelled/pending pada snapshot tersebut.

## Diagnosis dan mitigasi 503

Log 12:14:18 WIB membuktikan satu storage timeout SQLSTATE 57014 pada request awal latest (5096 ms); bukan bukti pool exhaustion atau backup. Hingga snapshot sebelum perbaikan terdapat 2249 respons200 dan satu503 tersebut; tidak berulang sepanjang sekitar empat jam. 400 berasal parameter uji Timeline lama; 401/404 tidak disamakan dengan503.

EXPLAIN ANALYZE query latest menunjukkan lateral fallback history tetap dieksekusi untuk 61 domain, walau 59 hasil kemudian dibuang join filter karena latest row sudah tersedia. Filter result_json IS NULL pada indeks umum domain/waktu memeriksa banyak history baru sebelum menemukan row legacy. Plan warm sebelum perbaikan: 129294 shared-hit blocks, 202.486 ms execution +88.872 ms planning. Ini bukti kerja berlebih, bukan rekonstruksi pasti kondisi I/O/lock pada detik timeout awal.

Indeks parsial history_legacy_latest(domain,checked_at DESC,id DESC) WHERE result_json IS NULL diterapkan hanya DB appmon-dev dalam 2.20s, valid=true. Lock timeout DDL1s, budget DDL120s; timeout aplikasi5s tidak diubah. Tidak mengubah row, key, SQLx schema/checksum atau binary kandidat. Script reproducible: deploy/dev/g10-legacy-latest-index.sql. Index opsional untuk rollback image; restore backup praindeks perlu menerapkan ulang script ini. Tidak dijadikan migration lama yang checksum-nya diubah.

Plan pertama setelah indeks menyentuh1327 hit+128 read blocks (sekitar99% lebih sedikit total blok), execution433.456ms+planning96.438ms. Waktu plan pertama tidak diklaim lebih cepat: terdapat disk read/index baru; sesudahnya HTTP latest pertama133.06ms, 20 pengulangan9.71–86.35ms, semua200. Smoke keseluruhan32/32 PASS termasuk History/Timeline/SLA/PDF. Bukti tidak menjamin tidak akan ada503 akibat gangguan DB di masa depan dan tidak mengklaim simulasi cold-cache disk penuh; cache host tidak di-flush dan layanan produksi tidak direstart.

## Integritas, scope dan keputusan

runtime.env byte-match backup; tidak memutar key atau mengubah credential. Tidak ada reimport/reset data, sender nyata tidak dipaksa aktif. NetWatch frontend ae05d7cd5e4a/backend3c8cc977fafc/DB53cecaec2e52 tetap berjalan sekitar lima bulan, tidak direcreate atau dikonfigurasi ulang. Konfigurasi/domain DEV kini dapat berubah oleh pemakaian pengguna sesudah deployment; laporan awal60domain tidak dipaksakan menjadi keadaan terbaru61domain.

Bukti mentah ada di scheduler-closure.json dan smoke-after-index.json. Tidak perlu mengulang soak tujuh jam hanya karena penambahan indeks baca legacy ini; binary, commit transaction, durability dan batas G10 tidak berubah. Regresi terarah dengan dataset DEV aktual dilakukan. Tidak ada P0/P1 baru yang teramati dalam pemeriksaan ini. Catatan P2 dan batas bukti release di checklist tetap transparan.

**Rekomendasi: tutup G10 untuk internal sementara; Fase 11 tetap menunggu konfirmasi pengguna terpisah dan belum dijalankan.**
