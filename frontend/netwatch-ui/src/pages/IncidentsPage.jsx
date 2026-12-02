import { useEffect, useState } from "react";
import { RefreshCw } from "lucide-react";
import { ScrollArea } from "@/components/ui/scroll-area";
import { api } from "../lib/api";
import { useRole } from "../context/AuthContext";
import { fmtDt, fmtSecs } from "../lib/helpers";
import { Pill } from "../components/ui/Pill";

const PAGE_SIZE = 25;
const cell = "px-4 py-3 text-left text-xs border-b border-nw-border";
const input = "rounded-sm border border-nw-border bg-nw-surface px-3 py-2 text-sm text-nw-text focus-visible:outline focus-visible:outline-2 focus-visible:outline-nw-primary";
export function IncidentsPage({ lang = "ID", onSelect }) {
  const { role } = useRole();
  const [domain, setDomain] = useState("");
  const [status, setStatus] = useState("all");
  const [offset, setOffset] = useState(0);
  const [revision, setRevision] = useState(0);
  const [data, setData] = useState(null);
  const [alerts, setAlerts] = useState(null);
  const [outbox, setOutbox] = useState(null);
  const [errors, setErrors] = useState({});
  const [busy, setBusy] = useState(null);
  const [actionError, setActionError] = useState(null);
  const [notice, setNotice] = useState(null);
  const refresh = () => setRevision(value => value + 1);
  useEffect(() => {
    const controller = new AbortController();
    setData(null); setAlerts(null); setOutbox(null); setErrors({});
    const target = domain.trim() || undefined;
    const options = { signal: controller.signal };
    const observe = (key, promise, save) => promise.then(value => {
      if (!controller.signal.aborted) save(value);
    }).catch(error => {
      if (!controller.signal.aborted) setErrors(previous => ({ ...previous, [key]: error.message }));
    });
    observe("incidents", api.getIncidents(target, { ...options, limit: PAGE_SIZE, offset, status }), setData);
    observe("alerts", api.getAlertState(target, options), setAlerts);
    observe("outbox", api.getOutbox(options), setOutbox);
    return () => controller.abort();
  }, [domain, status, offset, revision]);
  async function action(key, operation) {
    if (busy) return;
    setBusy(key); setActionError(null); setNotice(null);
    try { await operation(); setNotice("Perubahan tersimpan. Status dimuat ulang."); refresh(); }
    catch (error) { setActionError(error.message); }
    finally { setBusy(null); }
  }
  const incidents = data?.incidents || [];
  return <ScrollArea className="h-full custom-scrollbar"><div className="p-4 sm:p-6 space-y-6 text-nw-text">
    <div className="flex flex-wrap justify-between gap-4 items-start">
      <div><h1 className="text-xl font-semibold">{lang === "ID" ? "Insiden dan alert" : "Incidents and alerts"}</h1><p className="text-sm text-nw-text-secondary mt-1">Transisi monitoring tersimpan. Perhitungan SLA tersedia di menu SLA & time-series.</p></div>
      <button className="nw-btn-secondary flex items-center gap-2" onClick={refresh}><RefreshCw size={14} />Muat ulang</button>
    </div>
    <div className="nw-card p-4 flex flex-wrap items-end gap-4">
      <label className="flex flex-col gap-1 text-xs text-nw-text-secondary">Domain<input className={input} value={domain} onChange={event => { setDomain(event.target.value); setOffset(0); }} placeholder="Semua domain" maxLength={253} /></label>
      <label className="flex flex-col gap-1 text-xs text-nw-text-secondary">Status<select className={input} value={status} onChange={event => { setStatus(event.target.value); setOffset(0); }}><option value="all">Semua</option><option value="open">Terbuka</option><option value="resolved">Pulih</option></select></label>
    </div>
    {actionError && <p role="alert" className="text-sm text-nw-danger-ink">{actionError}</p>}
    {notice && <p role="status" className="text-sm text-nw-success-ink">{notice}</p>}
    <section className="nw-card overflow-hidden" aria-label="Daftar insiden">
      {errors.incidents ? <p role="alert" className="p-4 text-sm text-nw-danger-ink">Insiden gagal dimuat: {errors.incidents}</p> : data === null ? <p role="status" className="p-4 text-sm text-nw-text-secondary">Memuat insiden…</p> : incidents.length === 0 ? <p className="p-6 text-sm text-nw-text-secondary">Tidak ada insiden pada filter dan halaman ini.</p> : <div className="overflow-x-auto"><table className="w-full min-w-[660px]"><thead className="text-nw-text-secondary"><tr>{["Domain", "Status", "Mulai (WIB)", "Pulih (WIB)", "Durasi tercatat"].map(label => <th key={label} className={cell}>{label}</th>)}</tr></thead><tbody>{incidents.map(item => <tr key={item.incident_id}><td className={cell}>{onSelect ? <button className="text-nw-primary-ink hover:underline" onClick={() => onSelect(item.domain)}>{item.domain}</button> : item.domain}<p className="mt-1 text-nw-text-muted">{item.trigger_reason}</p></td><td className={cell}><Pill v={item.resolved ? "green" : "red"}>{item.resolved ? "Pulih" : "Terbuka"}</Pill></td><td className={cell}>{fmtDt(item.opened_at)}</td><td className={cell}>{fmtDt(item.resolved_at)}</td><td className={cell}>{item.duration_seconds == null ? "Belum diketahui" : fmtSecs(item.duration_seconds)}</td></tr>)}</tbody></table></div>}
      <div className="p-4 flex flex-wrap gap-3 items-center text-xs text-nw-text-secondary">
        <button className="nw-btn-secondary disabled:opacity-40" disabled={offset === 0 || data === null} onClick={() => setOffset(value => Math.max(0, value - PAGE_SIZE))}>Sebelumnya</button>
        <span>Halaman {Math.floor(offset / PAGE_SIZE) + 1}{data ? ` · ${data.total} insiden` : ""}</span>
        <button className="nw-btn-secondary disabled:opacity-40" disabled={data === null || offset + PAGE_SIZE >= data.total || offset + PAGE_SIZE > 100000} onClick={() => setOffset(value => value + PAGE_SIZE)}>Berikutnya</button>
      </div>
    </section>
    <section className="nw-card p-4 space-y-3"><h2 className="text-sm font-semibold">State alert</h2>
      {errors.alerts ? <p role="alert" className="text-sm text-nw-danger-ink">{errors.alerts}</p> : alerts === null ? <p role="status" className="text-sm text-nw-text-secondary">Memuat state alert…</p> : alerts.length === 0 ? <p className="text-sm text-nw-text-secondary">Belum ada state alert.</p> : <ul className="divide-y divide-nw-border">{alerts.map(item => <li key={item.domain} className="py-3 flex flex-wrap items-center justify-between gap-3"><div className="text-sm"><span>{item.domain}</span><p className="mt-1 text-xs text-nw-text-secondary">{item.status || "Belum diketahui"} · {item.consecutive_failures} kegagalan berturut · {item.flapping ? "Flapping" : "Tidak flapping"}{item.muted_until ? ` · Mute sampai ${fmtDt(item.muted_until)}` : ""}{item.muted_until_resolved ? " · Mute hingga pulih" : ""}</p></div>{role === "admin" && <button disabled={busy !== null} className="nw-btn-secondary text-xs disabled:opacity-40" onClick={() => { if (window.confirm(`Reset kontrol notifikasi ${item.domain}? Insiden terbuka tetap dipertahankan.`)) action(`reset:${item.domain}`, () => api.resetAlert(item.domain)); }}>{busy === `reset:${item.domain}` ? "Menyimpan…" : "Reset kontrol alert"}</button>}</li>)}</ul>}
    </section>
    <section className="nw-card p-4 space-y-3"><h2 className="text-sm font-semibold">Antrean notifikasi</h2>
      {errors.outbox ? <p role="alert" className="text-sm text-nw-danger-ink">{errors.outbox}</p> : outbox === null ? <p role="status" className="text-sm text-nw-text-secondary">Memuat antrean…</p> : <><p className="text-xs text-nw-text-secondary">Pengiriman {outbox.delivery_enabled ? "diaktifkan" : "belum diaktifkan"}. {outbox.held_import} event impor ditahan. Menampilkan maksimal {outbox.limit} event terbaru.</p><div className="flex flex-wrap gap-3 text-xs">{Object.entries(outbox.counts || {}).map(([label, count]) => <span key={label}>{label}: {count}</span>)}</div>{outbox.items?.length === 0 ? <p className="text-sm text-nw-text-secondary">Antrean kosong.</p> : <ul className="divide-y divide-nw-border">{outbox.items?.map(item => <li key={item.id} className="flex flex-wrap justify-between items-center gap-3 py-3"><div className="text-sm">#{item.id} · {item.domain}<p className="mt-1 text-xs text-nw-text-secondary">{item.event_type || "Event"} · {item.status} · {item.attempts} percobaan{item.last_error_code ? ` · ${item.last_error_code}` : ""}</p></div>{role === "admin" && item.status === "failed" && <button disabled={busy !== null} className="nw-btn-secondary text-xs disabled:opacity-40" onClick={() => { if (window.confirm(`Antrekan ulang notifikasi #${item.id}? Sender akan mengirimnya saat pengiriman aktif.`)) action(`retry:${item.id}`, () => api.retryAlert(item.id)); }}>{busy === `retry:${item.id}` ? "Menyimpan…" : "Antrekan ulang"}</button>}</li>)}</ul>}</>}
    </section>
  </div></ScrollArea>;
}
