# Review akhir run G10 12 Desember

Ditinjau melalui SSH pada 15 Desember 2026, sekitar 08:54–08:57 WIB.

**Profil teknis lulus (`PASS_G10_PROFILE`), tetapi G10 keseluruhan belum disahkan.** Status runner `PENDING`, failure null, production_gate_passed false. Checklist operasional PENDING. Fase 11 tetap tidak diotorisasi. Tidak ada kegagalan teknis pada profil ini yang memerlukan perubahan kode atau pengulangan benchmark.

## Identitas dan waktu

- Run: `appmon-dev-iofix-full-20261212073001-ccb32a`.
- Lokasi server: `/home/pc/appmon-validation-runs/appmon-dev-iofix-full-20261212073001-ccb32a`.
- Mulai 12 Desember 14:30:01 WIB; selesai 21:35:24 WIB.
- Normal 14:33:00–15:33:00 WIB: 3.600,0002 detik.
- Mixed 15:33:00–21:33:00 WIB: 21.600,0005 detik.
- Source manifest: `f85e3aebc9b13b762e175035d1f3b997b073a5e9ba309d2aa1cab1e65fb72d94`.
- Profile SHA256: `4e8b88eca298f31b08d685277bba08016fd618bae52fe6e60fe02ac1f2470ac9`.
- Backend: `sha256:d6f389e30c7b236f410425eaa32736dffeb3bacdec9cec340ea63ee5149b0640`.
- Pilot backend: `sha256:5c25c8c616169995ba7c5b46c5c53ae066bfaf1adf071a87f8ad976e0fc29202`.
- Agent: `sha256:e7d3e9f97ec7c793806bbb89e6422f54ee2c525c7641b9612721ad5450af182e`.

Semua kriteria auditor lulus: normal, mixed, agent50, cleanup, auxiliary, resources, primary, identity. Daftar failures kosong. Seluruh **34/34** SHA256 pada analysis.evidence_files dihitung ulang langsung terhadap file server dan cocok. Bukti mentah tidak diubah atau disalin ke repo; angka di bawah berasal dari JSON publik dan agregasi counter I/O yang diperiksa langsung.

## Normal dan commit

2.999 job dijadwalkan dan selesai, nol gagal. 9.000 pembacaan API, nol non-200. API p95 153,311 ms dan p99 218,759 ms. Start lag p95 1,04834 detik, maksimum 1,739507 detik; freshness p95 1,147556 detik, maksimum 2,117108 detik.

Commit normal: 2.983 observasi histogram, rata-rata 77,536 ms, **p95 upper bucket 250 ms**, nol commit failure dan nol observasi di atas lima detik. Ini upper bucket histogram, bukan quantile eksak. Selisih observasi histogram terhadap jumlah job berasal dari resolusi polling pada batas fase; hasil job final digunakan untuk rekonsiliasi terminal.

CPU backend normal rata-rata 7,0682% dari budget host empat core, peak RSS 18.317.312 byte; seluruh pemeriksaan resource lulus. Batas p95 commit 250 ms tidak diubah.

## Mixed dan respons 503

17.683 scheduled job: 17.616 completed, nol failed, 67 cancellation COALESCED yang belum pernah diklaim. Semua memenuhi aturan terminal auditor. 53.990 API samples, 113 non-200 berupa 503 STORAGE_UNAVAILABLE. API p95 136,417 ms dan p99 243,469 ms.

Seluruh 113 error mempunyai classified_faults `db_stop_start`. Rentang error 16:33:04,769576–16:33:50,663493 WIB berada di dalam fault window DB 16:33:04,611685–16:33:52,456967 WIB. **Nol API error tak terklasifikasi**, nol task failure tak terklasifikasi. Ini tidak boleh diringkas sebagai “nol 503”. Fault backend SIGKILL juga direkam 16:03:11,058623–16:03:11,902464 WIB. Auxiliary admission, durable terminal, duplicate/orphan dan identity lulus menurut auditor.

Mixed commit: 17.727 observasi, rata-rata 65,435 ms, p95 upper bucket 250 ms, nol commit failure. Freshness maksimum 85,292 detik serta start lag maksimum 65,280 detik muncul dalam profil mixed yang mencakup fault dan target lambat; seluruh aturan mixed auditor lulus. Nilai ini tidak digunakan untuk mengklaim batas normal berlaku saat fault.

