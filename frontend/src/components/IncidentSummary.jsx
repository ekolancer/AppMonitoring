import { ContentState } from "@/components/ContentState";
import { useEffect, useEffectEvent, useState } from "react";
import { ArrowUpRight, ChevronRight, RadioTower } from "lucide-react";
import { api } from "../lib/api";
import { loadDashboardIncidents } from "../lib/dashboard-incidents.js";
import { severityLabels, failureLabels } from "../lib/incident-labels.js";
import "./incident-summary.css";

const stamp = new Intl.DateTimeFormat("id-ID", {
  timeZone: "Asia/Jakarta", day: "numeric", month: "short", hour: "2-digit", minute: "2-digit",
});

export function IncidentSummary({ observedAt, onIncident }) {
  const [data, setData] = useState(null);
  const [failed, setFailed] = useState(false);
  const [selection, setSelection] = useState(null);
  const [retry, setRetry] = useState(0);
  const getEnd = useEffectEvent(() => Date.parse(observedAt) || Date.now());
  const minute = Math.floor(Date.parse(observedAt) / 60000);

  useEffect(() => {
    const controller = new AbortController();
    const { signal } = controller;
    let pending = false;
    async function refresh() {
      if (document.hidden || signal.aborted || pending) return;
      pending = true;
      try {
        const next = await loadDashboardIncidents(api.getIncidents, getEnd(), signal);
        if (!signal.aborted) {
          setData(next);
          setFailed(false);
        }
      } catch {
        if (!signal.aborted) setFailed(true);
      } finally {
        pending = false;
      }
    }
    queueMicrotask(refresh);
    const fallback = Number.isFinite(minute) ? null : setInterval(refresh, 60000);
    document.addEventListener("visibilitychange", refresh);
    return () => {
      clearInterval(fallback);
      controller.abort();
      document.removeEventListener("visibilitychange", refresh);
    };
  }, [minute, retry]);

  const [expanded, setExpanded] = useState(false);
  const view = selection ?? (data?.active.total === 0 && data.recent.total ? "recent" : "active");
  const page = data?.[view];
  const first = data?.active.incidents[0];
  return <>
    <div className="noc-incidents" data-alert={Boolean(first)}>
      <button type="button" aria-expanded={expanded} onClick={() => setExpanded(!expanded)}>
        <RadioTower size={17} />{data ? data.active.total + " insiden aktif" : "Insiden"}
        <ChevronRight size={15} />
      </button>
      {first && <a href={`/incidents/${first.incident_id}`} onClick={event => {
        if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
        event.preventDefault();
        onIncident(first.incident_id);
      }}>
        <strong>{first.domain}</strong>
        <span>{failureLabels[first.failure_kind] ?? "Belum diklasifikasi"} · {stamp.format(Date.parse(first.opened_at))} WIB</span>
        <b>Lihat timeline <ArrowUpRight size={16} /></b>
      </a>}
      {!first && data && <button type="button" onClick={() => onIncident(null)}>Semua insiden <ArrowUpRight size={16} /></button>}
    </div>
    {(expanded || failed || !data) && <section className="incident-watch" aria-label="Ringkasan insiden">
      <header>
        <h2><RadioTower size={18} aria-hidden="true" /> Insiden</h2>
        <button type="button" onClick={() => onIncident(null)}>Semua insiden <ChevronRight size={16} /></button>
      </header>
      <div className="watch-switch" data-noc-segments="" role="group" aria-label="Tampilkan insiden">
        {Object.entries({ active: "Aktif", recent: "Dikonfirmasi dalam 24 jam" }).map(([key, label]) =>
          <button key={key} type="button" aria-pressed={view === key} onClick={() => setSelection(key)}>
            {label}<strong>{data?.[key].total ?? "—"}</strong>
          </button>)}
      </div>
      {failed && <div className="watch-message" role="alert">
        {data ? "Pembaruan gagal. Data terakhir masih ditampilkan." : "Insiden gagal dimuat."}
        <button type="button" onClick={() => setRetry(n => n + 1)}>Coba lagi</button>
      </div>}
      {!failed && !data && <ContentState compact kind="loading" title="Memuat insiden…" />}
      {page && <>
        {page.total === 0 && <p className="watch-message">
          {view === "active" ? "Tidak ada insiden aktif." : "Tidak ada insiden baru dalam 24 jam terakhir."}
        </p>}
        {page.incidents.map(item =>
          <a className="watch-record" key={item.incident_id} href={`/incidents/${item.incident_id}`}
            onClick={event => {
              if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey || event.button !== 0) return;
              event.preventDefault();
              onIncident(item.incident_id);
            }}>
            <span className="watch-state" data-resolved={item.resolved}>
              {item.resolved ? "Pulih" : item.acknowledged_at ? "Diakui" : "Aktif"}
            </span>
            <strong>{item.domain}</strong>
            <span>{failureLabels[item.failure_kind] ?? "Belum diklasifikasi"}</span>
            <span>{severityLabels[item.severity] ?? "—"}</span>
            <time dateTime={item.opened_at}>{stamp.format(Date.parse(item.opened_at))} WIB</time>
            <ArrowUpRight size={16} aria-label="Detail insiden" />
          </a>)}
        <footer><span>{page.total > page.incidents.length && `${page.incidents.length} terbaru dari ${page.total} · `}Waktu konfirmasi (WIB)</span>
          <span>Per {stamp.format(Date.parse(data.to))} WIB</span></footer>
      </>}
    </section>}
  </>;
}
