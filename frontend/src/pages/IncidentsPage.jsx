import { PageScope } from "../components/PageScope";
import { Bell as HeaderIcon } from "lucide-react";
import { DeliveryBadge, StatusBadge } from "@/components/StatusBadge";
import { RefreshCw as RepeatIcon, Clock as AckIcon } from "lucide-react";
import { ContentState } from "@/components/ContentState";
import { TablePager } from "@/components/TablePager";
import { Activity as OverlayIcon } from "lucide-react";
import { IncidentChoice, IncidentDate, IncidentSelect } from "./IncidentFilters";
import { severityLabels, failureLabels } from "../lib/incident-labels.js";
import { useEffect, useId, useRef, useState } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import { AlertTriangle, Bell, Clock3, Radio, SlidersHorizontal, RefreshCw, Search } from "lucide-react";
import { ScrollArea } from "@/components/ui/scroll-area";
import { api } from "../lib/api";
import { saveDownload } from "../lib/download";
import { useRole } from "../context/AuthContext";
import { fmtDt, fmtSecs } from "../lib/helpers";
import { wibTimestamp } from "../lib/period";
import { NotificationCenter } from "./NotificationCenter";
import { MaintenancePanel } from "./MaintenancePanel";
import { DeliveryHistory } from "./DeliveryHistory";
import "./incidents.css";
import "./noc-dashboard.css";
import "./noc-incidents.css";

const PAGE_SIZE = 25;
const filters = [["all", "Semua"], ["open", "Belum pulih"], ["acknowledged", "Diakui"], ["resolved", "Pulih"]];
const deliveryStatuses = {
  cancelled: { label: "Dibatalkan", color: "neutral" },
  grouped: { label: "Dikelompokkan", color: "neutral" },
  failed: { label: "Gagal", color: "danger" },
  pending: { label: "Menunggu", color: "warning" },
  sent: { label: "Terkirim", color: "success" },
};
const eventLabels = { offline: "Gangguan HTTP", recovery: "Pemulihan", downtime_reminder: "Pengingat downtime",
  latency: "Latensi", flapping: "Flapping", ssl_digest: "Pengingat SSL", daily_summary: "Ringkasan harian AppMon",
  weekly_summary: "Ringkasan mingguan AppMon", monthly_summary: "Ringkasan bulanan AppMon", monthly_sla_pdf: "Laporan SLA bulanan (PDF)" };


function SummaryMetric({ icon: Icon, label, value, unit, tone, meter, children }) {
  return (
    <div className="inc-summary-metric" data-tone={tone}>
      <dt>{label}<span className="inc-summary-icon"><Icon size={17} aria-hidden="true" /></span></dt>
      <dd>
        <div className="inc-summary-value">
          <strong>{value}</strong>
          {unit && <span>{unit}</span>}
          {meter}
        </div>
        <div className="inc-summary-detail">{children}</div>
      </dd>
    </div>
  );
}

function OperationsSummary({ data, outbox, errors }) {
  const open = data?.incidents.filter(item => !item.resolved);
  const firstOpen = open?.[0];
  const failed = outbox?.items?.find(item => item.status === "failed");
  const failedCount = outbox?.counts?.failed;
  const delivery = outbox?.delivery_enabled;
  return (
    <dl className="inc-summary" aria-label="Ringkasan operasional">
      <SummaryMetric icon={AlertTriangle} label="Insiden terbuka" value={open?.length ?? "—"}
        unit={data ? "di halaman ini" : undefined} tone={open?.length > 0 ? "danger" : "neutral"}>
        {firstOpen ? <>
          <b>{firstOpen.domain}</b>
          <span>{firstOpen.trigger_reason === "HTTP unavailable" ? "HTTP tidak tersedia" : firstOpen.trigger_reason}</span>
        </> : <span>{data ? "Tidak ada insiden terbuka" : errors.incidents ? "Gagal dimuat" : "Memuat data"}</span>}
      </SummaryMetric>
      <SummaryMetric icon={Bell} label="Notifikasi gagal" value={failedCount ?? "—"}
        tone={failedCount > 0 ? "warning" : "neutral"}>
        {failed ? <>
          <b>#{failed.id} · {eventLabels[failed.event_type] ?? failed.event_type ?? "Event"}</b>
          <span>{failed.attempts} percobaan</span>
        </> : <span>{outbox ? (failedCount > 0 ? "Tidak ada di daftar terbaru" : "Tidak ada notifikasi gagal")
          : errors.outbox ? "Gagal dimuat" : "Memuat data"}</span>}
      </SummaryMetric>
      <SummaryMetric icon={Radio} label="Pengiriman"
        meter={outbox && <div className="inc-queue-bar" aria-hidden="true">
          {Object.entries(outbox.counts ?? {}).filter(([, count]) => count > 0).map(([key, count]) => (
            <span key={key} data-tone={deliveryStatuses[key]?.color ?? "neutral"} style={{ flexGrow: count }} />
          ))}
        </div>}
        value={outbox ? (delivery ? "Aktif" : "Nonaktif") : "—"}
        tone={outbox ? (delivery ? "success" : "warning") : "neutral"}>
        {outbox ? <>
          <b className="inc-summary-count" data-tone="warning">{outbox.counts?.pending ?? 0} menunggu</b>
          <b className="inc-summary-count" data-tone="success">{outbox.counts?.sent ?? 0} terkirim</b>
          <span className="inc-summary-held">{outbox.held_import} event impor ditahan</span>
        </> : <span>{errors.outbox ? "Gagal dimuat" : "Memuat data"}</span>}
      </SummaryMetric>
    </dl>
  );
}

const criticalityLabels = { critical: "Kritis", high: "Tinggi", normal: "Normal", low: "Rendah" };

const changeMarkerLabels = {
  deployment: "Deployment",
  rollback: "Rollback",
  configuration: "Perubahan konfigurasi",
};

const timelineLabels = {
  observation: "Observasi rutin",
  confirmed: "Insiden terkonfirmasi",
  acknowledged: "Insiden diakui",
  recovered: "Insiden pulih",
  alert: "Alert",
  note: "Catatan investigasi",
  corrective_action: "Tindakan korektif",
  severity_changed: "Severity berubah",
};

