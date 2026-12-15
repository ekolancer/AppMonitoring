# Pemeriksaan langsung Ubuntu — 9 Desember 2026

SSH key BNPB berhasil. Image backend/frontend sesuai paket BNPB. Frontend mendengarkan loopback server 3223; tunnel lokal 18080 diperbaiki dari tujuan lama 8080. Tidak ada perubahan aplikasi/server selama pemeriksaan ini.

## History dan Timeline

Lulus untuk app.bnpb.go.id: History 30 terbaru/9692 total memuat 19 observasi baru 09:15–10:42 WIB. Timeline menampilkan sampel yang sama secara kronologis, dengan penjelasan bahwa gap tidak membuktikan uptime. Data Juni tetap terlihat setelah data Desember. HTTP 200 melalui fallback, TLS gagal; sertifikat ditampilkan expired 19 Juni 2026, -173 hari. Ini bukti masalah sertifikat target; validasi tidak dinonaktifkan.

## SLA dan time-series

SLA Desember 2026 menampilkan 60 domain. Target app: uptime sampel 100%, availability waktu 100%, coverage sekitar 0,75%, downtime 0, MTTR/MTBF unknown. Label source completeness tidak berarti coverage waktu penuh. Raw 09:00 mempunyai 10 sampel dan 10:00 mempunyai 9; seluruhnya up. Hourly cocok dengan raw dan berlabel parsial karena refresh. Angka diambil pada snapshot sekitar 10:47 WIB, bukan klaim sepanjang bulan.

## PDF

monitor.pdf: 5 halaman, 100 observasi terbaru, 19 observasi baru di halaman pertama; HTTP200, TLS down dan sisa hari negatif sesuai UI. Header, footer, pagination dan tabel seluruh 5 halaman dirender serta diperiksa tanpa clipping tabel.

sla.pdf: 1 halaman, domain benar, bulan Desember/Asia-Jakarta, 19 sampel, coverage 0,75%, uptime dan availability 100%, MTTR/MTBF unknown. Dirender dan diperiksa. Teks penjelasan header terbungkus di tengah kata (quality flags), tetap terbaca; bukan kehilangan nilai.

## Keputusan

Kriteria History/Timeline/SLA raw-hourly/PDF sampel baru Ubuntu lulus pada satu domain private ini. Tidak ditemukan kegagalan fungsi pada alur tersebut. Bukti scheduler.json dikumpulkan langsung melalui SSH: 15 slot selesai/online setelah baseline. G10 keseluruhan belum lulus: mixed soak kandidat baru, penerimaan agent, rekonsiliasi data/key/outbox, serta drill operasional masih terbuka. Sertifikat target memerlukan pembaruan oleh pengelola target. Fase 11 ditahan.
