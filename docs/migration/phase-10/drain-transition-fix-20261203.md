# Review smoke CAFIX dan perbaikan transisi drain

Bukti run appmon-dev-cafix-20261203075633-de12c2: arsipSHA256 a5b769054a04aeea6d98f9c5d9949e8e181976f5bc845fc7af3d4eb2ea760944,manifestca39c1d8e70104b7a78761c0f7bbf747caa5eb54d0cbf5f61193a08bd5586f0e. Seluruh40file terverifikasi. Status historis tetapFAIL; backend berjalan tanpaOOM,50agent sehat,pending0,500hash cocok,minimum24event/node,cleanupPASS.

Terminal pilot-progress.json ditulis tanpa phase. Worker membaca get('phase','setup') sementara pilot masih menjalankan finally/cleanup. Agent sudah selesai0 dengan COLLECTED dan semua pemeriksaan wajib benar; setup palsu membuat predicate menolak hasil sah. Replay bukti aktual dengan logika lama menghasilkan falsefailure; perbaikan mempertahankan fase teramati dan writer hasil terminal memberi phasefinalize eksplisit.

Tidak ada pelonggaran acceptance: agent selesai pada setup/warmup/normal/mixed tetap ditolak; exitnonzero,run/image salah,collection parsial,dan durasi G10 belum penuh tetap ditolak. Hasilsmoke bukan kelulusanG10. Ditambahkan dua regresi;62tes tooling lulus. Updater kecil mengikat manifest CAFIX asli dan manifestbaru,menolak korupsi sebelum menulis,membuat backup,dan tidak mengubahimage.

Panduan operator: ../../../artifacts/devserver-validation/JALANKAN-UPDATE-DRAINFIX-20261203.md. Roundtrip updater lulus: korupsi ditolak sebelum perubahan,backup dibuat,update idempoten,semua file terverifikasi,offline load dan62tes pada salinan paket lulus. Smoke lokal umask0077 selesaiSMOKE_NOT_G10 tanpa failure,50agent/500hash/pending0,phasefinalize eksplisit dan cleanup independen lulus; lihat evidence/drain-transition-2026-12-03/. G10 belum lulus;Fase11ditahan. Bukti storage dev server sekitar105GB dan penerimaan operator tetap perlu dituntaskan.
