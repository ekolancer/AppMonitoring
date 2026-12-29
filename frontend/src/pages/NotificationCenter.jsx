import { useEffect, useRef, useState } from "react";
import { api } from "../lib/api";
import { fmtDt } from "../lib/helpers";
import { wibTimestamp } from "../lib/period";

const PAGE_SIZE = 25;
const EMPTY_FILTERS = { domain: "", severity: "", incidentStatus: "", read: "", from: "", to: "" };
const incidentStatuses = { open: "Belum pulih", resolved: "Pulih", unlinked: "Tanpa insiden tertaut" };

export function NotificationCenter({ unread, notificationRequest, eventLabels, severityLabels, revision }) {
  const heading = useRef(null);
  useEffect(() => {
    if (!notificationRequest) return;
    heading.current.focus({ preventScroll: true });
    heading.current.scrollIntoView({ block: "start" });
  }, [notificationRequest]);

  const [draft, setDraft] = useState(EMPTY_FILTERS);
  const [filters, setFilters] = useState(EMPTY_FILTERS);
  const [offset, setOffset] = useState(0);
  const [refresh, setRefresh] = useState(0);
  const [data, setData] = useState(null);
  const [error, setError] = useState(null);
  const [actionError, setActionError] = useState(null);
  const [busy, setBusy] = useState(null);
  const inFlight = useRef(false);
  const invalidRange = draft.from && draft.to && draft.from >= draft.to;

  useEffect(() => {
    const controller = new AbortController();
    setData(null);
    setError(null);
    api.getNotifications({
      domain: filters.domain.trim() || undefined, severity: filters.severity || undefined,
      incidentStatus: filters.incidentStatus || undefined,
      read: filters.read === "" ? undefined : filters.read === "true",
      from: wibTimestamp(filters.from), to: wibTimestamp(filters.to),
      offset, limit: PAGE_SIZE, signal: controller.signal,
    }).then(page => {
      if (controller.signal.aborted) return;
      if (offset && offset >= page.total) {
        setOffset(Math.max(0, Math.floor((page.total - 1) / PAGE_SIZE) * PAGE_SIZE));
      } else {
        setData(page);
      }
    }).catch(failure => {
      if (!controller.signal.aborted) setError(failure.message);
    });
    return () => controller.abort();
  }, [filters, offset, refresh, revision, notificationRequest]);

  function change(event) {
    const { name, value } = event.target;
    setDraft(previous => ({ ...previous, [name]: value }));
  }

  function submit(event) {
    event.preventDefault();
    if (invalidRange) return;
    setFilters({ ...draft });
    setOffset(0);
    setActionError(null);
  }

  async function toggle(item) {
    if (inFlight.current) return;
    inFlight.current = true;
    setBusy(item.id);
    setActionError(null);
    try {
      await api.setNotificationRead(item.id, !item.read_at);
      unread.reload();
      setRefresh(value => value + 1);
    } catch (failure) {
      setActionError(failure.message);
    } finally {
      inFlight.current = false;
      setBusy(null);
    }
  }

  return (
    <section id="notification-center" className="inc-panel" aria-labelledby="inc-notification-title">
      <header className="inc-panel-heading">
        <h2 ref={heading} tabIndex={-1} id="inc-notification-title">Pusat notifikasi</h2>
        <div className="inc-unread">
          <span role="status">Semua domain · {unread.label}</span>
          {unread.stale && <button className="inc-button" onClick={unread.reload}>Coba lagi</button>}
        </div>
      </header>
      <form className="inc-filters inc-notification-filters" onSubmit={submit}>
        <label className="inc-select-filter">Domain
          <input name="domain" placeholder="Semua domain" maxLength={253} value={draft.domain} onChange={change} />
        </label>
        <label className="inc-select-filter">Severity
          <select name="severity" value={draft.severity} onChange={change}>
            <option value="">Semua tingkat</option>
            {Object.entries(severityLabels).map(([value, label]) => <option key={value} value={value}>{label}</option>)}
            <option value="info">Informasi</option>
          </select>
        </label>
        <label className="inc-select-filter">Status gangguan
          <select name="incidentStatus" value={draft.incidentStatus} onChange={change}>
            <option value="">Semua status</option>
            {Object.entries(incidentStatuses).map(([value, label]) => <option key={value} value={value}>{label}</option>)}
          </select>
        </label>
        <fieldset className="inc-status-filter inc-read">
          <legend>Status baca</legend>
          <div>{[["", "Semua"], ["false", "Belum dibaca"], ["true", "Dibaca"]].map(([value, label]) =>
            <label key={value}>
              <input type="radio" className="sr-only" name="read" value={value} checked={draft.read === value} onChange={change} />
              <span>{label}</span>
            </label>)}</div>
        </fieldset>
        <fieldset className="inc-time-filter">
          <legend>Waktu notifikasi (WIB)</legend>
          <label>Mulai<input type="datetime-local" name="from" value={draft.from} onChange={change} /></label>
          <label>Sebelum<input type="datetime-local" name="to" value={draft.to} onChange={change} /></label>
        </fieldset>
        <button className="inc-button" type="submit" disabled={Boolean(invalidRange)}>Terapkan filter</button>
      </form>
      {invalidRange && <p role="alert" className="inc-error">Waktu akhir harus setelah waktu mulai.</p>}
      {actionError && <p role="alert" className="inc-error">{actionError}</p>}
      {error ? <p role="alert" className="inc-error">Notifikasi gagal dimuat. {error}</p>
        : data == null ? <p role="status" className="inc-muted">Memuat notifikasi…</p>
          : !data.items.length ? <p className="inc-muted">Tidak ada notifikasi untuk filter ini.</p>
            : <ul className="inc-list inc-notification-list">{data.items.map(item => (
              <li key={item.id} data-unread={!item.read_at}>
                <div className="inc-row-heading">
                  <h3>{eventLabels[item.event_type]} · {item.domain}</h3>
                  <strong>{item.read_at ? "Sudah dibaca" : "Belum dibaca"}</strong>
                </div>
                <p className="inc-muted">
                  <time dateTime={item.created_at}>{fmtDt(item.created_at)} WIB</time>
                  {" · "}{severityLabels[item.severity] ?? "Informasi"}{" · "}{incidentStatuses[item.incident_status]}
                </p>
                {item.incidents.length > 0 && <ul className="inc-notification-links" aria-label="Insiden terkait">
                  {item.incidents.map(incident => <li key={incident.incident_id}>
                    <a className="inc-domain-link" href={`/incidents/${incident.incident_id}`}>Insiden {incident.domain}</a>
                  </li>)}
                </ul>}
                <div className="inc-row-actions">
                  <button className="inc-button" type="button" disabled={busy !== null} onClick={() => toggle(item)}>
                    {busy === item.id ? "Menyimpan…" : item.read_at ? "Tandai belum dibaca" : "Tandai dibaca"}
                  </button>
                </div>
              </li>
            ))}</ul>}
      <footer className="inc-pagination">
        <span>Halaman {Math.floor(offset / PAGE_SIZE) + 1}{data ? ` · ${data.total} notifikasi` : ""}</span>
        <div>
          <button className="inc-button" type="button" disabled={!data || !offset}
            onClick={() => setOffset(offset - PAGE_SIZE)}>Sebelumnya</button>
          <button className="inc-button" type="button" disabled={!data || offset + PAGE_SIZE >= data.total || offset + PAGE_SIZE > 100000}
            onClick={() => setOffset(offset + PAGE_SIZE)}>Berikutnya</button>
        </div>
      </footer>
    </section>
  );
}
