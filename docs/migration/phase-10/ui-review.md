# UI03: tema, bantuan dan command palette

Tanggal:2026-11-29. Scope: menutup fitur UI03 yang pada awalF10 masih dormant. User sudah memilih antislop selama pengerjaan pada sesi Fase7; preferensi tersebut dipakai kembali. Tidak ada aset visual baru atau perubahan identitas NW.

Reading this as: dashboard operasi internal untuk operator monitoring, bahasa visual NW slate/blue existing, ENERGY1 / RHYTHM1 / MOTION1.

## Perubahan dan alasan

- Tema terang/gelap memakai token warna bersama, termasuk utilitas Tailwind dengan opacity, login, modal dan metadata domain. BlueNW dan fontOutfit tetap dipertahankan agar operator mengenali aplikasi yang sama; warna teks status terpisah dari warna fill agar terbaca pada kedua latar.
- Theme toggle memakai Sun/Moon karena langsung menyatakan perubahan tampilan, menyimpan `nw-theme` dan tetap bekerja ketika storage gagal. Preference berlaku pada login dan sesi aplikasi. Pergantian tema menghindari interpolasi warna dua frame; entrance fade pada teks main/dialog dihapus karena uji nyata menemukan kontras rendah selama fade.
- Bantuan memakai daftar topik satu kolom dan pencarian karena isinya penjelasan operasi, bukan kartu fitur promosi. Konten menjelaskan persisted data, unknown/coverage, jobaccepted, sender, safe roots, evidence heuristic dan maintenance restore sesuai backend aktual. EN/ID tersedia untuk shell dan bantuan; ini bukan klaim seluruh modul legacy sudah mempunyai terjemahan penuh.
- Command palette memakai daftar halaman/aksi/domain yang benar-benar tersedia; Ctrl/Cmd+K, panah, Enter, Escape, focus trap dan focus restore bekerja. Aksi admin tidak muncul pada role user; palette hanya memanggil navigation/handler existing dan tidak memberikan kewenangan server baru.
- Pada320px kontrol header tidak boleh menyusut menjadi ikon terpotong. Target tombol/select header minimal44px, pencarian domain mendapat satu baris penuh. Layout tetap memakai sidebarNW desktop dan drawer mobile existing.
- Uji snapshot50domain normal mengungkap badgeSecured yang masih memakai warnaemerald fixed dan gagal kontras1,74:1 pada lightmode. Foregroundempatjenisstatus kini memakai tokenNW existing. Format latency list dibatasi1desimal agar rawfloat tidak memotong unit, dan teks/kategori availability langsung memakai data aktual; animasi hanya tersisa pada arc visual.

## Bukti final

[ui-03-results.json](evidence/ui-03-results.json):6workflow PASS,14audit axe WCAG2A/AA/2.1AA dengan0violation,0JavaScriptpageerror. Browser mengakses Nginx nyata `http://127.0.0.1:3223` dan backend Rust disposable. Tidak memakai mock API untuk menyatakan integrasi berhasil; hanya CSSfont eksternal distub agar uji tidak tergantung GoogleFont.

Workflow meliputi login kedua tema/persistence reload, helpsearch+emptyresult, Ctrl dan Meta shortcuts, keyboardselection/focusrestore, actualdomainnavigation, adminconfigdialog, ID+viewport320/768/1024/1440 dan tidak adanya aksi admin pada palette user. Delapan siklus Tab/Shift+Tab dalam dialog membuktikan fokus tetap di dialog. Build frontend dan lint45active/config/testfiles lulus0error/0warning/0unresolved; chunk876KB masih menghasilkan warning build yang dicatat, bukan disembunyikan sebagai optimizationPASS.

[ui-final-image.json](evidence/ui-final-image.json) mencatat built image sama dengan running image. [ui-03-source.json](evidence/ui-03-source.json) mengikat checksum source dan image tersebut. Screenshot dark1440 dan light320 telah dibaca; tidak ada overflow atau kontrol terpotong. ServerVite milik subtask5179 dihentikan. Fixture final Compose beserta volume dan state private telah dibersihkan; bukti cleanup final tercatat di browser-final-cleanup.json.

