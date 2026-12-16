# Status produk

App-Mon-Rust dikembangkan sebagai aplikasi mandiri. Source, kontrak API, schema database dan tes repository menjadi acuan perubahan. Implementasi NetWatch lama tidak diperlukan untuk build atau operasi; kompatibilitas restore backup NetWatch tetap bagian produk.

Alur utama dev dan produksi internal adalah `docker compose up -d --build` dari root repository. Backend, initializer, worker restore dan verifier menggunakan Rust. Frontend dilayani nginx; PostgreSQL tools serta YARA tetap bagian runtime. Python hanya digunakan sebagian tooling pengujian developer.

Deployment internal mendukung IP/domain kantor melalui HTTP dengan izin jaringan target yang eksplisit. Akses publik belum termasuk cakupan penerimaan internal. Build/update tidak menjalankan pemindahan data atau cutover server secara otomatis.

Arsip fase migrasi dan distribusi image terpisah tidak lagi dipelihara dalam working tree. Database migrations pada `backend/migrations`, fixture regresi, backup pelanggan dan key operasional tetap diperlukan dan tidak boleh dihapus sebagai dokumentasi lama. Riwayat Git tetap tersedia untuk menelusuri perubahan source.
