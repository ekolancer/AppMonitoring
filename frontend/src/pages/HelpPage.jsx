import { PageScope } from "../components/PageScope";
import { Search as HeaderIcon } from "lucide-react";
import { ContentState } from "@/components/ContentState";
import { useMemo, useRef, useState } from "react";

import {
  Activity, Bell, ChartNoAxesCombined, ChevronRight, CircleX, Clock3,
  Database, Globe, PanelsTopLeft, Search, ShieldCheck,
} from "lucide-react";
import "./noc-dashboard.css";
import "./noc-help.css";

const shortcuts = ["Domain", "SLA", "Telegram", "Backup"];
const examples = [...shortcuts, "Job", "Tiket", "WebShield", "Navigasi"];
const topicIcons = {
  results: Activity, checks: Clock3, domains: Globe, sla: ChartNoAxesCombined,
  alerts: Bell, webshield: ShieldCheck, backup: Database, shortcuts: PanelsTopLeft,
};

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
  const [showExamples, setShowExamples] = useState(false);
  const input = useRef(null);
  const term = query.trim().toLocaleLowerCase();
  const results = useMemo(() => topics.filter(([, title, body]) =>
    `${title} ${body}`.toLocaleLowerCase().includes(term)
  ), [term]);

  function applyQuery(value) {
    setQuery(value);
    input.current?.focus();
    setShowExamples(false);
  }

  return (
    <section className="help-noc" aria-labelledby="help-title">
      <header>
        <PageScope icon={HeaderIcon}>Bantuan</PageScope>
        <h1 id="help-title">Bantuan &amp; Panduan</h1>
        <p>Panduan perilaku aplikasi Rust yang tersedia pada pilot saat ini.</p>
      </header>
      <div className="help-search" role="search" aria-label="Bantuan AppMon">
        <label htmlFor="help-query">Cari topik bantuan</label>
        <span role="status" aria-live="polite">{results.length} topik</span>
        <div className="help-field"
          onBlur={event => {
            if (!event.currentTarget.contains(event.relatedTarget)) setShowExamples(false);
          }}
          onKeyDown={event => {
            if (event.key === "Escape") {
              event.stopPropagation();
              applyQuery(showExamples ? query : "");
            }
          }}>
          <Search size={18} aria-hidden="true" />
          <input id="help-query" ref={input} value={query} autoComplete="off"
            placeholder="Cari judul atau isi panduan…"
            onFocus={() => setShowExamples(!term)}
            onClick={() => setShowExamples(!term)}
            onChange={event => {
              setQuery(event.target.value);
              setShowExamples(false);
            }} />
          {query && <button type="button" aria-label="Kosongkan kolom pencarian" onClick={() => applyQuery("")}>
            <CircleX size={17} />
          </button>}
          {showExamples && <div className="help-examples" role="group" aria-label="Contoh pencarian">
            <strong>Contoh pencarian</strong>
            {examples.map(word => <button key={word} type="button" onMouseDown={event => event.preventDefault()}
              onClick={() => applyQuery(word)}>{word}<ChevronRight size={16} aria-hidden="true" /></button>)}
          </div>}
        </div>
        <small>Pencarian mencakup judul dan isi topik.</small>
        <div className="help-shortcuts" role="group" aria-label="Pencarian cepat">
          {shortcuts.map(word => {
            const active = term === word.toLocaleLowerCase();
            return <button key={word} type="button" aria-pressed={active}
              onClick={() => applyQuery(active ? "" : word)}>{word}</button>;
          })}
        </div>
      </div>
      <div className="help-heading">
        <h2>{term ? "Hasil pencarian" : "Semua topik"}</h2>
        {term && <button type="button" onClick={() => applyQuery("")}>Hapus pencarian</button>}
      </div>
      <div className="help-topics">
        {results.map(([key, title, body]) => {
          const Icon = topicIcons[key];
          return <article key={key} data-topic={key}>
            <h3>
              <span><Icon size={18} aria-hidden="true" /></span>
              {results.length > 1 ? <button type="button" onClick={() => applyQuery(title)}>
                {title}<ChevronRight size={18} aria-hidden="true" />
              </button> : title}
            </h3>
            <p>{body}</p>
          </article>;
        })}
      </div>
      {!results.length && <ContentState kind="filtered" title="Tidak ada topik yang cocok"
        action="Tampilkan semua topik" onAction={() => applyQuery("")}>Ubah kata pencarian.</ContentState>}
    </section>
  );
}