## Agent

50 proses agent nyata, masing-masing key/root/state terpisah, berjalan di satu container simulator pada host dev yang sama. Durasi workload **21.614,367 detik**, 3.602 churn rounds, minimum 3.622 event per agent. Seluruh 500 hash terakhir cocok. Spool pending final nol, health tidak degraded, collection lengkap, identity cocok, nol terminal failure. Peak pending agregat 846 saat profil; peak RSS per proses 20.008.960 byte. Semua pemeriksaan agent lulus, termasuk durasi, minimum event, churn dan budget memori. Ini bukan pengujian 50 mesin fisik terpisah.

## I/O dan backup

Agregasi pasangan counter `/proc/stat` yang sama fasenya, delapan counter CPU pertama, interval sekitar 15 detik:

| Fase | Interval | Iowait rata-rata | Maksimum |
| --- | ---: | ---: | ---: |
| Normal | 238 | 0,5679% | 4,8316% |
| Mixed | 1.437 | 3,1504% | 34,7752% |

Run sebelumnya mixed parsial rata-rata 15,4475%. Penurunan rata-rata konsisten dengan pengurangan publikasi health agent; kedua run berbeda durasi dan waktu sehingga perbandingan bukan eksperimen berpasangan terkontrol.

Puncak iowait terjadi sekitar 18:10:58 WIB, bukan saat fault DB 16:33. Dalam interval puncak, delta write: agent 4.018.176 byte/953 write IO, DB fixture 4.751.360 byte/208 IO, DB AppMon dev 2.363.392 byte/393 IO, DB NetWatch 425.984 byte/10 IO. Counter menunjukkan beberapa pemakai disk; tidak membuktikan satu penyebab tunggal bagi lonjakan. Lonjakan tetap dilaporkan, tanpa mengubah batas penerimaan. Tidak ada kegagalan profil yang menyertainya.

Preflight aktual pukul 14:30:00 WIB memverifikasi NetWatch backup disabled, tidak ada outstanding backup dev, serta next backup dev 13 Desember sekitar 14:01 WIB, di luar anggaran sampai 23:30 WIB. host-backup-check mencatat NO_VISIBLE_BACKUP. Run selesai tanpa HOST_BACKGROUND_BACKUP_DETECTED. Detektor berbasis nama proses yang terlihat, sehingga tidak membuktikan tidak adanya snapshot/storage job di luar observabilitas host.

## Cleanup dan batas penerimaan

Cleanup PASS: semua container, network, volume milik fixture serta credential state dihapus; remaining kosong. Pemeriksaan Docker ulang saat review tidak menemukan container berlabel run ini.

Host native Ubuntu 24.04 x86_64, empat CPU, RAM 8.277.651.456 byte, filesystem 105.355.948.032 byte. Free fraction minimum 34,8341%, mount data dan probe I/O fsync terverifikasi. Host-profile tetap PENDING karena template mensyaratkan disk produksi 200 GB. Dev 100 GB / produksi 200 GB sudah merupakan keputusan pengguna yang dicatat pada [review 5 Desember](../../../g10-review-20261205.md); hasil dev tidak mengesahkan kapasitas target produksi.

ops-observations.operator_input_present false dan ops-checklist PENDING. Bukti operasional yang masih terbuka mencakup pemulihan signing/configuration key dari penyimpanan terpisah, penerimaan target produksi/network/storage, serta prosedur freeze/satu writer-sender dan resume/rollback dengan owner serta waktu aktual. Drill restore dev yang sudah lulus tidak menggantikan pemulihan key dari penyimpanan terpisah. Jangan menandai checklist tersebut PASS berdasarkan profil performa.

**Keputusan:** profil teknis kandidat dapat diterima. G10 keseluruhan menunggu penutupan bukti/penerimaan operasional di atas. Tidak perlu mengulang profil karena hasil ini, dan tidak ada perubahan kode dibuat dalam review ini. Kandidat belum dipasang menggantikan deployment dev aktif. Tidak ada cutover, perubahan produksi, atau pekerjaan Fase 11 dilakukan.