function timelineDetail({ kind, details }) {
  if (kind === "observation") {
    const outcome = details.online === true ? "Sukses" : details.online === false ? "Gagal" : "Tidak diketahui";
    return details.status_code == null ? outcome : `${outcome} · HTTP ${details.status_code}`;
  }
  if (kind === "acknowledged") return details.actor;
  if (kind === "note" || kind === "corrective_action" || kind === "change_marker") return details.author;
  if (kind === "severity_changed") {
    const change = `${severityLabels[details.previous_severity]} → ${severityLabels[details.severity]}`;
    const criticality = details.domain_criticality
      ? `Kritikalitas ${criticalityLabels[details.domain_criticality].toLowerCase()}` : null;
    return [change, failureLabels[details.failure_kind], criticality].filter(Boolean).join(" · ");
  }
  if (kind === "alert") {
    const status = deliveryStatuses[details.status]?.label ?? (details.status === "sending" ? "Sedang dikirim" : null);
    return [eventLabels[details.type], status].filter(Boolean).join(" · ");
  }
  return null;
}

const MAX_INVESTIGATION_BYTES = 4000;

function InvestigationNoteForm({ incidentId, onSaved, timelineLoading }) {
  const [body, setBody] = useState("");
  const [saving, setSaving] = useState(false);
  const [feedback, setFeedback] = useState(null);
  const inFlight = useRef(false);
  const inputId = useId();
  const bytes = new TextEncoder().encode(body.trim()).length;

  async function submit(event) {
    event.preventDefault();
    if (!bytes || bytes > MAX_INVESTIGATION_BYTES || timelineLoading || inFlight.current) return;
    inFlight.current = true;
    setSaving(true);
    setFeedback(null);
    try {
      const note = await api.addIncidentNote(incidentId, body);
      setBody("");
      setFeedback({ text: `Catatan disimpan oleh ${note.author} · ${fmtDt(note.created_at)} WIB` });
      onSaved();
    } catch (error) {
      setFeedback({ text: error.message, failed: true });
    } finally {
      inFlight.current = false;
      setSaving(false);
    }
  }

  return (
    <form className="inc-note-form" onSubmit={submit}>
      <label htmlFor={inputId}>Catatan investigasi</label>
      <textarea id={inputId} value={body} maxLength={MAX_INVESTIGATION_BYTES} rows={3} required
        aria-describedby={`${inputId}-limit`} disabled={saving} onChange={event => setBody(event.target.value)} />
      <small id={`${inputId}-limit`} className={bytes > MAX_INVESTIGATION_BYTES ? "inc-error" : "inc-muted"}>
        {bytes} / {MAX_INVESTIGATION_BYTES} byte
      </small>
      <button type="submit" className="inc-button" disabled={saving || timelineLoading || !bytes || bytes > MAX_INVESTIGATION_BYTES}>
        {saving ? "Menyimpan…" : "Tambah catatan"}
      </button>
      {feedback && <p role={feedback.failed ? "alert" : "status"} className={feedback.failed ? "inc-error" : "inc-success"}>
        {feedback.text}
      </p>}
    </form>
  );
}

function CorrectiveActionForm({ incidentId, onSaved, timelineLoading }) {
  const [details, setDetails] = useState({ action: "", outcome: "" });
  const [saving, setSaving] = useState(false);
  const [feedback, setFeedback] = useState(null);
  const inFlight = useRef(false);
  const inputId = useId();
  const fields = [["action", "Tindakan"], ["outcome", "Hasil"]];
  const lengths = Object.fromEntries(fields.map(([key]) =>
    [key, new TextEncoder().encode(details[key].trim()).length]));
  const valid = fields.every(([key]) => lengths[key] > 0 && lengths[key] <= MAX_INVESTIGATION_BYTES);

  async function submit(event) {
    event.preventDefault();
    if (inFlight.current || timelineLoading || !valid) return;
    inFlight.current = true;
    setSaving(true);
    setFeedback(null);
    try {
      await api.addIncidentCorrectiveAction(incidentId, details);
      setDetails({ action: "", outcome: "" });
      setFeedback({ text: "Tindakan korektif dan hasilnya tersimpan." });
      onSaved();
    } catch (error) {
      setFeedback({ text: error.message, failed: true });
    } finally {
      inFlight.current = false;
      setSaving(false);
    }
  }

  return <details className="inc-maintenance">
    <summary>Catat tindakan korektif</summary>
    <form className="inc-note-form" onSubmit={submit}>
      {fields.map(([key, label]) => (
        <div className="inc-note-form-field" key={key}>
          <label htmlFor={`${inputId}-${key}`}>{label}</label>
          <textarea id={`${inputId}-${key}`} value={details[key]} rows={3} required
            maxLength={MAX_INVESTIGATION_BYTES} disabled={saving}
            aria-describedby={`${inputId}-${key}-limit`}
            onChange={event => setDetails({ ...details, [key]: event.target.value })} />
          <small id={`${inputId}-${key}-limit`} className={lengths[key] > MAX_INVESTIGATION_BYTES ? "inc-error" : "inc-muted"}>
            {lengths[key]} / {MAX_INVESTIGATION_BYTES} byte
          </small>
        </div>
      ))}
      <button className="inc-button" type="submit" disabled={saving || timelineLoading || !valid}>
        {saving ? "Menyimpan…" : "Simpan tindakan dan hasil"}
      </button>
      {feedback && <p role={feedback.failed ? "alert" : "status"} className={feedback.failed ? "inc-error" : "inc-success"}>
        {feedback.text}
      </p>}
    </form>
  </details>;
}

function ChangeMarkerForm({ incidentId, onSaved, timelineLoading }) {
  const [occurredAt, setOccurredAt] = useState("");
  const [kind, setKind] = useState("");
  const [saving, setSaving] = useState(false);
  const [feedback, setFeedback] = useState(null);
  const inFlight = useRef(false);

  async function submit(event) {
    event.preventDefault();
    if (inFlight.current || timelineLoading || !kind) return;
    const form = event.currentTarget;
    const fields = new FormData(form);
    inFlight.current = true;
    setSaving(true);
    setFeedback(null);
    try {
      await api.addIncidentChangeMarker(incidentId, {
        change_kind: kind,
        version: fields.get("version"),
        note: fields.get("note"),
        occurred_at: wibTimestamp(fields.get("occurredAt")),
      });
      form.reset();
      setKind("");
      setOccurredAt("");
      setFeedback({ text: "Penanda perubahan tersimpan." });
      onSaved();
    } catch (error) {
      setFeedback({ text: error.message, failed: true });
    } finally {
      inFlight.current = false;
      setSaving(false);
    }
  }

  return <details className="inc-maintenance">
    <summary>Tambah penanda perubahan</summary>
    <form className="inc-note-form" onSubmit={submit}>
      <label className="inc-note-form-field">Jenis perubahan
        <IncidentSelect name="kind" label="Jenis perubahan" required disabled={saving}
          value={kind} onChange={event => setKind(event.target.value)}
          placeholder="Pilih jenis" options={changeMarkerLabels} />
      </label>
      <label className="inc-note-form-field">Versi atau revisi
        <input name="version" required maxLength={128} disabled={saving} />
      </label>
      <div className="inc-note-form-field">
        <IncidentDate label="Waktu kejadian (WIB)" name="occurredAt" disabled={saving}
          value={occurredAt} onChange={event => setOccurredAt(event.target.value)} />
        <small className="inc-muted">Kosongkan untuk memakai waktu server saat disimpan.</small>
      </div>
      <label className="inc-note-form-field">Catatan
        <textarea name="note" rows={3} required maxLength={MAX_INVESTIGATION_BYTES} disabled={saving} />
      </label>
      <button type="submit" className="inc-button" disabled={saving || timelineLoading}>
        {saving ? "Menyimpan…" : "Simpan penanda"}
      </button>
      {feedback && <p role={feedback.failed ? "alert" : "status"} className={feedback.failed ? "inc-error" : "inc-success"}>
        {feedback.text}
      </p>}
    </form>
  </details>;
}

