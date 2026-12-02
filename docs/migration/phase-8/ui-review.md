# UI review Fase 8

Antislop mode during mengikuti pilihan pengguna pada sesi ini. Identitas NW existing (slate, biru, tipografi dan sidebar) dipertahankan; tidak membuat asset visual baru. Bentuk halaman mengikuti pekerjaan operator: memilih target, memeriksa progres/evidence, mengelola agent/rules dan membaca keputusan triage.

Security scan dan WebShield terhubung ke adapter autentikasi yang sama dengan pilot. Admin dapat memicu job dan mengubah registry/rules/triage; user membaca hasil. Credential muncul sekali dan tidak dimasukkan ke sessionStorage. SessionStorage hanya menyimpan ID/status job menurut username. Form opsional kosong diabaikan. Progres dan error berasal dari server; hasil per target blackbox tersedia agar kegagalan tidak sekadar terlihat sebagai status failed.

Browser aktual memakai image Rust/Nginx dan PostgreSQL disposable. Diuji: no-data, job202, heartbeat/event/dedup, triage, invalid rule rollback, revoke/rotate, binary PDF, error503 dan pemulihan, user read-only, lebar320/768/1024/1440, wheel dan navigasi Tab dasar. Axe memeriksa WCAG2A/AA/2.1AA pada tampilan yang tercatat. Hasil otomatis bukan sertifikasi WCAG atau pengganti review aksesibilitas menyeluruh.

PDF WebShield dirender dengan Poppler dan diperiksa visual: baris fixture /var/www/fixture.php, skor60/high dan acknowledge sesuai API; heading, scope recent-N, disclaimer evidence dan footer terbaca, tanpa clipping/overlap. Renderer/pagination multi-page mengikuti regresi Fase7. Browser menggunakan stub kosong untuk font Google agar pemeriksaan tidak bergantung jaringan; font sistem menjadi fallback.

Tidak ada uji lint terhadap seluruh halaman legacy nonaktif yang diklaim lulus. Scoped lint menelusuri import halaman aktif, konfigurasi Vite dan tes kontrak. Bundle masih melebihi500kB; warning build dipertahankan, bukan klaim optimasi kapasitas.
