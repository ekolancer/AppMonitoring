# Rencana penyederhanaan header

Status: diimplementasikan pada source dan desain FigCraft; verifikasi lokal selesai. Pemilik: Yodhi. Tanggal: 16 Desember 2026 WIB.

## Tujuan

Satukan Search domains dan Commands menjadi satu pencarian global. Hapus tombol serta fungsi pergantian bahasa dan tema. Basis rencana: bahasa Indonesia dan tema gelap tetap. Ini asumsi desain berdasarkan konteks pengguna dan default tema existing; sebutkan pada laporan implementasi.

## Dasar implementasi

Source yang diperiksa: frontend/netwatch-ui/src/components/shell/Topbar.jsx, components/CommandPalette.jsx, context/ThemeProvider.jsx dan App.jsx. Search header sekarang menyaring dashboard dan memindahkan halaman saat mengetik. Palette sudah mencari domain, halaman dan aksi admin, mendukung Ctrl/Cmd+K, keyboard serta pemulihan fokus. App menyimpan nw-lang; ThemeProvider menyimpan nw-theme. Toggle tema juga tampil sebelum login.

Struktur dokumentasi terbaru memakai docs/design; folder docs/migration dari sesi lama tidak tersedia. Periksa PROJECT-STATUS.md dan status git sebelum pelaksanaan. Rencana ini tidak mengubah keputusan gerbang migrasi atau mengotorisasi Fase 11.

## Perilaku yang diinginkan

- Satu trigger pencarian di header: “Cari domain, menu, atau perintah…” dengan Ctrl K/⌘ K. Klik dan shortcut membuka dialog yang sama.
- Trigger berbentuk kolom memakai semantik button. Jika memakai input sungguhan, teks pertama harus diteruskan ke dialog tanpa hilang.
- Hasil dikelompokkan Domain, Halaman dan Perintah. Domain membuka detail; halaman membuka modul; perintah memulai alur existing sesuai role.
- Cakupan adalah domain terdaftar yang tersedia di aplikasi serta navigasi/perintah. Tidak mencakup pencarian isi histori, database, file agent atau evidence.
- Pertahankan filter lokal Manajemen Domain dengan placeholder “Filter daftar domain…”. Mengetik pencarian global tidak menyaring dashboard atau memindahkan halaman.
- Tema gelap dan bahasa Indonesia berlaku pada login, halaman utama, dialog, pesan dan label aksesibel. Tidak ada kontrol pengganti untuk pergantian tema/bahasa.

## Urutan pekerjaan

1. Inventarisasi semua konsumen search/lang/theme: Topbar, App, CommandPalette, Sidebar, Dashboard, Login, Help, i18n, DarkContext, entry HTML/CSS dan pengujian. Baca aturan repo/skill dan rekam diff awal. Jangan menghapus DarkContext sebelum memahami konsumen token tampilannya.
2. Jadikan CommandPalette pemilik tunggal open/query/selection/shortcut. Ganti dua kontrol header dengan trigger tunggal. Sambungkan callback tambah domain/config ke alur sebenarnya; cek semua halaman existing termasuk backup dan WebShield. Bersihkan input/state/props filter global lama setelah memeriksa konsumen.
3. Filter seluruh kandidat sebelum batas hasil 50; domain di urutan >50 tetap harus ditemukan. Prioritaskan kecocokan persis, tampilkan batas/jumlah jika diperlukan, tangani query kosong dan tanpa hasil. Hindari backend search baru untuk cakupan ini.
4. Tetapkan bahasa Indonesia dan html lang=id. Hapus storedLanguage/setLang, dropdown, handler dan pembacaan/penulisan nw-lang. Refactor prop lang/cabang terjemahan sampai tidak ada fungsi pergantian runtime; bersihkan kamus EN tak terpakai setelah seluruh referensi ditelusuri. Nama produk dan istilah teknis boleh tetap dipakai.
5. Tetapkan dark sebelum render pertama, data-theme/class/color-scheme yang konsisten. Hapus ThemeToggle pada header/login dan provider dinamis/setTheme/toggleTheme/persistensi nw-theme setelah konsumen dipindahkan. Bersihkan CSS light/transisi tak terpakai. Preferensi lama light/EN harus diabaikan tanpa menghapus storage/auth lain.
6. Perbarui Help dan panduan yang menyebut toggle atau dua pencarian. Pertahankan gaya aplikasi existing. Pada mobile gunakan trigger ringkas berlabel aksesibel “Pencarian”; dialog dan hasil dapat discroll tanpa overflow.
7. Jalankan lint/build dan tes frontend terkait. Uji browser desktop/mobile, keyboard dan kedua role. Simpan bukti serta batas pemeriksaan. Jika diminta menerapkan, bangun paket frontend dengan checksum/image dan langkah rollback; verifikasi target setelah update. Tidak ada kebutuhan migrasi database pada rancangan ini.