const rcaLabels = { suspected: "Dugaan awal", verified: "Terverifikasi" };

function IncidentRca({ incidentId, rca, revision, onSaved, onConflict }) {
  const [draft, setDraft] = useState(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState(null);
  const inFlight = useRef(false);
  const inputId = useId();
  const bytes = new TextEncoder().encode(draft?.body.trim() ?? "").length;

  function edit() {
    setError(null);
    setDraft({ revision, status: rca?.status ?? "suspected", body: rca?.body ?? "" });
  }

  async function save(event) {
    event.preventDefault();
    if (!draft || draft.revision !== revision || inFlight.current
      || (draft.status && (!bytes || bytes > MAX_INVESTIGATION_BYTES))) return;
    inFlight.current = true;
    setSaving(true);
    setError(null);
    try {
      const result = await api.updateIncidentRca(incidentId, {
        revision: draft.revision,
        rca: draft.status ? { status: draft.status, body: draft.body } : null,
      });
      onSaved(result);
      setDraft(null);
    } catch (failure) {
      if (failure.code === "INCIDENT_RCA_CONFLICT") {
        setError("RCA berubah. Tinjau versi terbaru sebelum menyimpan draf.");
        onConflict();
      } else {
        setError(failure.message);
      }
    } finally {
      inFlight.current = false;
      setSaving(false);
    }
  }

  return (
    <section className="inc-note-form" aria-labelledby={`${inputId}-heading`}>
      <h3 id={`${inputId}-heading`}>Analisis akar masalah (RCA)</h3>
      {rca ? <>
        <div><StatusBadge tone={rca.status === "verified" ? "success" : "warning"}>{rcaLabels[rca.status]}</StatusBadge></div>
        <span className="inc-note-body">{rca.body}</span>
        <small className="inc-muted">{rca.updated_by} · {fmtDt(rca.updated_at)} WIB</small>
      </> : <small className="inc-muted">Belum ada RCA.</small>}
      {draft ? <form className="inc-rca-form" onSubmit={save}>
        <label htmlFor={`${inputId}-status`}>Status RCA</label>
        <IncidentSelect id={`${inputId}-status`} label="Status RCA" value={draft.status} disabled={saving}
          empty="Kosongkan RCA" options={rcaLabels}
          onChange={event => setDraft({ ...draft, status: event.target.value })} />
        {draft.status && <>
          <label htmlFor={inputId}>Uraian RCA</label>
          <textarea id={inputId} value={draft.body} rows={3} maxLength={MAX_INVESTIGATION_BYTES} required
            disabled={saving} onChange={event => setDraft({ ...draft, body: event.target.value })}
            aria-describedby={`${inputId}-limit`} />
          <small id={`${inputId}-limit`} className={bytes > MAX_INVESTIGATION_BYTES ? "inc-error" : "inc-muted"}>
            {bytes} / {MAX_INVESTIGATION_BYTES} byte
          </small>
        </>}
        {error && <ContentState compact kind="error" title={error} />}
        <div className="inc-dialog-actions">
          <button className="inc-button" type="button" disabled={saving} onClick={() => setDraft(null)}>Batal</button>
          {draft.revision !== revision && <button className="inc-button" type="button" disabled={saving}
            onClick={() => { setDraft({ ...draft, revision }); setError(null); }}>Gunakan revisi terbaru</button>}
          <button className="inc-button" type="submit" disabled={saving || draft.revision !== revision
            || (draft.status && (!bytes || bytes > MAX_INVESTIGATION_BYTES))}>
            {saving ? "Menyimpan…" : "Simpan RCA"}
          </button>
        </div>
      </form> : <button type="button" className="inc-button" onClick={edit}>{rca ? "Edit RCA" : "Tambah RCA"}</button>}
    </section>
  );
}

function correlationReason(reason) {
  switch (reason.kind) {
    case "time": return reason.seconds === 0 ? "Waktu gagal pertama sama" : `Selisih waktu kejadian ${fmtSecs(reason.seconds)}`;
    case "error_code": return `Kode error sama · ${reason.value}`;
    case "failure_kind": return `Jenis kegagalan sama · ${failureLabels[reason.value]}`;
    case "http_status": return `Status HTTP sama · ${reason.value}`;
    case "observed_ip": return "IP yang diamati sama";
    case "category": return `Kategori layanan sama · ${reason.value}`;
    default: return null;
  }
}

function IncidentCorrelations({ incidentId }) {
  const [attempt, setAttempt] = useState(0);
  const [result, setResult] = useState(null);
  const [error, setError] = useState(null);
  useEffect(() => {
    if (!attempt) return;
    const controller = new AbortController();
    api.getIncidentCorrelations(incidentId, { signal: controller.signal }).then(value => {
      if (!controller.signal.aborted) setResult(value);
    }).catch(failure => {
      if (!controller.signal.aborted) setError(failure.message);
    });
    return () => controller.abort();
  }, [attempt, incidentId]);

  return (
    <details className="inc-correlations" onToggle={event => {
      if (event.currentTarget.open && !attempt) setAttempt(1);
    }}>
      <summary>Indikasi insiden terkait</summary>
      {error ? <p role="alert" className="inc-error">{error} <button type="button" className="inc-button"
        onClick={() => { setError(null); setAttempt(value => value + 1); }}>Coba lagi</button></p>
        : !result ? <ContentState compact kind="loading" title="Memuat indikasi…" />
          : result.candidates.length === 0 ? <ContentState compact kind="empty" title="Belum ada indikasi dari bukti yang tersedia." />
            : <>
              <p className="inc-muted">Kesamaan pada insiden lintas domain dalam ±{result.window_minutes} menit.</p>
              <ul className="inc-list inc-timeline">
                {result.candidates.map(candidate => <li key={candidate.incident_id}>
                  <strong>{candidate.domain}</strong>
                  <time className="inc-muted" dateTime={candidate.started_at}>{fmtDt(candidate.started_at)} WIB</time>
                  <ul className="inc-correlation-reasons">
                    {candidate.reasons.map(reason => <li key={reason.kind}>{correlationReason(reason)}</li>)}
                  </ul>
                </li>)}
              </ul>
            </>}
      {result?.truncated && <p className="inc-muted">Hasil dibatasi pada kandidat teratas.</p>}
    </details>
  );
}

function IncidentRecurrence({ incidentId }) {
  const [attempt, setAttempt] = useState(0);
  const [result, setResult] = useState(null);
  const [error, setError] = useState(null);

  useEffect(() => {
    if (!attempt) return;
    const controller = new AbortController();
    api.getIncidentRecurrence(incidentId, { signal: controller.signal }).then(value => {
      if (!controller.signal.aborted) setResult(value);
    }).catch(failure => {
      if (!controller.signal.aborted) setError(failure.message);
    });
    return () => controller.abort();
  }, [attempt, incidentId]);

  return (
    <details className="inc-correlations" onToggle={event => {
      if (event.currentTarget.open && !attempt) setAttempt(1);
    }}>
      <summary>Gangguan berulang</summary>
      {error ? <p role="alert" className="inc-error">{error} <button type="button" className="inc-button"
        onClick={() => { setError(null); setAttempt(value => value + 1); }}>Coba lagi</button></p>
        : !result ? <ContentState compact kind="loading" title="Memuat riwayat gangguan berulang…" />
          : !result.failure_kind ? <p className="inc-muted">Jenis kegagalan belum tercatat.</p>
          : <>
            <p className="inc-muted">Insiden {failureLabels[result.failure_kind] ?? result.failure_kind} pada domain ini
              dalam {result.window_hours} jam sebelum konfirmasi.</p>
            {result.previous_incidents.length === 0 ? <ContentState compact kind="empty" title="Belum ada insiden sebelumnya dalam periode ini." />
              : <ul className="inc-list inc-timeline">
                {result.previous_incidents.map(incident => <li key={incident.incident_id}>
                  <a className="inc-domain-link" href={`/incidents/${incident.incident_id}`}>
                    Insiden <time dateTime={incident.opened_at}>{fmtDt(incident.opened_at)} WIB</time>
                  </a>
                  <span className="inc-muted">Pulih {fmtDt(incident.resolved_at)} WIB</span>
                </li>)}
              </ul>}
            {result.truncated && <p className="inc-muted">Menampilkan {result.previous_incidents.length} insiden terakhir.</p>}
          </>}
    </details>
  );
}

const deploymentMetrics = [
  ["P50 latency", "p50_latency_ms", " ms"],
  ["P95 latency", "p95_latency_ms", " ms"],
  ["Availability", "availability_time_pct", "%"],
  ["Cakupan", "coverage_pct", "%"],
  ["Pemeriksaan gagal", "error_count", ""],
  ["Persentase pemeriksaan gagal", "error_rate_pct", "%"],
  ["Insiden baru", "started_incident_count", ""],
];

function DeploymentComparison({ incidentId, markerId }) {
  const [open, setOpen] = useState(false);
  const [hours, setHours] = useState(24);
  const [attempt, setAttempt] = useState(0);
  const [result, setResult] = useState(null);
  useEffect(() => {
    if (!open) return;
    const controller = new AbortController();
    api.compareIncidentDeployment(incidentId, markerId, hours, { signal: controller.signal }).then(data => {
      if (!controller.signal.aborted) setResult({ hours, attempt, data });
    }).catch(error => {
      if (!controller.signal.aborted) setResult({ hours, attempt, error: error.message });
    });
    return () => controller.abort();
  }, [incidentId, markerId, hours, attempt, open]);

  const current = result?.hours === hours && result.attempt === attempt ? result : null;
  const data = current?.data;
  const value = (number, unit = "") => number == null ? "—" :
    `${number.toLocaleString("id-ID", { maximumFractionDigits: 4 })}${unit}`;

  return <details onToggle={event => setOpen(event.currentTarget.open)}>
    <summary>Bandingkan sebelum dan sesudah deployment</summary>
    {open && <>
      <label className="inc-select-filter">Durasi per jendela
        <IncidentSelect label="Durasi per jendela" value={String(hours)}
          options={Object.fromEntries([1, 6, 24, 72, 168].map(hour => [hour, hour + " jam"]))}
          onChange={event => setHours(Number(event.target.value))} />
      </label>
      {current?.error ? <p role="alert" className="inc-error">{current.error} <button type="button"
        className="inc-button" onClick={() => setAttempt(value => value + 1)}>Coba lagi</button></p>
        : !data ? <ContentState compact kind="loading" title="Memuat perbandingan…" />
        : <>
          {data.window_shortened && <p className="inc-muted">Kedua jendela diperpendek karena waktu setelah deployment belum cukup.</p>}
          <p className="inc-muted">Sebelum {fmtDt(data.before.period_start)} – {fmtDt(data.before.period_end)} WIB<br />
            Sesudah {fmtDt(data.after.period_start)} – {fmtDt(data.after.period_end)} WIB</p>
          <p className="inc-muted">Sampel latency {data.before.latency_sample_count} / {data.after.latency_sample_count}.
            Pemeriksaan berstatus diketahui {data.before.total_checks} / {data.after.total_checks}.</p>
          {(data.before.completeness === "partial" || data.after.completeness === "partial") &&
            <p className="inc-muted">Sebagian riwayat dalam perbandingan belum lengkap.</p>}
          <div className="inc-table-scroll" role="region" aria-label="Perbandingan deployment" tabIndex={0}>
            <table className="inc-table table-metrics">
              <thead><tr><th scope="col">Metrik</th><th scope="col">Sebelum</th><th scope="col">Sesudah</th><th scope="col">Selisih</th></tr></thead>
              <tbody>{deploymentMetrics.map(([label,key,unit]) => <tr key={key}>
                <th scope="row">{label}</th><td>{value(data.before[key], unit)}</td>
                <td>{value(data.after[key], unit)}</td>
                <td>{value(data.changes[key]?.absolute, unit === "%" ? " pp" : unit)}</td>
              </tr>)}</tbody>
            </table>
          </div>
          <p className="inc-muted">Perubahan yang teramati dapat dipengaruhi faktor lain. Perbandingan ini tidak menetapkan penyebab.</p>
        </>}
    </>}
  </details>;
}

function IncidentTimeline({ incidentId, domain }) {
  const [page, setPage] = useState({ events: [], next_cursor: null });
  const [request, setRequest] = useState({ after: null });
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState(null);

  const [exporting, setExporting] = useState(false);
  const [exportError, setExportError] = useState(null);
  const exportRequest = useRef(null);

  useEffect(() => () => exportRequest.current?.abort(), [incidentId]);

  async function downloadReport() {
    if (exportRequest.current) return;
    const controller = new AbortController();
    exportRequest.current = controller;
    setExporting(true);
    setExportError(null);
    try {
      const report = await api.exportIncidentsPdf(incidentId, { signal: controller.signal });
      if (!controller.signal.aborted) saveDownload(report, `AppMon-Insiden-${incidentId}.pdf`);
    } catch (failure) {
      if (!controller.signal.aborted) {
        setExportError(failure.code === "REPORT_TOO_LARGE" ? "Timeline melebihi kapasitas satu PDF." : failure.message);
      }
    } finally {
      if (exportRequest.current === controller) exportRequest.current = null;
      if (!controller.signal.aborted) setExporting(false);
    }
  }

  useEffect(() => {
    const controller = new AbortController();
    api.getIncidentTimeline(incidentId, { after: request.after, signal: controller.signal })
      .then(result => {
        if (!controller.signal.aborted) {
          setPage(previous => ({
            ...result,
            ...(previous.rca_revision > result.rca_revision ? { rca: previous.rca, rca_revision: previous.rca_revision } : {}),
            events: request.after ? [...previous.events, ...result.events] : result.events,
          }));
        }
      })
      .catch(failure => { if (!controller.signal.aborted) setError(failure.message); })
      .finally(() => { if (!controller.signal.aborted) setLoading(false); });
    return () => controller.abort();
  }, [incidentId, request]);

  function load(after) {
    setError(null);
    setLoading(true);
    setRequest({ after });
  }

  function reloadTail() {
    if (!page.next_cursor) load(page.events.at(-1)?.id ?? null);
  }

  return (
    <>
      <Dialog.Title><OverlayIcon size={19} aria-hidden="true" />Timeline insiden</Dialog.Title>
      <Dialog.Description className="inc-dialog-target">{domain ?? page.domain ?? incidentId}</Dialog.Description>
      <div className="noc-investigation">
      <section className="noc-analysis">
      <h3>Investigasi</h3>
      <IncidentRecurrence key={incidentId} incidentId={incidentId} />
      <IncidentCorrelations key={`correlations-${incidentId}`} incidentId={incidentId} />
      {Number.isInteger(page.rca_revision) && <IncidentRca incidentId={incidentId} rca={page.rca}
        revision={page.rca_revision} onSaved={rca => setPage(previous =>
          previous.rca_revision > rca.rca_revision ? previous : { ...previous, ...rca })}
        onConflict={() => load(null)} />}
      <details><summary>Catatan investigasi</summary>
      <InvestigationNoteForm incidentId={incidentId} timelineLoading={loading} onSaved={reloadTail} />
      </details>
      <CorrectiveActionForm incidentId={incidentId} timelineLoading={loading} onSaved={reloadTail} />
      <ChangeMarkerForm incidentId={incidentId} timelineLoading={loading} onSaved={() => load(null)} />
      </section>
      <section className="noc-chronology">
      <h3>Kronologi · WIB</h3>
      <ol className="inc-list inc-timeline">
        {page.events.map(event => {
          const detail = timelineDetail(event);
          return <li key={event.id}>
            <time className="inc-muted" dateTime={event.at}>{fmtDt(event.at)} WIB</time>
            <strong>{event.kind === "change_marker" ? changeMarkerLabels[event.details.change_kind] : timelineLabels[event.kind]}</strong>
            {detail && <span>{detail}</span>}
            {event.kind === "change_marker" && <>
              <span className="inc-note-body">Versi {event.details.version}</span>
              <span className="inc-note-body">{event.details.note}</span>
              <small className="inc-muted">Dicatat {fmtDt(event.details.recorded_at)} WIB</small>
              {event.details.change_kind === "deployment" && event.details.marker_id &&
                <DeploymentComparison incidentId={incidentId} markerId={event.details.marker_id} />}
            </>}
            {event.kind === "note" && <span className="inc-note-body">{event.details.body}</span>}
            {event.kind === "corrective_action" && <dl className="inc-corrective-details">
              <dt>Tindakan</dt><dd className="inc-note-body">{event.details.action}</dd>
              <dt>Hasil</dt><dd className="inc-note-body">{event.details.outcome}</dd>
            </dl>}
          </li>;
        })}
      </ol>
      </section>
      </div>
      {loading && <ContentState compact kind="loading" title="Memuat timeline…" />}
      {error && <p className="inc-error" role="alert">{error}</p>}
      {exportError && <p className="inc-error" role="alert">{exportError}</p>}
      <div className="inc-dialog-actions">
        {error ? <button type="button" className="inc-button" onClick={() => load(request.after)}>Coba lagi</button>
          : page.next_cursor && <button type="button" className="inc-button" disabled={loading}
            onClick={() => load(page.next_cursor)}>Muat berikutnya</button>}
        <button type="button" className="inc-button" onClick={downloadReport} disabled={exporting || !page.incident_id}>
          {exporting ? "Menyiapkan PDF…" : "Unduh laporan PDF"}
        </button>
        <Dialog.Close className="inc-button">Tutup</Dialog.Close>
      </div>
    </>
  );
}

function IncidentTime({ label, value }) {
  const formatted = fmtDt(value);
  const split = formatted.match(/^(.+?),? (\d{2}[.:]\d{2})$/);
  return <td className="noc-event-time">
    <span className="noc-event-label">{label}</span>
    {split ? <><strong>{split[2]}</strong><small>{split[1]}</small></> : formatted}
  </td>;
}

function IncidentTable({ incidents, onSelect, busy, onAcknowledge }) {
  const maxDuration = Math.max(0, ...incidents.map(item => item.duration_seconds ?? 0));
  const scaleSeconds = Math.max(1800, Math.ceil(maxDuration / 1800) * 1800);
  return (
    <div className="inc-table-scroll noc-records" role="region" aria-label="Tabel insiden" tabIndex={0}>
      <table className="inc-table">
        <thead><tr>
          <th scope="col">Domain</th><th scope="col">Status</th>
          <th scope="col">Gagal awal</th><th scope="col">Konfirmasi</th><th scope="col">Pulih</th>
          <th scope="col"><span className="inc-duration-heading">Durasi tercatat <small>Skala 0–{fmtSecs(scaleSeconds)}</small></span></th>
          <th scope="col">Tindakan</th>
        </tr></thead>
        <tbody>{incidents.map(item => (
          <tr key={item.incident_id} data-open={!item.resolved}>
            <th scope="row">
              {onSelect ? <button type="button" className="inc-domain-link" onClick={() => onSelect(item.domain)}>{item.domain}</button> : item.domain}
              <small className="inc-secondary">{failureLabels[item.failure_kind] ??
                (item.trigger_reason === "HTTP unavailable" ? "HTTP tidak tersedia" : item.trigger_reason)}</small>
              <div className="noc-flags">
                {severityLabels[item.severity] && <StatusBadge tone={({critical:"danger", high:"warning", medium:"info"})[item.severity]}>
                  <span className="sr-only">Severity </span>{severityLabels[item.severity]}
                </StatusBadge>}
                {item.recurring && <StatusBadge tone="warning" icon={RepeatIcon}>Berulang</StatusBadge>}
              </div>
            </th>
            <td>
              <StatusBadge icon={!item.resolved && item.acknowledged_at ? AckIcon : undefined} tone={item.resolved ? "success" : item.acknowledged_at ? "warning" : "danger"}>
                {item.resolved ? "Pulih" : item.acknowledged_at ? "Diakui" : "Terbuka"}
              </StatusBadge>
              {item.acknowledged_at && <>
                <small className="inc-secondary">Diakui oleh {item.acknowledged_by}</small>
                <small className="inc-secondary">{fmtDt(item.acknowledged_at)} WIB</small>
              </>}
            </td>
            <IncidentTime label="Gagal awal" value={item.first_failed_at} />
            <IncidentTime label="Konfirmasi" value={item.confirmed_at ?? item.opened_at} />
            <IncidentTime label="Pulih" value={item.resolved_at} />
            <td>{item.duration_seconds == null ? <small className="inc-muted">Belum diketahui</small> : (
              <div className="inc-duration">
                <span className="inc-duration-track" aria-hidden="true">
                  <span style={{ width: `${item.duration_seconds / scaleSeconds * 100}%` }} />
                </span>
                <strong>{fmtSecs(item.duration_seconds)}</strong>
              </div>
            )}</td>
            <td className="noc-row-actions">
              <Dialog.Root>
                <Dialog.Trigger className="inc-button inc-timeline-trigger"><Clock3 size={15} aria-hidden="true" />Timeline<span className="sr-only"> {item.domain}</span></Dialog.Trigger>
                <Dialog.Portal>
                  <Dialog.Overlay className="inc-dialog-scrim" />
                  <Dialog.Content className="inc-dialog">
                    <IncidentTimeline incidentId={item.incident_id} domain={item.domain} />
                  </Dialog.Content>
                </Dialog.Portal>
              </Dialog.Root>
              {!item.resolved && !item.acknowledged_at && <ConfirmAction
                label="Akui insiden" title="Akui insiden" target={item.domain}
                description="Nama akun dan waktu pengakuan akan dicatat."
                busy={busy !== null} pending={busy === `ack:${item.incident_id}`}
                onConfirm={() => onAcknowledge(item.incident_id)} />}
            </td>
          </tr>
        ))}</tbody>
      </table>
    </div>
  );
}

function ConfirmAction({ label, title, target, description, busy, pending, onConfirm }) {
  return (
    <Dialog.Root>
      <Dialog.Trigger className="inc-button" aria-busy={pending} disabled={busy}>{pending ? "Menyimpan…" : label}</Dialog.Trigger>
      <Dialog.Portal>
        <Dialog.Overlay className="inc-dialog-scrim" />
        <Dialog.Content className="inc-dialog">
          <Dialog.Title><OverlayIcon size={19} aria-hidden="true" />{title}</Dialog.Title>
          <p className="inc-dialog-target">{target}</p>
          <Dialog.Description>{description}</Dialog.Description>
          <div className="inc-dialog-actions">
            <Dialog.Close className="inc-button">Batal</Dialog.Close>
            <Dialog.Close className="inc-button inc-button-confirm" disabled={busy} onClick={onConfirm}>{label}</Dialog.Close>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

function AlertStates({ alerts, error, admin, busy, onReset }) {
  return (
    <section className="inc-panel" aria-labelledby="inc-alert-title">
      <header className="inc-panel-heading">
        <h2 id="inc-alert-title">Status alert</h2>
        <p>Kegagalan beruntun dan jeda notifikasi per domain.</p>
      </header>
      {error ? <ContentState compact kind="error" title="Status alert gagal dimuat">{error}</ContentState>
        : alerts === null ? <ContentState compact kind="loading" title="Memuat status alert…" />
        : alerts.length === 0 ? <ContentState compact kind="empty" title="Belum ada status alert." />
        : <ul className="inc-list">{alerts.map(item => {
          const tone = item.status === "online" ? "success" : item.status === "offline" ? "danger" : "neutral";
          return <li key={item.domain}>
            <div className="inc-row-heading">
              <h3>{item.domain}</h3>
              <StatusBadge tone={tone}>{item.status === "online" ? "Online" : item.status === "offline" ? "Offline" : item.status || "Belum diketahui"}</StatusBadge>
            </div>
            <div className="inc-alert-meta">
              <span>{item.consecutive_failures} kegagalan berturut-turut</span>
              <span className={item.flapping ? "inc-warning" : undefined}>{item.flapping ? "Unstable · status sering berubah" : "Tidak terdeteksi flapping"}</span>
            </div>
            <div className="inc-row-actions">
              <span className="inc-mute">
                {(item.muted_until || item.muted_until_resolved) && <Clock3 size={14} aria-hidden="true" />}
                <span>
                  {item.muted_until && <span>Dijeda sampai {fmtDt(item.muted_until)} WIB</span>}
                  {item.muted_until_resolved && <span>Dijeda hingga pulih</span>}
                </span>
              </span>
              {admin && <ConfirmAction label="Reset kontrol alert" title="Reset kontrol alert" target={item.domain}
                description="Reset kontrol notifikasi domain ini? Insiden yang masih terbuka tetap dipertahankan."
                busy={busy !== null} pending={busy === `reset:${item.domain}`} onConfirm={() => onReset(item.domain)} />}
            </div>
          </li>;
        })}</ul>}
    </section>
  );
}

function NotificationQueue({ outbox, error, admin, busy, onRetry }) {
  const counts = outbox?.counts ?? {};
  const states = [...new Set([...Object.keys(deliveryStatuses), ...Object.keys(counts)])].map(status => ({
    status, count: counts[status] ?? 0, label: deliveryStatuses[status]?.label ?? status,
    color: deliveryStatuses[status]?.color ?? "neutral",
  }));
  const items = outbox?.items ?? [];
  return (
    <section className="inc-panel" aria-labelledby="inc-queue-title">
      <header className="inc-panel-heading">
        <h2 id="inc-queue-title">Antrean notifikasi</h2>
        {outbox && <p>Maksimal {outbox.limit} event terbaru</p>}
      </header>
      {error ? <ContentState compact kind="error" title="Antrean gagal dimuat">{error}</ContentState>
        : outbox === null ? <ContentState compact kind="loading" title="Memuat antrean…" />
        : <>
          <div className="inc-queue-bar" aria-hidden="true">
            {states.filter(({ count }) => count > 0).map(({ status, count, color }) => (
              <span key={status} data-tone={color} style={{ flexGrow: count }} />
            ))}
          </div>
          <ul className="inc-queue-stats" aria-label="Jumlah notifikasi menurut status">
            {states.map(({ status, count, label, color }) => (
              <li key={status} data-tone={color}>
                <strong>{count} {label.toLowerCase()}</strong>
              </li>
            ))}
          </ul>
          {items.length === 0 ? <p className="inc-muted">Antrean kosong.</p> : <ul className="inc-list">{items.map(item => (
            <li key={item.id}>
              <div className="inc-row-heading">
                <h3>#{item.id} · {item.domain}</h3>
                <DeliveryBadge status={item.status}>{deliveryStatuses[item.status]?.label ?? item.status}</DeliveryBadge>
              </div>
              <p className="inc-muted">{eventLabels[item.event_type] ?? (item.event_type || "Event")} · {item.attempts} percobaan</p>
              {(item.last_error_code || (admin && item.status === "failed")) && (
                <div className="inc-row-actions">
                  <span className="inc-error">{item.terminal_reason === "DELIVERY_UNCONFIRMED"
                    ? "Pengiriman belum terkonfirmasi" : item.last_error_code}</span>
                  {admin && item.status === "failed" && item.retry_allowed !== false && (
                    <ConfirmAction label="Antrekan ulang" title="Antrekan ulang notifikasi" target={`#${item.id} · ${item.domain}`}
                      description="Notifikasi akan dikirim ketika pengiriman aktif."
                      busy={busy !== null} pending={busy === `retry:${item.id}`} onConfirm={() => onRetry(item.id)} />
                  )}
                </div>
              )}
            </li>
          ))}</ul>}
        </>}
    </section>
  );
}

const sections = [
  ["incidents", "Insiden"], ["alerts", "Status alert"], ["queue", "Antrean"],
  ["delivery", "Pengiriman"], ["maintenance", "Maintenance"],
];

export function IncidentsPage({ unread, notificationRequest, onSelect, linkedIncident, onDismissIncident }) {
  const { isAdmin } = useRole();
  const [section, setSection] = useState(notificationRequest ? "notifications" : "incidents");
  const [expanded, setExpanded] = useState(false);
  useEffect(() => {
    if (notificationRequest) setSection("notifications");
    else setSection("incidents");
  }, [notificationRequest, linkedIncident]);
  const [domain, setDomain] = useState("");
  const [status, setStatus] = useState("all");
  const [historyFilters, setHistoryFilters] = useState({ from: "", to: "", severity: "", failureKind: "" });
  const [offset, setOffset] = useState(0);
  const [revision, setRevision] = useState(0);
  const [data, setData] = useState(null);
  const [alerts, setAlerts] = useState(null);
  const [outbox, setOutbox] = useState(null);
  const [errors, setErrors] = useState({});
  const [busy, setBusy] = useState(null);
  const actionInFlight = useRef(false);
  const [actionError, setActionError] = useState(null);
  const [notice, setNotice] = useState(null);
  const refresh = () => setRevision(value => value + 1);
  const invalidRange = Boolean(historyFilters.from && historyFilters.to && historyFilters.from >= historyFilters.to);

  useEffect(() => {
    const controller = new AbortController();
    setData(null);
    setErrors(previous => ({ ...previous, incidents: null }));
    if (!invalidRange) {
      api.getIncidents(domain.trim() || undefined, {
        signal: controller.signal, limit: PAGE_SIZE, offset, status,
        from: wibTimestamp(historyFilters.from), to: wibTimestamp(historyFilters.to),
        severity: historyFilters.severity || undefined, failureKind: historyFilters.failureKind || undefined,
      }).then(value => {
        if (!controller.signal.aborted) setData(value);
      }).catch(error => {
        if (!controller.signal.aborted) setErrors(previous => ({ ...previous, incidents: error.message }));
      });
    }
    return () => controller.abort();
  }, [domain, status, offset, revision, historyFilters, invalidRange]);

  useEffect(() => {
    const controller = new AbortController();
    setAlerts(null); setOutbox(null);
    setErrors(previous => ({ ...previous, alerts: null, outbox: null }));
    const options = { signal: controller.signal };
    const observe = (key, promise, save) => promise.then(value => {
      if (!controller.signal.aborted) save(value);
    }).catch(error => {
      if (!controller.signal.aborted) setErrors(previous => ({ ...previous, [key]: error.message }));
    });
    observe("alerts", api.getAlertState(domain.trim() || undefined, options), setAlerts);
    observe("outbox", api.getOutbox(options), setOutbox);
    return () => controller.abort();
  }, [domain, revision]);

  function updateHistoryFilter(event) {
    const { name, value } = event.target;
    setHistoryFilters(previous => ({ ...previous, [name]: value }));
    setOffset(0);
  }

  async function action(key, operation, { allowOperator = false } = {}) {
    if ((!isAdmin && !allowOperator) || actionInFlight.current) return;
    actionInFlight.current = true;
    setBusy(key); setActionError(null); setNotice(null);
    try { await operation(); setNotice("Perubahan tersimpan. Status dimuat ulang."); refresh(); }
    catch (error) {
      if (error.code === "INCIDENT_ALREADY_ACKNOWLEDGED" || error.code === "INCIDENT_ALREADY_RECOVERED") {
        setNotice(error.code === "INCIDENT_ALREADY_ACKNOWLEDGED" ? "Insiden sudah diakui." : "Insiden sudah pulih.");
        refresh();
      } else {
        setActionError(error.message);
      }
    }
    finally { actionInFlight.current = false; setBusy(null); }
  }
  const incidents = data?.incidents ?? [];
  const filterCount = Object.values(historyFilters).filter(Boolean).length;

  return (
    <ScrollArea className="h-full custom-scrollbar noc-incident-view">
      <div className="inc-page noc-incident-page">
        {linkedIncident && <Dialog.Root open onOpenChange={open => { if (!open) onDismissIncident(); }}>
          <Dialog.Portal>
            <Dialog.Overlay className="inc-dialog-scrim" />
            <Dialog.Content className="inc-dialog">
              <IncidentTimeline incidentId={linkedIncident} />
            </Dialog.Content>
          </Dialog.Portal>
        </Dialog.Root>}
        <header className="inc-header">
          <div>
            <PageScope icon={HeaderIcon}>Operasional</PageScope>
            <h1>Insiden &amp; Alert</h1>
            <p>Pantau gangguan layanan, respons tim, dan pengiriman notifikasi.</p>
          </div>
          <div className="inc-header-actions">
            <button type="button" className="inc-button" aria-label="Pusat notifikasi" aria-pressed={section === "notifications"}
              onClick={() => setSection(section === "notifications" ? "incidents" : "notifications")}>
              <Bell size={16} aria-hidden="true" /><span>Pusat notifikasi</span>
            </button>
          <button type="button" className="inc-button" aria-label="Muat ulang" onClick={() => { refresh(); unread.reload(); }}><RefreshCw size={15} aria-hidden="true" /><span>Muat ulang</span></button>
          </div>
        </header>

        <OperationsSummary data={data} outbox={outbox} errors={errors} />
        {actionError && <p role="alert" className="inc-feedback inc-error">{actionError}</p>}
        {notice && <p role="status" className="inc-feedback inc-success">{notice}</p>}

        <nav className="noc-incident-nav" data-noc-tabs="" aria-label="Bagian Insiden dan Alert">
          {sections.map(([id, label]) => <button key={id} type="button" aria-pressed={section === id}
            onClick={() => setSection(id)}>{label}</button>)}
        </nav>
        <section hidden={section !== "incidents"} className="noc-register" aria-labelledby="inc-list-title">
          <div className="inc-table-top">
            <header className="sr-only">
              <h2 id="inc-list-title">Daftar insiden dalam WIB</h2>
            </header>
            <div className="inc-filters">
              <label className="inc-domain-filter">
                <span className="sr-only">Domain</span>
                <span><Search size={15} aria-hidden="true" /><input type="text" placeholder="Cari domain…" maxLength={253} value={domain}
                  onChange={event => { setDomain(event.target.value); setOffset(0); }} /></span>
              </label>
              <fieldset className="inc-status-filter">
                <legend className="sr-only">Status insiden</legend>
                <div>{filters.map(([value, label]) => <label key={value}>
                  <input type="radio" className="sr-only" name="incident-status" value={value} checked={status === value}
                    onChange={() => { setStatus(value); setOffset(0); }} />
                  <span>{label}</span>
                </label>)}</div>
              </fieldset>
              <button type="button" className="inc-button noc-filter-button" aria-controls="inc-advanced" aria-expanded={expanded}
                onClick={() => setExpanded(!expanded)}><SlidersHorizontal size={16} />Filter{filterCount ? ` (${filterCount})` : ""}</button>
              <div id="inc-advanced" hidden={!expanded}>
              <fieldset className="inc-time-filter">
                <legend>Waktu konfirmasi (WIB)</legend>
                <IncidentDate name="from" label="Mulai (inklusif)" value={historyFilters.from} onChange={updateHistoryFilter} invalid={invalidRange} />
                <IncidentDate name="to" label="Sebelum (eksklusif)" value={historyFilters.to} onChange={updateHistoryFilter} invalid={invalidRange} />
              </fieldset>
              <IncidentChoice name="severity" label="Severity" empty="Semua tingkat" options={severityLabels}
                value={historyFilters.severity} onChange={updateHistoryFilter} />
              <IncidentChoice name="failureKind" label="Jenis gangguan" empty="Semua jenis"
                options={{ ...failureLabels, unclassified: "Belum diklasifikasikan" }}
                value={historyFilters.failureKind} onChange={updateHistoryFilter} />
              <button type="button" className="inc-button" data-action="quiet" onClick={() => {
                setHistoryFilters({ from: "", to: "", severity: "", failureKind: "" });
                setOffset(0);
              }}>Reset filter</button>
              </div>
            </div>
          </div>
          <p className="noc-time-zone">Waktu kejadian · WIB</p>
          {invalidRange ? <p role="alert" className="inc-error">Waktu akhir harus setelah waktu mulai.</p>
            : errors.incidents ? <ContentState kind="error" title="Insiden gagal dimuat">{errors.incidents}</ContentState>
            : data === null ? <ContentState kind="loading" title="Memuat insiden…" />
            : incidents.length === 0 ? <ContentState compact kind="filtered" title="Tidak ada insiden pada filter dan halaman ini." />
            : <IncidentTable incidents={incidents} onSelect={onSelect} busy={busy}
              onAcknowledge={id => action(`ack:${id}`, () => api.acknowledgeIncident(id), { allowOperator: true })} />}

          <TablePager
            label="Halaman insiden"
            previousDisabled={offset === 0 || data === null}
            onPrevious={() => setOffset(value => Math.max(0, value - PAGE_SIZE))}
            nextDisabled={data === null || offset + PAGE_SIZE >= data.total || offset + PAGE_SIZE > 100000}
            onNext={() => setOffset(value => value + PAGE_SIZE)}
          >
            Halaman {Math.floor(offset / PAGE_SIZE) + 1}{data ? ` · ${data.total} insiden` : ""}
          </TablePager>
        </section>

        {/* Keep panels mounted so drafts, pagination and filters survive navigation. */}
        <div hidden={section !== "maintenance"}>
          <MaintenancePanel admin={isAdmin} revision={revision} />
        </div>
        <div hidden={section !== "notifications"}>
          <NotificationCenter unread={unread} active={section === "notifications"} notificationRequest={notificationRequest}
            eventLabels={eventLabels} severityLabels={severityLabels} revision={revision} />
        </div>
        <div hidden={section !== "alerts"}>
          {domain.trim() && <p className="inc-feedback">Filter domain · {domain.trim()}{" "}
            <button type="button" className="inc-button" onClick={() => { setDomain(""); setOffset(0); }}>Hapus filter</button></p>}
          <AlertStates alerts={alerts} error={errors.alerts} admin={isAdmin} busy={busy}
            onReset={target => action(`reset:${target}`, () => api.resetAlert(target))} />
        </div>
        <div hidden={section !== "queue"}>
          <NotificationQueue outbox={outbox} error={errors.outbox} admin={isAdmin} busy={busy}
            onRetry={id => action(`retry:${id}`, () => api.retryAlert(id))} />
        </div>
        <div hidden={section !== "delivery"}>
          <DeliveryHistory revision={revision} eventLabels={eventLabels} />
        </div>
      </div>
    </ScrollArea>
  );
}
