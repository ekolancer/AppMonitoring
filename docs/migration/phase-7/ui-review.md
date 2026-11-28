# UI Fase 7: arah dan gerbang antislop

Mode during dipilih pengguna. Arah: pertahankan NW slate/blue, typography dan shell existing; ENERGY1/RHYTHM2/MOTION1. Tabel dipilih untuk membandingkan SLA dan bucket, baris laporan untuk tindakan unduh, form terpisah untuk operasi backup. Tidak ada logo, foto atau klaim produk baru. Ikon chart/report/database menjelaskan tujuan menu. Warna, radius kecil dan border mengikuti sistem existing; tidak menambah efek dekoratif.

**Delivery gate PASS untuk perubahan UI Fase7.** Bukti: browser-results.json (18alur,19audit,0violation,0pageerror), pilot-eslint.json (38file,0error/warning), ui-contrast.json, viewport320/768/1024/1440 dan wheel-scroll mobile. Incomplete axe11kelompok tetap dicatat sebagai pemeriksaan manual, bukan klaim sertifikasi.

Skill sumber: [antislop SKILL.md](/Users/yodhi/.agents/skills/antislop/SKILL.md). Instruksi mode: "Do not start UI work until they answer"; pengguna memilih during sebelum perubahan UI dimulai.

## Hard gate

- PASS R-02: teks baru tidak memakai em dash dekoratif; delimiter kode/identifier bukan prose UI.
- PASS R-03: viewport320/768/1024/1440 diuji; tabel panjang memakai scroll lokal.
- PASS R-17/R-18/R-36/R-38: angka berasal API Rust/DB; tidak ada testimonial atau klaim sertifikasi/kinerja produksi.
- PASS R-23/R-24: menu Fase7 merupakan implementasi rencana yang disetujui; seluruh tujuan ada. Logo existing dipertahankan.
- PASS R-25: gunakan foreground NW highcontrast; audit axe dan pemeriksaan warna tercatat pada evidence. Incomplete axe tetap dilaporkan, bukan sertifikasi penuh.
- PASS R-26/R-27: kontrol punya handler; loading, error, no-data, jobpending/terminal dan tombolretry diperiksa.
- PASS R-28: tidak ada FAQ baru.
- PASS R-32: native label/select/input, outlinefocus existing dan Radixdialog mendukung Tab/Escape.
- PASS R-33: implementasi berada pada sourceJSX/API/CSS repo, bukan runtime injection untuk menyamarkan hasil.
- PASS R-34: darktheme existing; tidak menambah toggletema.
- PASS R-35: build, kontrakAPI dan alurbrowser direkam di evidence.
- PASS R-37: arah dari rencana migrasi mempertahankan gaya existing; tidak membuat arah baru tanpa brief.

## Purpose dan craft

- PASS R-01/R-07/R-08/R-09/R-10/R-12/R-13/R-19: tidak menambah gradient,glow,gridbackground,arrowdecorations,badgepemasaran,glass,shadowmasif atau animasitemplate.
- PASS R-04: BarChart3 untuk analitik, FileDown untuk laporan, Database untuk backup; ikon tetap setexisting.
- PASS R-06/R-11/R-15/R-16/R-20/R-21: typefamily/radius/spacing/border mengikuti NW; monospacehanya identifier bila perlu.
- PASS R-14: tabel untuk perbandingan, form untuk input, barislaporan untuk unduh; tidak menyeragamkan semuacontent ke cardstatistik.
- PASS R-29/R-30/R-31: hierarki heading, fieldlabel, scopebulan/source dan pembatasanoperasi ditulis jelas.
- PASS C-1..C-5: semantik tabel/label/focus, integrasiAPI, stateasync dan tanggaplayar dibuktikan oleh lint/build/browser; hasilfinal ada pada README/evidence.

## Bukti tindakan konkret

PASS R-26/R-35: pilih bulan/domain/source, no-data bulan sebelumnya, partial saat hourly (retention API diuji di PostgreSQL), unduh tiga jenis PDF, buatbackup202 hingga completed, ubahjadwal, uploaddump+manifest, fieldfile dikosongkan setelah sukses, dialogdelete Escape dan konfirmasi, userbackup403 serta session503/revocation diperiksa oleh harness.

PASS R-03/R-32: menu mobile fokusTab dan Escape, dialogRadix dapat dibatalkan, labelnativeinput/select, tiap halaman baru overflowYauto dan wheel mengubahscrollTop pada320px. Tabel panjang hanya scrollhorizontal lokal.

PASS R-25: pasangan token baru memiliki contrast>=4.5:1 pada ui-contrast.json. Axe tanpa violation; incomplete umum tetap transparan.

PASS C-1..C-5: screenshot phase7-320/768/1024/1440 dan PDFfinal diperiksa; stateasync memakai ownershipkey/AbortController, source berubah tidak menampilkan seri lama. Warningchunksize tetap dicatat pada laporan utama.
