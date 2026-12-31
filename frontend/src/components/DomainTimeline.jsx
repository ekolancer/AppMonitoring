import { ContentState } from "@/components/ContentState";
import { useEffect, useState } from "react";
import { Clock } from "lucide-react";
import { api } from "../lib/api";
import { fmtDt } from "../lib/helpers";

const kinds = {
  dns: "Kumpulan IP DNS",
  redirect: "Tujuan redirect",
  certificate: "Sertifikat SSL",
  renewal: "Renewal SSL",
  config: "Konfigurasi domain",
  http_headers: "Header HTTP",
};
const importance = { info: "Informasi", medium: "Sedang", high: "Tinggi" };
const fields = {
  addresses: "Alamat IP",
  origin: "Origin",
  redirected: "Redirect",
  path: "Path tujuan",
  fingerprint: "Sidik jari",
  issuer: "Penerbit",
  not_before: "Mulai berlaku",
  not_after: "Kedaluwarsa",
};

function displayValue(field, value, kind) {
  if (kind === "http_headers") return value == null ? "Tidak ada" : value === "present" ? "Ada" : String(value);
  if (value == null) return "—";
  if (typeof value === "boolean") return value ? "Ya" : "Tidak";
  if (Array.isArray(value)) return value.join(", ") || "Kosong";
  if (field === "not_before" || field === "not_after") return `${fmtDt(value)} WIB`;
  return String(value);
}

export function DomainTimeline({ domain, checkedAt }) {
  const [pages, setPages] = useState([null]);
  const [snapshot, setSnapshot] = useState(null);
  const cursor = pages.at(-1);
  const version = cursor ? null : checkedAt;

  useEffect(() => {
    const controller = new AbortController();
    api.getDomainTimeline(domain, { before: cursor, signal: controller.signal })
      .then((data) => {
        if (!controller.signal.aborted) setSnapshot({ cursor, version, data });
      })
      .catch((error) => {
        if (!controller.signal.aborted) setSnapshot({ cursor, version, error: error.message });
      });
    return () => controller.abort();
  }, [domain, cursor, version]);

  const current = snapshot?.cursor === cursor && snapshot?.version === version ? snapshot : null;
  return (
    <section className="monitoring-panel monitoring-history" aria-labelledby="domain-timeline-heading">
      <div className="monitoring-panel-title">
        <Clock size={20} aria-hidden="true" />
        <h2 id="domain-timeline-heading">Timeline perubahan domain</h2>
      </div>
      {!current && <ContentState compact kind="loading" title="Memuat timeline…" />}
      {current?.error && <ContentState compact kind="error" title="Timeline gagal dimuat.">{current.error}</ContentState>}
      {current?.data?.events.length === 0 && <ContentState compact kind="empty" title="Belum ada perubahan tercatat." />}
      {current?.data?.events.length > 0 && (
        <ol className="monitoring-timeline-list">
          {current.data.events.map((event) => (
            <li key={event.id}>
              <header className="monitoring-timeline-event">
                <strong>{kinds[event.kind]}</strong>
                <span>{importance[event.importance]}</span>
                <time dateTime={event.observed_at}>{fmtDt(event.observed_at)} WIB</time>
              </header>
              <dl className="monitoring-timeline-values">
                {event.changes.map((item) => (
                  <div key={item.field}>
                    <dt>{fields[item.field] || item.field}</dt>
                    {item.redacted ? <dd>Nilai disembunyikan</dd> : (
                      <>
                        <dd><span>Sebelum</span> {displayValue(item.field, item.before, event.kind)}</dd>
                        <dd><span>Sesudah</span> {displayValue(item.field, item.after, event.kind)}</dd>
                      </>
                    )}
                  </div>
                ))}
              </dl>
            </li>
          ))}
        </ol>
      )}
      {(pages.length > 1 || current?.data?.next_cursor) && (
        <nav className="monitoring-timeline-event" aria-label="Halaman timeline">
          <button type="button" className="monitoring-button" disabled={pages.length === 1}
            onClick={() => setPages(pages.slice(0, -1))}>Lebih baru</button>
          <button type="button" className="monitoring-button" disabled={!current?.data?.next_cursor}
            onClick={() => setPages([...pages, current.data.next_cursor])}>Lebih lama</button>
        </nav>
      )}
    </section>
  );
}