Proof runtime terakhir memakai Nginx1.30.8/Alpine3.24.4 LinuxAMD64 pada sidecar yang terhubung ke Hub pilot mixed50domain.6workflow/14axe tetap lulus0violation. [Replay Secured](evidence/ui-secured-replay-results.json) membaca50hasilnormal yang benar-benar tersimpan dan mereplayresponse hanya dalam browser untuk cabangstatus tersebut; bukan klaim API live mengembalikan snapshotnormal. BadgeSecured kini6,994:1, persentase50/50 langsung100,00%, dan contohlatency3,473998ms ditampilkan3,5ms. Screenshot normalreplaylight telah dibaca; angka dan unit tidak terpotong. Sidecar, temporaryreader dan UIstateprivate telah dibersihkan, sedangkan pilotdomain tetap berjalan.

Axe `incomplete` tetap dipertahankan: compositing teks pada SVG/gradient existing tidak dapat disimpulkan checker dan Radix focusguard meminta pengecekan manual. Focusguard diverifikasi dengan Tab/Shift+Tab dan restore; [token contrast](evidence/ui-03-contrast-tokens.json) memeriksa pasangan teks/latar NW menggunakan checker skill. Bukti ini tidak dipromosikan menjadi sertifikasi WCAG penuh atau penghapusan seluruh incomplete otomatis; SVG/compositing di luar kontrol UI03 tetap membutuhkan review manual yang lebih luas bila menjadi syarat rilis organisasi.

## Delivery gate antislop untuk scope UI03

- Hard gate PASS: kontrol baru bekerja, label/empty state nyata, keyboard/focus dan viewport diuji; tidak ada statistik/testimoni/aset fiktif. Teks baru tidak memakai em dash; footer login memakai separator titik.
- Purpose gate PASS: warna/font/radius NW dipertahankan karena continuity; icon Sun/Moon memberi fungsi tema, Search memberi navigasi/pencarian. Tidak ada glow, gradient atau animasi baru sebagai dekorasi UI03.
- Liveliness PASS: ENERGY1/RHYTHM1/MOTION1 sesuai dashboard operasi; heading/topik menjadi fokus, whitespace memisahkan penjelasan, aksen blue hanya pada state/aksi. Tidak ada template marketing yang ditambahkan.
- Craftsmanship PASS untuk scope: state pencarian kosong, theme persistence, rolefilter, actualnavigation, bothmodes dan mobile terverifikasi pada build yang sama. Batas audit lint/axe/manual tetap dinyatakan; tidak mengklaim modul inactive atau seluruh aplikasi diaudit penuh.


## Final bundle verification after stale copy correction

Final AMD64 frontend `23394eb0883dfa73967ca116fea50abeab8d308bf568bd670007c741ed27b0c4` replaces two obsolete phase references in Dashboard/Incidents with the actual SLA & time-series menu. Backend remains `67476f0fbda734d5c41af135b11ee586c51df0b12b2550e64a6ce5b5c927a44f`. [Final image/source proof](evidence/browser-final-image-proof.json) confirms running equals built. [Ten workflow regression](evidence/browser-final-amd64-results.json) passes all10,11axe audits0violations and0JavaScript errors; [UI03 repeat](evidence/ui-03-final-amd64-results.json) passes6workflows/14axe audits0violations. Earlier proof remains archived. [Cleanup](evidence/browser-final-cleanup.json) confirms owned containers/volumes/private state removed; pilot resources untouched. Browser checks use an isolated disposable database. External build/browser activity is recorded in pilot-events.

Parent independently reviewed final phase10-320/1440 and ui-03-light-320 screenshots: forms/results reflow, no horizontal overflow, readable Help and contrast. Latest release-bundle proof is23394 with the final10+6workflows above; sidecar3417 proof is historical supplementary runtime evidence. UI03 delivery gate remains PASS within its stated scope, without claiming full WCAG certification.


## Verifikasi bundle rilis final 30 November 2026

Bukti terbaru adalah backend63320/frontend1be3 pada [canonical runtime result](evidence/final-runtime-regression-results.json), menggantikan proof63320 yang masih gagal pada harness gabungan serta proof frontend23394/3417 yang historis. Sepuluh workflow browser plus pembacaan aktual envelope alert, enam workflow UI03 dan26audit axe lulus0violation/0JavaScripterror. UI03 akhir memakai fixture terpisah pada image sama setelah kombinasi awal menyentuh login-rate guard yang sah; seluruh attempt dan kedua cleanup dipertahankan, bukan dihapus agar terlihat lulus. Adapter API alert adalah satu-satunya perubahan bundle frontend setelah23394; layout/theme tetap sama. [Contract review](contract-review.md) menjelaskan69field contracts, perbaikan kompatibilitas dan batas bukti lokal.
