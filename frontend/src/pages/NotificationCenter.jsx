import {
  Activity,
  Bell,
  CircleCheck,
  Clock,
  FileText,
  Radio,
  ShieldAlert,
  TriangleAlert,
} from "lucide-react";
import { IncidentChoice, IncidentDate } from "./IncidentFilters";
import { useEffect, useRef, useState } from "react";
import { api } from "../lib/api";
import { fmtDt } from "../lib/helpers";
import { wibTimestamp } from "../lib/period";

const eventIcons = {
  offline: TriangleAlert,
  recovery: CircleCheck,
  downtime_reminder: Clock,
  latency: Activity,
  flapping: Radio,
  ssl_digest: ShieldAlert,
  daily_summary: FileText,
  weekly_summary: FileText,
  monthly_summary: FileText,
  monthly_sla_pdf: FileText,
};

const PAGE_SIZE = 25;
const EMPTY_FILTERS = {
  domain: "",
  severity: "",
  incidentStatus: "",
  read: "",
  from: "",
  to: "",
};
const incidentStatuses = {
  open: "Belum pulih",
  resolved: "Pulih",
  unlinked: "Tanpa insiden tertaut",
};

export function NotificationCenter({
  active,
  unread,
  notificationRequest,
  eventLabels,
  severityLabels,
  revision,
}) {
  const heading = useRef(null);
  useEffect(() => {
    if (!active || !notificationRequest) return;
    heading.current.focus({ preventScroll: true });
    heading.current.scrollIntoView({ block: "start" });
  }, [notificationRequest, active]);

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
    api
      .getNotifications({
        domain: filters.domain.trim() || undefined,
        severity: filters.severity || undefined,
        incidentStatus: filters.incidentStatus || undefined,
        read: filters.read === "" ? undefined : filters.read === "true",
        from: wibTimestamp(filters.from),
        to: wibTimestamp(filters.to),
        offset,
        limit: PAGE_SIZE,
        signal: controller.signal,
      })
      .then((page) => {
        if (controller.signal.aborted) return;
        if (offset && offset >= page.total) {
          setOffset(
            Math.max(0, Math.floor((page.total - 1) / PAGE_SIZE) * PAGE_SIZE),
          );
        } else {
          setData(page);
        }
      })
      .catch((failure) => {
        if (!controller.signal.aborted) setError(failure.message);
      });
    return () => controller.abort();
  }, [filters, offset, refresh, revision, notificationRequest]);

  function change(event) {
    const { name, value } = event.target;
    setDraft((previous) => ({ ...previous, [name]: value }));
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
      setRefresh((value) => value + 1);
    } catch (failure) {
      setActionError(failure.message);
    } finally {
      inFlight.current = false;
      setBusy(null);
    }
  }

  return (
    <section
      id="notification-center"
      className="inc-panel"
      aria-labelledby="inc-notification-title"
    >
      <header className="inc-panel-heading">
        <h2 ref={heading} tabIndex={-1} id="inc-notification-title">
          Pusat notifikasi
        </h2>
        <div className="inc-unread" data-stale={unread.stale}>
          <span role="status">Semua domain · {unread.label}</span>
          {unread.stale && (
            <button className="inc-button" onClick={unread.reload}>
              Coba lagi
            </button>
          )}
        </div>
      </header>
      <form className="inc-filters inc-notification-filters" onSubmit={submit}>
        <label className="inc-select-filter">
          Domain
          <input
            name="domain"
            placeholder="Semua domain"
            maxLength={253}
            value={draft.domain}
            onChange={change}
          />
        </label>
        <IncidentChoice
          name="severity"
          label="Severity"
          empty="Semua tingkat"
          options={{ ...severityLabels, info: "Informasi" }}
          value={draft.severity}
          onChange={change}
        />
        <IncidentChoice
          name="incidentStatus"
          label="Status gangguan"
          empty="Semua status"
          options={incidentStatuses}
          value={draft.incidentStatus}
          onChange={change}
        />
        <fieldset className="inc-time-filter">
          <legend className="sr-only">Waktu notifikasi (WIB)</legend>
          <IncidentDate
            label="Mulai · WIB"
            name="from"
            value={draft.from}
            invalid={Boolean(invalidRange)}
            onChange={change}
          />
          <IncidentDate
            label="Sebelum · WIB"
            name="to"
            value={draft.to}
            invalid={Boolean(invalidRange)}
            onChange={change}
          />
        </fieldset>
        <fieldset className="inc-status-filter inc-read">
          <legend className="sr-only">Status baca</legend>
          <div>
            {[
              ["", "Semua"],
              ["false", "Belum dibaca"],
              ["true", "Dibaca"],
            ].map(([value, label]) => (
              <label key={value}>
                <input
                  type="radio"
                  className="sr-only"
                  name="read"
                  value={value}
                  checked={draft.read === value}
                  onChange={change}
                />
                <span>{label}</span>
              </label>
            ))}
          </div>
        </fieldset>
        <button
          className="inc-button"
          type="submit"
          disabled={Boolean(invalidRange)}
        >
          Terapkan filter
        </button>
      </form>
      {invalidRange && (
        <p role="alert" className="inc-error">
          Waktu akhir harus setelah waktu mulai.
        </p>
      )}
      {actionError && (
        <p role="alert" className="inc-error">
          {actionError}
        </p>
      )}
      {error ? (
        <p role="alert" className="inc-error">
          Notifikasi gagal dimuat. {error}{" "}
          <button
            className="inc-button"
            onClick={() => setRefresh((value) => value + 1)}
          >
            Coba lagi
          </button>
        </p>
      ) : data == null ? (
        <p role="status" className="nt-placeholder">
          <Clock size={18} />
          Memuat notifikasi…
        </p>
      ) : !data.items.length ? (
        <p role="status" className="nt-placeholder">
          <Bell size={18} />
          Tidak ada notifikasi untuk filter ini.
        </p>
      ) : (
        <ul className="inc-list inc-notification-list">
          {data.items.map((item) => {
            const Icon = eventIcons[item.event_type] ?? Bell;
            return (
              <li
                key={item.id}
                data-unread={!item.read_at}
                data-severity={item.severity}
              >
                <div className="nt-event">
                  <Icon size={18} aria-hidden="true" />
                  <div>
                    <h3>{eventLabels[item.event_type] ?? item.event_type}</h3>
                    <span>{item.domain}</span>
                  </div>
                </div>
                <div className="nt-meta">
                  <time dateTime={item.created_at}>
                    {fmtDt(item.created_at)} WIB
                  </time>
                  <strong>
                    {severityLabels[item.severity] ?? "Informasi"}
                  </strong>
                  <span>{incidentStatuses[item.incident_status]}</span>
                </div>
                {item.incidents.length > 0 && (
                  <ul
                    className="inc-notification-links"
                    aria-label="Insiden terkait"
                  >
                    {item.incidents.map((incident) => (
                      <li key={incident.incident_id}>
                        <a
                          className="inc-domain-link"
                          href={`/incidents/${incident.incident_id}`}
                        >
                          Insiden {incident.domain}
                        </a>
                      </li>
                    ))}
                  </ul>
                )}
                <div className="nt-actions">
                  <strong>
                    {item.read_at ? "Sudah dibaca" : "Belum dibaca"}
                  </strong>
                  <button
                    className="inc-button"
                    type="button"
                    disabled={busy !== null}
                    onClick={() => toggle(item)}
                  >
                    {busy === item.id
                      ? "Menyimpan…"
                      : item.read_at
                        ? "Tandai belum dibaca"
                        : "Tandai dibaca"}
                  </button>
                </div>
              </li>
            );
          })}
        </ul>
      )}
      <footer className="inc-pagination">
        <span>
          Halaman {Math.floor(offset / PAGE_SIZE) + 1}
          {data ? ` · ${data.total} notifikasi` : ""}
        </span>
        <div>
          <button
            className="inc-button"
            type="button"
            disabled={!data || !offset}
            onClick={() => setOffset(offset - PAGE_SIZE)}
          >
            Sebelumnya
          </button>
          <button
            className="inc-button"
            type="button"
            disabled={
              !data ||
              offset + PAGE_SIZE >= data.total ||
              offset + PAGE_SIZE > 100000
            }
            onClick={() => setOffset(offset + PAGE_SIZE)}
          >
            Berikutnya
          </button>
        </div>
      </footer>
    </section>
  );
}
