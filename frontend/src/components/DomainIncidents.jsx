import { useEffect, useState } from "react";
import { ArrowUpRight } from "lucide-react";
import { api } from "../lib/api";
import { isDomainIncidentPage } from "../lib/incident-navigation";
import { fmtDt } from "../lib/helpers";
import { failureLabels, severityLabels } from "../lib/incident-labels";

const limit = 10;

export function DomainIncidents({ domain, checkedAt, onIncident }) {
  const [status, setStatus] = useState("all");
  const [offset, setOffset] = useState(0);
  const [attempt, setAttempt] = useState(0);
  const [snapshot, setSnapshot] = useState(null);
  const version = offset === 0 ? checkedAt : null;
  useEffect(() => {
    const controller = new AbortController();
    const { signal } = controller;
    const key = { domain, status, offset, attempt, version };
    api.getIncidents(domain, { status, limit, offset, signal }).then(page => {
      if (!isDomainIncidentPage(page, domain)) {
        throw new Error("Respons insiden tidak sesuai dengan domain.");
      }
      if (!signal.aborted) setSnapshot({ ...key, page });
    }).catch(error => {
      if (!signal.aborted) setSnapshot({ ...key, error: error.message });
    });
    return () => controller.abort();
  }, [domain, status, offset, attempt, version]);

  const current = snapshot?.domain === domain && snapshot.status === status && snapshot.offset === offset
    && snapshot.attempt === attempt && snapshot.version === version ? snapshot : null;
  const page = current?.page;

  return <section className="monitoring-panel domain-events">
    <div className="monitoring-panel-heading">
      <h2>Insiden{page && ` · ${page.total}`}</h2>
      <div role="group" aria-label="Status insiden" className="domain-event-filter">
        {[["all", "Semua"], ["open", "Aktif"], ["resolved", "Pulih"]].map(([key, label]) =>
          <button key={key} type="button" aria-pressed={status === key}
            onClick={() => { setOffset(0); setStatus(key); }}>{label}</button>)}
      </div>
    </div>
    {!current && <p role="status">Memuat insiden…</p>}
    {current?.error && <p role="alert">{current.error} <button className="monitoring-button"
      onClick={() => setAttempt(value => value + 1)}>Coba lagi</button></p>}
    {page && !page.incidents.length && <p className="monitoring-empty">Tidak ada insiden untuk pilihan ini.</p>}
    {page?.incidents.map(item =>
      <button className="domain-event" key={item.incident_id} onClick={() => onIncident(item.incident_id)}>
        <strong data-resolved={item.resolved}>{item.resolved ? "Pulih" : item.acknowledged_at ? "Diakui" : "Aktif"}</strong>
        <span>{failureLabels[item.failure_kind] ?? "Belum diklasifikasi"}
          <small>Prioritas {severityLabels[item.severity] ?? "—"} · {item.incident_id.slice(0, 8)}</small>
        </span>
        <span>Konfirmasi · {fmtDt(item.opened_at)} WIB
          {item.resolved_at && <small>Pulih · {fmtDt(item.resolved_at)} WIB</small>}
        </span>
        <ArrowUpRight size={17} aria-label="Buka detail insiden" />
      </button>)}
    {(offset > 0 || page?.total > limit) && <nav aria-label="Halaman insiden domain" className="monitoring-pagination">
      <button className="monitoring-button" disabled={!offset} onClick={() => setOffset(offset - limit)}>Sebelumnya</button>
      <span>{1 + offset / limit}</span>
      <button className="monitoring-button" disabled={!page || offset + limit >= page.total || offset >= 100000}
        onClick={() => setOffset(offset + limit)}>Berikutnya</button>
    </nav>}
  </section>;
}
