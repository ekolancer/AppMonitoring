# G10 operasional — 9 Desember 2026

Run historis `appmon-dev-pilot-20261205065740-91ba1b`: analysis PASS_G10_PROFILE. Seluruh hash evidence_files cocok saat dibaca langsung melalui SSH. Normal 3600 detik/3000 completed; mixed 21600 detik/17611 completed dan72 coalesced cancellations; unclassified errors0. Agent50 lulus,500/500 hash cocok,cleanup PASS. Ops checklist PENDING; image berbeda dari BNPB sehingga tidak mengesahkan kandidat baru.

Rekonsiliasi DEV: histori sebelum update571189, sesudah571444, snapshot terbaru572455; domain60; outbox sent261 tetap sama sebelum/sesudah/terbaru. Pending21,import_hold false; Telegram false. Pending baru belum direkonsiliasi per event. Fingerprint runtime.env saat audit `4ebeb60c166e3bd628697577d81c32d043fd80f28fb2fb3883094f1effdf01cd`; belum tersedia fingerprint sebelum update sehingga tidak membuktikan key identik sejak awal.

Drill dev.py gagal; finally:start berhasil readiness. Repro backup-create berhasil: appmon-20261209T035241Z-18060d5d-4421-4c5a-bf92-0c8e50645011.dump,19544084byte,SHA256615499ad1956fb927966f3ef7aaded9dfdde6969940bb6b286736032f8032d58. Restore database terpisah gagal STORAGE_UNAVAILABLE. Log DB membuktikan statement timeout pada CREATE DATABASE TEMPLATE template0; pool aplikasi memberi statement_timeout5s. Tidak mengubah ambang monitoring/G10.

Perbaikan backend/src/backup.rs: CREATE DATABASE memakai session maintenance close_on_drop,statement_timeout600s; session tidak dikembalikan ke pool request. BinarySHA256f16f6e7a766483824d002d4dc3f3fe557b75e14bcefe1527740054df9848b58e; sourceSHA25645d7b081e32dcf13ce5bca17f9d4c1ad0dcadec7a488995b86ee53d8648524a8.64unit/regresi library lulus,18ignored. Belum mengganti layanan DEV aktif; uji restore memakai binary override sekali jalan. Database target unik appmon_restore_g10_fixed_20261209, sumber tidak diputar mundur.

Kandidat server: backend45aeef48a6e2a1522e0f4660b93012a03db49f7e1e98c5fbb06bd180b856ac80; pilotf7a7a1d67024c3e2542b0294041870b65bfcc2d2ed17bf2c209804422434add5. Harness salinan /home/pc/devserver-validation/appmon-bnpb-g10-20261209,manifest source aktual. Pengguna mengonfirmasi jendela delapan jam tersedia sekarang. Server4CPU/7.7GiBRAM/39GBfree juga menjalankan NetWatch produksi; tidak dihentikan/diubah.

G10 belum disahkan; Fase11 tetap ditahan. Hasil restore dan run kandidat baru harus ditambahkan setelah terminal.

## Hasil restorefix

Restore terminal lulus: active_database_untouched=true,pending_jobs_cancelled=true,pending_outbox_held=true,restore_audited=true,sequences_verified=true,table_counts_and_checksums_match=true,verified_tables35,schema11,destination appmon_restore_g10_fixed_20261209. Repro lama CREATE DATABASE timeout; kandidat perbaikan menjalankan restore backup yang sama sampai selesai.

Smoke kandidat dimulai melalui systemd-user: appmon-dev-bnpb-smoke-20261209035930-8d84c4,09Des10:59:30WIB. Status terminal masih menunggu. Tidak dianggap kelulusan G10.

## Rekonsiliasi dan tooling

Outbox terbaru23pending,created_at09Des09:15–10:58WIB,totalattempts0,19mempunyai source_job_id;261sent seluruhnya16–18Juni. Telegram false. app_config pada database restore cocok persis dengan sumber saat audit; runtime.env SHA256 tetap sama selama drill. Restore pending unheld0,pending/runningjobs0. Pemulihan key dari penyimpanan terpisah oleh operator belum dibuktikan.

Smoke pertama FAIL setup KeyError8000/tcp pada harness lama (salinan root paket lama). Run historis tetap dipertahankan. Tooling repository terbaru dipasang hanya pada paket validasi baru;68unittest native lulus. Run ulang appmon-dev-bnpb-smoke-20261209040228-b91192 mencapai mixed;source-manifest94e7a4652e54f19b67d3fe7509ec568d1c4116918618d019916f566f14cf5e9f. Controller menunggu terminal smoke,menolak failure/cleanup gagal/criteria false,baru meluncurkan namespace appmon-dev-bnpb-full. Profil penuh belum dilaporkan lulus.

## Smoke terminal dan profil penuh

Run b91192 selesai SMOKE_NOT_G10,failure null,cleanup PASS.50agent hidup,sehat,spool drained,500hash cocok,collection lengkap. Pilot functionals lulus termasuk auxiliary admission/terminal,duplicate/orphan0,API errors0. Audit kriteria profil penuh tetap false untuk duration/count coverage. Resource normal_commit_p95_upper_le250ms dan commit_observations_sufficient juga false pada smoke; ini belum kelulusan performa,harus diperiksa pada profil penuh. Bundle smoke tersimpan di smoke-restorefix-evidence.tar.gz.

Profil penuh DILUNCURKAN09Des11:07:08WIB: appmon-dev-bnpb-full-20261209040708-f5bcbc,/home/pc/appmon-validation-runs/appmon-dev-bnpb-full-20261209040708-f5bcbc. Supervisor systemd-user,pid4163334. Jadwal normal3600s,mixed21600s,warmup120s,seed43200menit,drain120s. Estimasi selesai setelah18:10WIB bergantung seeding/drill/collection. Belum ada hasil terminal; tidak mengesahkan G10. Ambang durasi/error/commit tidak diubah. Layanan DEV tetap pada image BNPB awal; candidate restorefix diuji dalam fixture terisolasi.

Format Rust belum dapat diverifikasi melalui image rust dasar karena cargo-fmt tidak terpasang. Build dan64tes library lulus;diff check bersih.
