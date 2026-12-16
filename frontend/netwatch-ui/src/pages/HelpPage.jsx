import { useMemo, useState } from "react";

const topics = [
  ["results", "Hasil dan data lama", "Dashboard menampilkan hasil tersimpan. Belum pernah diperiksa, data lama, dan hasil gagal berbeda dari status online. Muat ulang tidak memulai pemeriksaan jaringan baru."],
  ["checks", "Pemeriksaan dan job", "Admin dapat memulai pemeriksaan domain. Respons diterima berarti job sudah tersimpan; statusnya belum tentu selesai. Job tetap dapat dilacak setelah halaman dimuat ulang. User dapat membaca hasil tanpa memulai scan."],
  ["domains", "Domain aktif dan dijeda", "is_active mengontrol apakah domain diaktifkan; in_use mengontrol keikutsertaan jadwal. Target internal hanya diizinkan melalui allowlist admin untuk host, CIDR, port, dan scheme yang cocok."],
  ["sla", "SLA dan coverage", "SLA menyertakan coverage dan interval unknown. Data yang hilang tidak dianggap sehat. Persentase sampel berbeda dari availability berbasis waktu; periksa definisi metrik dan periode sebelum memakai laporan."],
  ["alerts", "Alert dan Telegram", "Alert tersimpan dalam outbox. Pengiriman dapat tertunda atau gagal; pending tidak berarti pesan telah sampai. Telegram hanya dikirim jika diaktifkan dan credential tersimpan tersedia. Pengiriman memakai at-least-once; retry setelah ack hilang dapat mengirim ulang."],
  ["webshield", "WebShield dan evidence", "Agent Linux memantau root yang disetujui dan menyimpan event offline sampai Hub mengonfirmasi commit. Skor adalah evidence heuristic untuk ditinjau, bukan bukti malware atau jaminan bersih. Pilot hanya deteksi; quarantine dan ML belum tersedia."],
  ["backup", "Backup dan pemulihan", "Admin dapat membuat backup dan memeriksa checksum. Restore dijalankan melalui CLI maintenance ke database baru, bukan menimpa database aktif dari dashboard. Simpan master key secara terpisah karena backup database saja tidak cukup untuk memulihkan secret."],
  ["shortcuts", "Navigasi dan tampilan", "Klik pencarian di header atau tekan Ctrl/Cmd+K untuk mencari domain, halaman, atau perintah. Gunakan panah, Enter, dan Escape. Aplikasi menggunakan bahasa Indonesia dan tema gelap."],
];
export function HelpPage() {
  const [query, setQuery] = useState("");
  const results = useMemo(() => topics.filter(topic => `${topic[1]} ${topic[2]}`.toLocaleLowerCase().includes(query.trim().toLocaleLowerCase())), [query]);
  return <section className="h-full overflow-auto p-4 sm:p-6" aria-labelledby="help-title">
    <div className="max-w-3xl mx-auto space-y-5">
      <header><h1 id="help-title" className="text-xl font-semibold">{"Bantuan APPMON"}</h1><p className="text-sm text-nw-text-secondary mt-2">{"Panduan perilaku aplikasi Rust yang tersedia pada pilot saat ini."}</p></header>
      <div><label className="block text-sm mb-2" htmlFor="help-query">{"Cari topik bantuan"}</label><input id="help-query" className="nw-input" value={query} onChange={event => setQuery(event.target.value)} /></div>
      <p role="status" className="text-sm text-nw-text-secondary">{results.length} {"topik"}</p>
      {results.map(topic => <article key={topic[0]} className="border-b border-nw-border pb-5"><h2 className="text-base font-semibold mb-2">{topic[1]}</h2><p className="text-sm leading-relaxed text-nw-text-secondary">{topic[2]}</p></article>)}
      {!results.length && <p className="text-sm">{"Tidak ada topik yang cocok. Ubah kata pencarian."}</p>}
    </div>
  </section>;
}
