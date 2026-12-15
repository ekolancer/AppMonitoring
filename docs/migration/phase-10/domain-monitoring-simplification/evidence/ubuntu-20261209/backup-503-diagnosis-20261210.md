# Diagnosis backup dan 503 — 10 Desember 2026

## Sumber bentrok yang terbukti

App-Mon DEV: auto_backup_enabled=true,mode interval,interval24jam,on_startup=false. Job backup source_kind=scheduled dimulai9Des07:00:50UTC(14:00:50WIB),selesai07:01:12UTC;artifact appmon-20261209T070050Z-e69f2599-67c3-4510-b592-b8cdcb9e43ad.dump. Ini berimpit dengan pg_dump yang dideteksi guard14:01:07WIB. Job otomatis berikutnya10Des14:00:54WIB juga completed,last_scheduled_at10Des07:00:54UTC. Jadwal berikutnya11Dessekitar14:00:54WIB bila konfigurasi tidak berubah. Field auto_backup_time02:00 tidak aktif pada mode interval.

Cron akun pc memanggil /var/www/html/webmon/venv/bin/python /var/www/html/webmon/app.py pukul07:00 dan14:00 setiap hari. Belum terbukti cron ini menghasilkan pg_dump historis. Timer system/user tidak menunjukkan timer pg_dump. Backup DEV terjadwal sudah cukup menjelaskan bentrok run;cron tidak boleh dituduh sebagai sumber tanpa bukti.

##64error503

Semua STORAGE_UNAVAILABLE;22detaildomain,21domains,21summary. Durasi2.002–3.708detik. Terjadi13:07(1),13:33(15),13:35(5),13:51(10),13:52(8),13:54(15),13:55(5),14:00(5)WIB.17locktimeouts SQLSTATE55P03 menyebut relation config_state;sampler pada sebagian jendela menunjukkan WALWrite/WALSync dan tuple/transaction locks. Tidak ada bukti backup berjalan sepanjang seluruh jendela itu. Pooltimeout versus SQLtimeout pada endpoint baca belum dapat dibedakan dari kodeAPI generik. Tidak mengubah timeout/pool/fencing atau klasifikasi error.

## Perbaikan diagnosis

ApiError::storage_from mencatat kategori pool_timeout/pool_closed/database/transport/other dan SQLSTATE yang divalidasi5karakter saja;tanpa error message,SQL,parameter,URL,credential. Digunakan pada callsiteSQL history/domains. ResponsAPI tetap STORAGE_UNAVAILABLE/503. Ini instrumen diagnosis permanen terbatas,bukan klaim perbaikan akar503. Kandidat perlu build/regresi dan identitas source/image baru sebelum dipakai run. Layanan aktif belum diubah.

## Persiapan pengulangan

Jendela usulan10Des20:00–11Des05:00WIB:di luar backupDEV14:00 dan cron07:00/14:00,menyediakan9jam termasuk persiapan/collection. Hanya berlaku bila preflight ulang memastikan tidak ada pg_dump/restore aktif,tidak ada perubahan jadwal,tidak ada snapshot/build berat,dan kapasitas cukup. Tidak menonaktifkan backup produksi atau mengubah cron. Bila terlewat,gunakan malam berikutnya dengan verifikasi ulang;tidak memulai run siang yang bertabrakan14:00.

Sebelum run penuh:build production/pilot dari source diagnostik yang sama,pin immutableIDs dan hash source,smoke baru,verifikasi64/81tes dan tooling,barulah fullrun baru. Simpan log backend fixture yang memuat kategori storage agar64error dapat direproduksi/dibedakan;logdatabase privat tetap mode0600. Run lama tetap FAIL. Keyrecovery operator dan checklist penerimaan masih terbuka. G10 belum lulus;Fase11ditahan.

## Validasi kandidat dan bukti host

Build produksi diagnostik lulus,image lokal74289aa5738d95511d0adbe57337f5cf0ac87016603cfb5c4e264f855dd1eb0d;pilot585d279ddfb2efaee6dc890d97455a13094736fa1d06f71f330a5ad65b5d7ecb.81tes regresi nonDB lulus0gagal(log storage-diagnostic-tests.log). Kandidat dikirim ke paket terpisah /home/pc/devserver-validation/appmon-g10-diag-20261210;source.json dan immutable serverIDs dicatat pada profile.json. Tidak mengubah layanan aktif. Kompilasi pertama menemukan satu chronoParseError yang bukan SQLX;callsite itu dikembalikan ke pemetaan existing sebelum build/test lulus.

Sysstat sa09 pada host:13:10–14:00WIB,iowait18.91–48.45%,disk sda averagequeue1.97–8.92,await1.35–12.31ms,write14–28MB/s(agregat10menit). Ini bukti tekananIO host bersama sebelumbackup14:00,bukan bukti pasti satu proses penyebab atau latensi tiaprequest2detik. Sebelum7jam ulang,perlu smoke/diagnosis singkat dengan kategoriSQLX baru dan sampling IO per proses/container. Bila tekanan sama muncul,pisahkan fixture ke storage/host khusus atau identifikasi workloadIO yang bisa dijadwalkan ulang;tidak mengubah beban produksi tanpa keputusan operator.

Status: sumber/jadwal backup terbukti dan jendela bebas jadwal diketahui;akar64error belum ditutup. Tidak menyatakan perbaikan503 lulus. Pengulangan penuh belum diluncurkan.
