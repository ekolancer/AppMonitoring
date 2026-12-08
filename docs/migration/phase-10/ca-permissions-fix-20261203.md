# Perbaikan paket G10: izin CA fixture

Status: perbaikan, smoke umask0077, offline load, dan integritas paket baru lulus. G10 belum lulus; Fase 11 ditahan.

## Bukti dan penyebab

Run dev server `appmon-dev-pilot-20261202043513-44e655` gagal saat setup. Arsip hasil SHA256 `c34271a0cd51e1cbea3b5954c4e14ccc7e1b06aac4a89e84875c6bd54968b86c`; 33 file lolos pemeriksaan integritas. Profil normal/mixed belum berjalan. Cleanup lulus. Probe jaringan dev server berhasil mempublikasikan port setelah bridge terhubung. Smoke berikutnya membuktikan backend exit101 dan panic pada `backend/src/pilot_test.rs:35`: pembacaan CA menghasilkan `PermissionDenied`.

Runner systemd menetapkan UMask0077. OpenSSL mewariskan umask ini dan membuat sertifikat CA publik ca.der dengan mode0600 milik operator. Backend UID65532 tidak dapat membacanya. Backend berhenti; runner kemudian membaca mapping port yang sudah tidak tersedia dan menghasilkan KeyError8000/tcp. Exit137 container pendamping saat cleanup tidak membuktikan OOM.

## Perubahan

- Setelah OpenSSL menghasilkan ca.der, tetapkan mode0644 hanya untuk sertifikat publik ini. Private key, direktori privat, dan umask service tetap ketat; backend tetap non-root dan mount CA tetap read-only.
- Startup menunggu mapping loopback yang valid; backend yang berhenti menghasilkan BACKEND_STARTUP_FAILED dan binding non-loopback ditolak.
- Simpan log backend yang telah disamarkan dari nilai konfigurasi rahasia pada private/backend-startup.log dengan mode0600 sebelum cleanup. Log tidak masuk arsip bukti publik. Status/exitcode/OOMKilled ditulis pada diagnosis publik tanpa environment atau raw log.
- Tambahkan regresi yang menjalankan perintah OpenSSL aktual dari sumber harness dengan umask0077, memeriksa CA0644 dan private key0600, serta kasus backend berhenti/port belum siap/binding tidak aman.

## Batas bukti

Enam puluh tes tooling lulus. Probe DAC pada volume Linux membuktikan UID65532 gagal membaca CA0600, dapat membaca CA0644, dan tetap gagal membaca private key0600; volume probe dibersihkan. Seluruh86 input build runtime sama dengan proof rilis terdahulu; image aplikasi tidak dibangun ulang. Smoke lokal tetap bukan penerimaan native dev server atau bukti durasi G10.

Dev server mencatat filesystem Docker105355948032 byte, belum memenuhi target kapasitas200GB. Pemeriksaan mount, ruang kosong, key recovery, dan operator tetap wajib. Jangan menaikkan status G10 berdasarkan perbaikan startup ini.

Smoke `appmon-dev-cafix-20261203072040-fdd17a` selesai SMOKE_NOT_G10 tanpa kegagalan controller:50agent,500hash cocok,pending0,cleanupPASS. Log backend privat mode0600 terverifikasi. Bukti ada di evidence/ca-permissions-2026-12-03/.

Paket final: `appmon-g10-devserver-handoff-cafix-20261203.tar.gz`. SHA256 `8aa3926416b954eccea06c5c06092ba67c8bfde2bfbea71b2bc72fc726f36ecb`; manifest `4d7149c443dd47887de29462dca2b5dec7319cfa6ad63054857d7d00be634812`. Seluruh22file dalam arsip terverifikasi. Panduan: artifacts/devserver-validation/JALANKAN-ULANG-G10-CAFIX-20261203.md.