## Checklist penerimaan

- [ ] Satu pencarian header tanpa tombol Commands terpisah.
- [ ] Domain, halaman dan perintah existing ditemukan, termasuk domain setelah urutan ke-50.
- [ ] Klik, Ctrl/Cmd+K, panah, Enter, Escape, focus trap dan return focus berfungsi; shortcut tidak mencuri fokus dialog lain.
- [ ] Aksi admin hanya tersedia bagi admin; backend authorization tetap berlaku. Tidak ada aksi destruktif baru atau eksekusi otomatis dari teks.
- [ ] Filter lokal Manajemen Domain tetap bekerja.
- [ ] Tombol dan fungsi pergantian bahasa/tema hilang, termasuk login dan persistensi preferensinya.
- [ ] Preferensi lama nw-lang=EN/nw-theme=light tidak mengubah tampilan tetap.
- [ ] Pesan, Help, label aksesibel, kontrol native dan grafik konsisten serta terbaca.
- [ ] Tidak ada state/import/CSS yatim yang teridentifikasi, error browser atau overflow desktop/mobile.
- [ ] Lint/build dan pengujian terkait lulus, hasil dilaporkan sesuai bukti.

## Handoff sesi berikutnya

Baca dokumen ini, docs/PROJECT-STATUS.md dan aturan repo; periksa ulang source serta git status. Permintaan saat dokumen dibuat hanya perencanaan: kode, paket dan server belum diubah. Lanjutkan implementasi hanya sesuai instruksi pengguna berikutnya. Catat hasil per tahap dan jangan menganggap halaman terbuka sebagai bukti seluruh alur berhasil. Jangan memulai Fase 11 berdasarkan pekerjaan UI ini.

## Penyesuaian desain FigCraft

Perbarui desain FigCraft sebagai bagian dari pekerjaan ini sebelum implementasi UI, lalu cocokkan kembali dengan hasil browser setelah implementasi.

1. Temukan dokumen, halaman dan frame APPMON yang menjadi sumber desain. Catat referensi frame serta versi awal; bila dokumen belum terhubung, identifikasi lokasi desain terlebih dahulu. Jangan membuat salinan desain yang bersaing tanpa kebutuhan.
2. Ubah komponen header utama: satukan Search domains dan Commands menjadi satu trigger “Cari domain, menu, atau perintah…”, tampilkan shortcut Ctrl K/⌘ K, dan hapus kontrol bahasa serta tema. Terapkan perubahan pada seluruh instance header.
3. Sesuaikan lebar, jarak dan alignment ruang header yang tersisa. Pertahankan akses navigasi, konfigurasi, pengguna dan keluar sesuai role. Buat varian desktop dan mobile, termasuk trigger ringkas pada mobile.
4. Perbarui desain palette dengan kelompok Domain, Halaman dan Perintah. Sertakan state awal, hasil pencarian, pilihan aktif, tanpa hasil dan daftar panjang yang dapat discroll. Tunjukkan perbedaan hasil admin dan pengguna biasa serta tujuan navigasi pada prototype.
5. Perbarui frame login untuk menghapus toggle tema, gunakan tema gelap tetap, dan sesuaikan copy ke bahasa Indonesia. Periksa frame modul/dialog yang memakai komponen bahasa/tema agar tidak menyisakan kontrol lama.
6. Pertahankan filter lokal Manajemen Domain dan ubah labelnya menjadi “Filter daftar domain…”. Bedakan secara visual dan melalui anotasi dari pencarian global.
7. Perbarui komponen, varian, styles/variables dan anotasi yang terkait. Hapus varian light/bilingual hanya setelah memeriksa pemakaiannya; pertahankan riwayat desain melalui mekanisme versi yang tersedia. Dokumentasikan token tampilan tetap yang dipakai implementasi.
8. Cocokkan hasil implementasi browser dengan frame FigCraft desktop/mobile. Catat perbedaan yang disengaja, perbaiki perbedaan yang tidak disengaja, dan simpan tautan/referensi frame pada laporan hasil.

Tambahan checklist penerimaan:

- [ ] Desain FigCraft menggunakan satu pencarian global dan tidak menampilkan toggle bahasa/tema.
- [ ] Komponen header serta instance desktop/mobile dan login telah diperbarui.
- [ ] State palette, role, filter lokal dan interaksi prototype sesuai perilaku rencana.
- [ ] Bahasa Indonesia dan tema gelap konsisten pada frame yang terdampak.
- [ ] Referensi frame, perubahan desain dan kesesuaian dengan hasil browser dicatat dalam handoff implementasi.

Batas pekerjaan saat ini: bagian ini menambahkan rencana penyesuaian FigCraft; desain FigCraft belum diedit.


Hasil pelaksanaan: [laporan 16 Desember 2026](header-simplification-review-20261216.md). Deployment server belum dilakukan.
