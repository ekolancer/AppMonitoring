# Review Ubuntu sesudah SMOKEFIX — 8 Desember 2026

Fase 10 tetap aktif. G10 belum disahkan. Fase 11 belum dimulai.

Arsip diagnostik tervalidasi SHA-256 `794f2d1c6c927df9ce4dbdb9e7803cc7c385f9b441aad5e1fe1a12aee39cd03e`.

Update sukses: backend `41b1b5e0…`, frontend `9c195e4e…`; readiness ready, database healthy. Backup sebelum update 17.459.932 byte berhasil dibuat. Database/kunci tidak diimpor ulang, network policy tidak diubah.

| Bukti | Sebelum, 22.22 WIB | Sesudah satu interval, 22.32 WIB |
|---|---|---|
| Domain / eligible / schedules | 60 / 60 / 60 | 60 / 60 / 60 |
| Histori terbaru | 22.19.33 WIB | 22.29.33 WIB |
| Observasi dalam 15 menit | 3 | 3 |
| Completed dalam jendela 24 jam | 289 | 289 |
| TARGET_NOT_ALLOWED dalam jendela 24 jam | 16.993 | 16.992 |

Angka job menggunakan jendela 24 jam bergeser, bukan penghitung delta update. Histori terbaru yang maju membuktikan worker menghasilkan observasi baru; tidak membuktikan hasil online atau seluruh domain berhasil diperiksa.

DNS berhasil untuk 59/60 host, semuanya menghasilkan kandidat IP RFC1918 spesifik. Ada 57 IP berbeda. pdsi.bnpb.go.id tidak ter-resolve. Query diagnostik tidak menemukan row network_policy eksplisit; kebijakan efektif masih perlu dicocokkan pada UI konfigurasi. Banyak penolakan TARGET_NOT_ALLOWED konsisten dengan private target yang belum di-allowlist.

Kandidat allowlist disiapkan sebagai JSON terpisah: 59 host persis, CIDR /32 atau /128, hanya HTTPS port443. Belum diterapkan. Operator perlu memastikan pemetaan IP memang target yang dimaksud sebelum perubahan akses. Tidak mencakup seluruh private network; redirect/HTTP memerlukan pemeriksaan terpisah.

Pengujian browser Ubuntu belum dapat dilanjutkan dalam review ini: localhost:3223 menolak koneksi ketika diperiksa kembali; curl readiness HTTP000, dan sesi browser sebelumnya kedaluwarsa. Bukti kesiapan dari arsip berlaku pada waktu pengumpulan, bukan bukti tunnel lokal masih hidup.

Berikutnya: pulihkan tunnel, akses sesi UI, verifikasi kebijakan efektif, terapkan hanya izin target yang telah disetujui, cek manual dan penjadwalan hingga timestamp baru serta hasilnya terlihat. Lanjutkan matriks smoke test seluruh modul; jangan nyatakan navigasi/read sebagai kelulusan seluruh aksi fitur.
