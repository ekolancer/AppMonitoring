# Restore UI end-to-end lokal

Gunakan Docker lokal tanpa instalasi appmon-prod lain, source repo, Node dan playwright-core1.57.0 dengan Chromium headless. Backup pelanggan dan key tidak disertakan. Fixture setup menolak inisialisasi jika instalasi/container sudah ada.

Source fixture mengharapkan tag image appmon-production:ui-restore-final-20261215, appmon-production-frontend:ui-restore-final-20261215 serta PG8b12100d9633. Image ada dalam paket offline. Ekspor APPMON_UI_TEST_ROOT=/tmp/appmon-ui-restore dan APPMON_TEST_BACKUP=/path/netwatch-backup-20261215-065330.dump. Pasang playwright-core ke direktori test lokal, atur PLAYWRIGHT_MODULE ke modulnya dan PLAYWRIGHT_BROWSERS_PATH ke cache Chromium.

```
python3 deploy/production/tests/setup-ui-fixture.py
python3 deploy/production/tests/ui-restore-guards.py
node deploy/production/tests/ui-netwatch-restore.cjs
python3 deploy/production/tests/native-backup-after-ui.py
```

Uji terikat backup15Desember SHA8fc92a15df1491a9ba429a79ab3309ff5e2a776e958a4f07d6565c3107ef42f0 dan expected1.563.984history, sehingga hilangnya compressed chunk tidak tersembunyi oleh count yang dihasilkan implementasi sendiri. Test menyimpan admin fixture secara privat, menyetujui izin BNPB melalui UI, memilih file sungguhan, refresh progres, memverifikasi target sebelum konfirmasi, lalu mengaktifkan lewat UI. Sesudah restore, test memakai JWT dari key fixture dan identitas admin yang dipulihkan karena password NetWatch asli tidak diketahui; hanya respons login sesi tersebut diganti, endpoint restore/aktivasi/auth-me/data tetap nyata. Jangan menyebut ini pengujian password asli NetWatch.

Permintaan Google Fonts diblokir runner supaya tes UI lokal tidak tergantung internet. Screenshot card desktop/mobile dan laporan JSON tidak memuat key. Bersihkan hanya namespace dan direktori fixture yang dibuat test setelah bukti disimpan; jangan memakai helper untuk menghapus instalasi lain. Build/unit/SDK tes terpisah tidak mengklaim18test DB ignored sudah dijalankan; uji DB nyata pada workflow ini dilaporkan tersendiri.
