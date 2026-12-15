# Deployment G10 ke appmon-dev — 15 Desember 2026

Deploy terbatas Fase 10 atas instruksi pengguna; bukan cutover/Fase 11. URL internal: http://10.224.18.154:3223. Mac ke readiness IP langsung HTTP 200. Backend kandidat sha256:d6f389e30c7b236f410425eaa32736dffeb3bacdec9cec340ea63ee5149b0640 aktif, restart count 0; frontend BNPB tetap digest d5bd26509037d28ce2cacaa859ea0c3248d00f0a96d088cc37c9a65b6d8205fe.

Backup konsisten dengan frontend/backend DEV berhenti: /home/pc/appmon-dev/private/g10-deploy-20261215T051301Z/database.dump, 72,383,816 byte, SHA256 ec18af894648ae9365baa4a986177f6f74794defa19eef7297d76ca6a8a78e26. pg_restore --list berhasil; ini pemeriksaan arsip, bukan restore penuh baru. Direktori 0700, runtime.env backup 0600; compose.yaml/manifest.json lama dan runtime.env disimpan di direktori yang sama. Key tetap di server dan runtime.env aktif hash tidak berubah. Jangan lampirkan direktori privat ke tiket.

Data sebelum: 677050 history, 60 domain, 1 user, 11 migration. Setelah startup 677058, setelah pemeriksaan akhir 677087; tidak ada reimport/reset atau penggantian volume DB. Config hash tetap; sent outbox 261, attempts 282 tetap. DB container tetap 1bac7215ad07.

Smoke final 17/17 PASS: frontend, live/ready, auth/me, config, domain, History, latest result, SLA, Timeline 24h, PDF monitoring/SLA dan lima pengulangan latest. Auth memakai JWT operator 15 menit di memori dari key existing, tidak mencetak token atau mengubah user; login password dan interaksi browser tidak diuji ulang. Manual check app.bnpb.go.id HTTP API 200 pada 12:15:25 WIB, menghasilkan history baru; HTTP fallback authorized tetap, TLS_VERIFICATION_FAILED tetap tercatat tanpa menonaktifkan verifikasi TLS.

Smoke awal disimpan, tidak dihapus: latest sempat 503 dengan SQLSTATE 57014 pada batas statement 5 detik. Tidak ditemukan kegagalan berulang pada enam latest request final (130–262 ms); penyebab cold cache belum terbukti, jangan mengklaim permanen diperbaiki. Tidak ada deadline yang dilonggarkan. Parameter Timeline awal memakai year/month yang tidak diterima endpoint; skrip diperbaiki ke hours=24&bucket_minutes=60. Smoke ini bukan pengulangan soak G10 dan bukan bukti dua siklus scheduler pascadeploy.

NetWatch produksi tidak diubah: ID frontend ae05d7cd5e4a, backend 3c8cc977fafc, DB 53cecaec2e52 tetap, uptime sekitar lima bulan. Port produksi 3123 tidak berubah. DB/metrics DEV tidak dipublish ke host. Hanya frontend DEV bind IP internal tertentu port 3223.

## Rollback konfigurasi bila diperlukan

Jangan restore dump ke DB aktif untuk rollback image. Hentikan frontend/backend appmon-dev, salin compose.yaml dan manifest.json lama dari direktori backup di atas ke /home/pc/appmon-dev, lalu jalankan docker compose --env-file private/runtime.env -p appmon-dev -f compose.yaml up -d --no-deps backend frontend. Image lama tetap tersedia; rollback ini mengembalikan frontend ke loopback 3223. Tidak ada schema/key/data yang diubah oleh deployment. Restore DB hanya bila diperlukan melalui prosedur restore ke database baru yang sudah direhearsal; hindari kehilangan writes sesudah snapshot.

Fase 11 tetap tidak diotorisasi dan tidak dijalankan. Deployment internal sementara berhasil; 503 transien startup dicatat sebagai keterbatasan operasional.
