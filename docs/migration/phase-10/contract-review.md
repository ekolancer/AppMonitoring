# Verifikasi kontrak 69 operasi

Status lokal 30 November 2026: **PASS** untuk image backend `63320f6f85e8…` dan frontend `1be3c1c2fbf7…`, keduanya Linux AMD64. Ini hasil kontrak dan browser kandidat final, bukan pengesahan seluruh G10 atau kapasitas Ubuntu native.

[Bukti utama](evidence/final-runtime-regression-results.json) mencatat 69 operasi, 70 kasus operasi, 96 negatif role, 13 negatif request, 5 grup persistence dan 16 grup nested dengan data nyata disposable. Sepuluh workflow browser, satu pembacaan tambahan halaman Insiden/alert dan enam workflow UI03 lulus. Total 26 audit axe menghasilkan nol violation dan nol JavaScript error. Batas pemeriksaan manual dan incomplete axe tetap tercatat pada UI review; hasil ini bukan sertifikasi WCAG penuh.

[Daftar field](evidence/contract-field-spec.json) mencakup field stabil yang diserialisasi model/default OpenAPI baseline serta return dict/list/helper source Python yang diperiksa. [Traceability](evidence/contract-operation-traceability.csv) menghubungkan seluruh 69 disposition, field bertingkat, status dan bukti runtime. Validator memeriksa setiap item koleksi yang tersedia, bukan hanya response non-500 atau satu object paling luar. Fixture tambahan memastikan state/outbox/history/day/bucket/latency/registry/finding dan empat varian insiden tidak kosong.

## Kompatibilitas yang dipulihkan

| Operasi | Perilaku dan bukti |
| --- | --- |
| API002 | Envelope `states` dan seluruh key legacy dipulihkan; key baru tetap tersedia. Adapter UI mengembalikan array bagi pembaca aktif. Browser membaca envelope nyata dan menampilkan row tanpa error adapter. |
| API003 | `failed_total`, `dead_letter`, `recent`, `sent_at` dan count nol tersedia. Failed lama tetap terlihat meski berada di luar 100 item terbaru; imported hold tetap dikecualikan. Payload serta raw error tidak ikut response. |
| API013 | `error` aman dan `exists` mengikuti file regular yang sebenarnya. Memindahkan file fixture membuat exists=false; mengembalikannya menghasilkan true, tanpa mengganti metadata menjadi sukses fiktif. |
| API014 | Field jadwal, riwayat dan running dipulihkan. Running berasal dari lifecycle worker yang benar-benar masuk loop dan dibersihkan saat cancel/drop. Next run menyatakan awal kelayakan jadwal; admission dapat menunda eksekusi. Riwayat success/error berasal dari metadata persisten, dengan marker error konstan yang aman. |
| API050 | `total=len(incidents)` sesudah limit, sesuai source lama, tanpa query count tambahan. Durasi legacy tersimpan17 dipertahankan meski interval timestamp40 detik; runtime closed30 detik dan kedua open bernilai null. Limit1 menghasilkan total1. |
| API064 | Name hasil create sama dengan input tervalidasi dan dibaca ulang dari GET. Update mempertahankan id/version; invalid compile tidak mengubah content tersimpan. |

[Test persistence](evidence/contract-persistence-results.json) membaca ulang mutation user/domain/config/agent/rules. [Nested runtime](evidence/contract-nested-results.json) membuktikan koleksi terisi, empat varian incident, actual file state dan raw-secret canary tidak muncul. Test PostgreSQL khusus juga memeriksa legacy alert fields, dead letter di luar item terbaru, import hold serta redaksi error. Unit worker memeriksa start, cancel dan drop, bukan menganggap enabled berarti running.

## Perbedaan yang memang direncanakan

- F1 memakai durable202 untuk operasi async, konfigurasi canonical dengan revision dan secret write-only, serta error tersanitasi. HTTP restore409 mempertahankan batas maintenance offline; jalur restore yang didukung dibuktikan terpisah.
- F6 menampilkan `schedule_eligibility` dan health yang jujur terhadap kemampuan pengukuran, bukan loop activity atau active-user count fiktif.
- F7 mempertahankan unknown/null, coverage dan identitas source incident; metrik SLA memiliki definisi lifecycle yang dinyatakan. `history.total=null` tanpa with_total sudah merupakan perilaku source lama.
- F8 memakai creation201, credential sekali tampil, durable ingest ack, revocation dan triage tanpa mengklaim aksi filesystem, ML atau quarantine yang belum tersedia.

## Isolasi, pembatasan dan cleanup

Kontrak/persistence/nested/sepuluh browser memakai satu namespace disposable. UI03 terakhir memakai namespace baru pada **image yang sama**. Kombinasi awal mencapai batas security5job/menit dan login10/IP/menit yang sah; percobaan gagal dipertahankan di [archive security](evidence/final-63320-attempt1-rate-boundary/scope.json) dan [archive login](evidence/final-63320-attempt2-login-boundary/scope.json). Batas atau counter tidak diubah. [Boundary security](evidence/contract-browser-admission-boundary.json) merekam penantian alami37,738detik sampai count2 dan queued0 sebelum browser.

UI03 kemudian lulus pada fixture terkontrol terpisah; [hasilnya](evidence/ui03-final-isolated-results.json) mengikat runtime ID dan kestabilan source selama run. [Bukti image](evidence/browser-final-image-proof.json) serta [cleanup](evidence/browser-final-cleanup.json) menyebut kedua namespace secara eksplisit. Seluruh container, volume dan state private milik kedua fixture telah dihapus; pilot tidak disentuh. Tidak ada produksi atau Telegram nyata yang diakses. Bukti67476 sebelumnya tetap historis dan tidak dipromosikan sebagai acceptance image final.
