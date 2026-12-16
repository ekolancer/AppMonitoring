# Restore UI end-to-end lokal

Gunakan Docker lokal tanpa instalasi appmon-prod lain, source repo, Node dan playwright-core1.57.0 dengan Chromium headless. Backup pelanggan dan key tidak disertakan. Fixture setup menolak inisialisasi jika instalasi/container sudah ada.

Source fixture memakai image immutable pada compose.yaml produksi Rust native; load images.tar dari paket terbaru terlebih dahulu. Python pada perintah di bawah hanya harness tes host, bukan dependency produksi. Ekspor APPMON_UI_TEST_ROOT=/tmp/appmon-ui-restore dan APPMON_TEST_BACKUP=/path/netwatch-backup-20261215-065330.dump. Pasang playwright-core ke direktori test lokal, atur PLAYWRIGHT_MODULE ke modulnya dan PLAYWRIGHT_BROWSERS_PATH ke cache Chromium.

```
node deploy/production/tests/setup-compose-fixture.cjs
python3 deploy/production/tests/ui-restore-guards.py
node deploy/production/tests/ui-netwatch-restore.cjs
python3 deploy/production/tests/native-backup-after-ui.py
```

Uji terikat backup15Desember SHA8fc92a15df1491a9ba429a79ab3309ff5e2a776e958a4f07d6565c3107ef42f0 dan expected1.563.984history, sehingga hilangnya compressed chunk tidak tersembunyi oleh count yang dihasilkan implementasi sendiri. Test menyimpan admin fixture secara privat, menyetujui izin BNPB melalui UI, memilih file sungguhan, refresh progres, memverifikasi target sebelum konfirmasi, lalu mengaktifkan lewat UI. Sesudah restore, test memakai JWT dari key fixture dan identitas admin yang dipulihkan karena password NetWatch asli tidak diketahui; hanya respons login sesi tersebut diganti, endpoint restore/aktivasi/auth-me/data tetap nyata. Jangan menyebut ini pengujian password asli NetWatch.

Permintaan Google Fonts diblokir runner supaya tes UI lokal tidak tergantung internet. Screenshot card desktop/mobile dan laporan JSON tidak memuat key. Bersihkan hanya namespace dan direktori fixture yang dibuat test setelah bukti disimpan; jangan memakai helper untuk menghapus instalasi lain. Build/unit/SDK tes terpisah tidak mengklaim18test DB ignored sudah dijalankan; uji DB nyata pada workflow ini dilaporkan tersendiri.

Setup Node menguji Compose up berulang dan hash key; setup-ui-fixture.py adalah alternatif harness. Sesudah restore selesai, jalankan `node deploy/production/tests/native-config-check.cjs` untuk impor konfigurasi dan penolakan overwrite. Drill interruption pada fixture yang sama: `APPMON_LOCAL_FIXTURE_ACK=1 node deploy/production/tests/interrupted-restore-check.cjs`. Keduanya hanya untuk Docker lokal yang dimiliki pengujian; configuration check menolak volume fixture yang sudah ada. Jangan arahkan harness ke server/instalasi aktual.
