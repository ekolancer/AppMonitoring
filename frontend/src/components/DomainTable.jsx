import { HealthBadge, StatusBadge } from "@/components/StatusBadge";
import { LockKeyhole } from "lucide-react";
import { useLayoutEffect, useMemo, useRef, useState } from "react";
import { ChevronLeft, ChevronRight, ChevronsLeft, ChevronsRight, Ellipsis, LoaderCircle, Star } from "lucide-react";
import { domainHealth } from "../lib/helpers";
import { sslStatus } from "../lib/dashboard-summary";
import { PAGE_SIZE, tableTarget } from "../lib/table-navigation";
import { DomainLatency } from "./DomainLatency";
import "./domain-table.css";

const headers = ["Favorit", "Domain", "Kesehatan", "HTTP", "Latensi", "Tren", "SSL", "Umur data", "Aksi"];
const sslLabels = { critical: "Kritis", invalid: "Tidak valid", warning: "Peringatan", valid: "Valid", unknown: "Tidak diketahui" };
const latency = new Intl.NumberFormat("id-ID", { maximumFractionDigits: 1 });

export function DomainTable({ groups, onSelect, onFavorite, saving, onActions, warnDays, criticalDays }) {
  const rows = useMemo(() => groups.flatMap(group =>
    group.entries.map(entry => ({ entry, label: group.label }))), [groups]);
  const [cursor, setCursor] = useState(null);
  const active = Math.max(0, rows.findIndex(row => row.entry.domain === cursor));
  const start = Math.floor(active / PAGE_SIZE) * PAGE_SIZE;
  const end = Math.min(rows.length, start + PAGE_SIZE);
  const body = useRef(null);
  const pending = useRef(null);

  function move(index, column = 1) {
    if (index === active) {
      const row = body.current.querySelector(`[aria-rowindex="${index + 2}"]`);
      row?.querySelectorAll("button")[column]?.focus();
      return;
    }
    pending.current = column;
    setCursor(rows[index].entry.domain);
  }

  useLayoutEffect(() => {
    const row = body.current.querySelector(`[aria-rowindex="${active + 2}"]`);
    if (pending.current != null) {
      row?.querySelectorAll("button")[pending.current]?.focus({ preventScroll: true });
      pending.current = null;
    }
    // A favorite may move to another page while the focused button stays mounted.
    if (row?.contains(document.activeElement)) row.scrollIntoView({ block: "nearest" });
  }, [active]);

  function handleKey(event, index) {
    if (event.altKey || event.shiftKey) return;
    const column = [...event.currentTarget.querySelectorAll("button")].indexOf(event.target);
    if (column < 0) return;
    const next = tableTarget(event.key, index, rows.length, column, event.ctrlKey || event.metaKey);
    if (!next) return;
    event.preventDefault();
    move(next.index, next.column);
  }

  return <section className="fleet-table" aria-label="Tabel ringkas domain">
    {rows.length > PAGE_SIZE && <div className="fleet-tools">
      <span role="status">{start + 1}–{end} dari {rows.length} domain</span>
      <nav aria-label="Halaman tabel domain">
        <button aria-label="Halaman pertama" disabled={!start} onClick={() => move(0)}><ChevronsLeft /></button>
        <button aria-label="Halaman sebelumnya" disabled={!start} onClick={() => move(start - PAGE_SIZE)}><ChevronLeft /></button>
        <span>{start / PAGE_SIZE + 1} / {Math.ceil(rows.length / PAGE_SIZE)}</span>
        <button aria-label="Halaman berikutnya" disabled={end === rows.length} onClick={() => move(end)}><ChevronRight /></button>
        <button aria-label="Halaman terakhir" disabled={end === rows.length}
          onClick={() => move(Math.floor((rows.length - 1) / PAGE_SIZE) * PAGE_SIZE)}><ChevronsRight /></button>
      </nav>
    </div>}
    <p className="sr-only" id="fleet-keys">Panah atas/bawah untuk baris, kiri/kanan untuk aksi. Page Up/Down untuk halaman. Ctrl + Home/End ke awal atau akhir tabel.</p>
    <div className="fleet-scroll" role="table" ref={body} aria-label="Monitoring domain" aria-describedby="fleet-keys"
      aria-rowcount={rows.length + 1}>
      <div className="fleet-head" role="row" aria-rowindex={1}>
        {headers.map(label => <span key={label} role="columnheader">{label}</span>)}
      </div>
      {rows.slice(start, end).map(({ entry, label }, offset) => {
        const index = start + offset;
        const tabIndex = active === index ? 0 : -1;
        const health = domainHealth(entry);
        const ssl = sslStatus(entry, warnDays, criticalDays);
        const domain = entry.domain;
        const busy = saving.has(domain);
        const ms = entry.http?.latency_ms;
        return <div role="row" aria-rowindex={index + 2} className="fleet-row" key={domain}
          onFocus={() => setCursor(domain)} onKeyDown={event => handleKey(event, index)}>
          <div role="cell" className="ft-pin">
            <button id={`favorite-${domain}`} tabIndex={tabIndex} aria-label={`Favorit ${domain}`}
              aria-pressed={entry.favorite} aria-busy={busy} aria-disabled={busy}
              onClick={event => { if (!busy) onFavorite(entry, event.currentTarget); }}>
              {busy ? <LoaderCircle className="motion-safe:animate-spin" /> : <Star fill={entry.favorite ? "currentColor" : "none"} />}
            </button>
          </div>
          <div role="rowheader" className="ft-name">
            <button tabIndex={tabIndex} onClick={() => onSelect(domain)}>{domain}</button>
            {label && <small>{label}</small>}
          </div>
          <span role="cell" className="ft-state"><HealthBadge compact health={health} /></span>
          <span role="cell" className="ft-http"><small>HTTP </small>{entry.http?.status_code ?? "—"}</span>
          <span role="cell" className="ft-ms"><small>Latensi </small>{Number.isFinite(ms) ? latency.format(ms) + " ms" : "—"}</span>
          <div role="cell" className="ft-chart">
            <DomainLatency samples={entry.latency_samples} interval={entry.interval}
              paused={entry.monitoring_paused} stale={entry.observationState === "stale"} />
          </div>
          <span role="cell" className="ft-ssl" data-ssl={ssl} data-tip-detail="" tabIndex={tabIndex} data-noc-tip={sslLabels[ssl]}>
            <StatusBadge compact icon={LockKeyhole} tone={({ valid: "ok", warning: "info", critical: "bad", invalid: "bad" })[ssl]}>
              <span className="sr-only">SSL {["valid", "warning", "critical"].includes(ssl) ? sslLabels[ssl] : ""} </span>{ssl === "valid" || ssl === "warning" || ssl === "critical" ? entry.ssl.days_remaining + " hari" : sslLabels[ssl]}
            </StatusBadge>
          </span>
          <span role="cell" className="ft-age">{entry.refreshFailed ? "Gagal refresh · " : ""}{entry.ageLabel}</span>
          <div role="cell" className="ft-menu">
            <button tabIndex={tabIndex} aria-label={`Aksi cepat ${domain}`} aria-haspopup="dialog"
              onClick={event => onActions({ domain, trigger: event.currentTarget })}><Ellipsis /></button>
          </div>
        </div>;
      })}
    </div>
  </section>;
}
