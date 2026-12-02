# Ruang penyimpanan dan perlindungan checkpoint

Status: perbaikan source diuji sebagian; verifikasi image final masih menunggu build kandidat berikutnya. Ini belum menutup pemeriksaan disk server produksi.

Fixture awal menggunakan tmpfs 64 MiB milik pengujian, bukan memenuhi disk host. Ketika 58 MiB terisi dan ruang tersisa sekitar 9,375%, image sebelumnya tetap melaporkan healthy dan menerima job backup baru. [Bukti sebelum perbaikan](evidence/storage-pre-fix-results.json) menyimpan kegagalan nyata tersebut.

Perubahan memakai statvfs pada filesystem yang diperiksa: kurang dari 20% tersedia menjadi warning, kurang dari 10% menjadi critical. Batas tepat 20% sehat; tepat 10% masih warning. Health menampilkan root filesystem backend dan filesystem backup dengan scope masing-masing. Root filesystem kritis menolak scan security, render PDF dan apply import baru. Backup memeriksa filesystem direktorinya sebelum menerima job dan sebelum menulis; batas maksimum dump 2 GiB harus tetap menyisakan 20% kapasitas sebagai ruang pemulihan. Pemeriksaan ulang mengurangi race, tetapi bukan reservasi disk atomik; kegagalan IO tetap dilaporkan sebagai kegagalan.

Filesystem database terpisah tidak dapat diukur dari root backend. Pemeriksaan ini tidak menggantikan pengukuran volume PostgreSQL, peak restore dan IO pada server target. Restore tetap hanya menuju database baru; database aktif tidak ditimpa. Ketiadaan server produksi tetap merupakan batas bukti TEST-049.

Tes unit memeriksa batas 20/10%, projected headroom, overflow dan kegagalan probe. Fixture HTTP aktual memeriksa warning, critical, penolakan tanpa job baru, pemulihan setelah tekanan dihapus, penolakan projected headroom dan file lama tetap utuh. Hasil aktual image baru akan berada di `evidence/storage-results.json`.

Review juga menemukan retensi otomatis dapat memilih semua backup yang sudah tua, termasuk checkpoint terakhir. Tes PostgreSQL nyata mereproduksinya pada [retention-red.log](evidence/retention-red.log). Query retensi sekarang selalu menyisakan satu artifact available terbaru, termasuk penentuan deterministik bila waktunya sama. [retention-green.log](evidence/retention-green.log) membuktikan pemilihan backup lama, perlindungan satu-satunya checkpoint, status deleted dan kasus timestamp sama. Penghapusan manual admin tetap tindakan eksplisit; tidak ada file/volume produksi yang dihapus dalam pekerjaan ini.
