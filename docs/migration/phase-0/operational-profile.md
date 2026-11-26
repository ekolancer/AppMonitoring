# Profil Operasional — Fase 0

> **Document Type:** Requirements Baseline
> **Status:** Input pengguna tercatat; detail kapasitas dan data belum final
> **Owner:** Pengembang dan operator NetWatch
> **Last Updated:** 2026-11-26
> **Related Documents:** [Indeks](README.md), [Rencana](../implementation-plan.md), [Agent](agent-baseline.md)

## Input pengguna

| Parameter | Nilai | Jenis bukti |
|---|---|---|
| Repository agent | `git@github.com:ekolancer/NetWatch-Agent.git` | Diberikan pengguna; salinan source diperiksa |
| Domain | 50 | Diberikan pengguna; belum dibandingkan isi DB |
| Interval monitoring | 1 menit / 60 detik | Diberikan pengguna; ada opsi 1m dalam source |
| CPU target | 2 vCPU | Diberikan pengguna; belum benchmark |
| RAM target | 4 GB | Diberikan pengguna; belum ukur RSS |
| Storage target | 100 GB | Diberikan pengguna; kapasitas kosong dan jenis disk belum diketahui |
| Downtime migrasi | Maksimal 1 hari / 24 jam | Diberikan pengguna; planned maintenance diperbolehkan |
| RPO (Recovery Point Objective) | TBD | Batas kehilangan data belum dijawab |
| Source agent | Commit `f5fb569` pada salinan pemeriksaan | Source-static; hash lengkap di agent-baseline/manifest |

Tanggal cutover, OS/arsitektur server, target internal/allowlist, volume data historis, rate perubahan file agent, disk bebas, retensi aktual, jumlah agent, dan pemilik operasi belum ditentukan. Kredensial dan database aktif tidak diperlukan untuk inventory source ini.

## Konsekuensi perencanaan yang dihitung

Dengan asumsi semua 50 domain aktif terus dan setiap domain satu logical check per 60 detik:

- 72.000 logical check per hari; 2.160.000 per 30 hari; 6.480.000 per 90 hari.
- Rata-rata arrival rate 50/60 ≈ 0,833 logical check/detik. Ini aritmetika workload, bukan throughput terukur.
- HTTP/TLS pada source dipanggil bersamaan; redirect, retry, security scan dan agent menambah pekerjaan di luar logical check.
- Default scheduler source menghitung `clamp(50 // 3, 5, 50) = 16` worker. Nilai ini adalah baseline existing, belum rekomendasi tuning untuk 2 vCPU.
- Kapasitas 100 GB tidak cukup untuk menetapkan retensi tanpa ukuran record, index, CAGG, WAL, backup dan free-space reserve. Fase 1 perlu anggaran storage dan test dataset representatif.
- Jendela 24 jam memungkinkan stop-writer → snapshot → import → validasi → cutover terencana. Lama import/restore dan rollback tetap harus diukur; maksimum tersebut bukan target untuk menghabiskan 24 jam.

## Keputusan tertunda sebelum gerbang berikutnya

| ID | Keputusan | Batas keputusan |
|---|---|---|
| OP-01 | Kebijakan kehilangan data; usulan tidak kehilangan record yang sudah committed | Sebelum rehearsal/cutover, belum persetujuan RPO=0 |
| OP-02 | Target IP internal dan CIDR allowlist | Sebelum koneksi ke target nyata |
| OP-03 | OS/arsitektur, jumlah agent, watch dirs dan churn file | Sebelum packaging dan capacity agent |
| OP-04 | Dataset historis, retention dan storage bebas | Sebelum ukuran import dan storage budget dibekukan |
| OP-05 | CPU/RAM/API latency/scheduler lag budget | Fase 1, dibuktikan fase load test |
| OP-06 | Alokasi waktu maintenance, cutover decision owner dan rollback window | Sebelum rehearsal produksi |
