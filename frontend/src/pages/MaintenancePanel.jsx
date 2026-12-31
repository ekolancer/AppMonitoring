import { ContentState } from "@/components/ContentState";
import { IncidentDate, IncidentSelect } from "./IncidentFilters";
import { useEffect, useRef, useState } from "react";
import { api } from "../lib/api";
import { fmtDt } from "../lib/helpers";
import { wibTimestamp } from "../lib/period";

const empty = {
  scope: "domain", target: "", start: "", end: "", recurrence: "once", occurrences: 2,
  reason: "", mute: true, excludeSla: false,
};
const scopeLabels = { domain: "Domain", environment: "Lingkungan", service_type: "Kategori layanan" };
const statusLabels = { active: "Sedang berjalan", upcoming: "Terjadwal", ended: "Selesai" };
const recurrenceLabels = { daily: "Harian", weekly: "Mingguan", once: "Sekali" };

function MaintenanceForm({ onSaved }) {
  const [draft, setDraft] = useState(empty);
  const [saving, setSaving] = useState(false);
  const [feedback, setFeedback] = useState(null);
  const inFlight = useRef(false);
  const invalidRange = draft.start && draft.end && draft.start >= draft.end;

  function change(event) {
    const { name, value, type, checked } = event.target;
    setDraft(previous => ({ ...previous, [name]: type === "checkbox" ? checked : value }));
  }

  async function submit(event) {
    event.preventDefault();
    if (inFlight.current || invalidRange || !draft.target.trim() || !draft.reason.trim()) return;
    inFlight.current = true;
    setSaving(true);
    setFeedback(null);
    try {
      const schedule = await api.scheduleMaintenance({
        scope: draft.scope, target: draft.target.trim(), starts_at: wibTimestamp(draft.start),
        ends_at: wibTimestamp(draft.end), recurrence: draft.recurrence,
        occurrences: draft.recurrence === "once" ? 1 : Number(draft.occurrences),
        reason: draft.reason.trim(), mute: draft.mute, exclude_sla: draft.excludeSla,
      });
      setDraft(empty);
      setFeedback({ text: `Jadwal tersimpan untuk ${schedule.domains} domain dan ${schedule.occurrences} periode.` });
      onSaved();
    } catch (error) {
      setFeedback({ text: error.message, failed: true });
    } finally {
      inFlight.current = false;
      setSaving(false);
    }
  }

  return <details className="inc-maintenance">
    <summary>Jadwalkan maintenance</summary>
    <form className="inc-filters inc-notification-filters inc-schedule" onSubmit={submit}>
      <label className="inc-select-filter">Cakupan
        <IncidentSelect name="scope" label="Cakupan" value={draft.scope} options={scopeLabels}
          onChange={event => setDraft(previous => ({ ...previous, scope: event.target.value, target: "" }))} />
      </label>
      <label className="inc-select-filter">{scopeLabels[draft.scope]}
        {draft.scope === "environment" ? <IncidentSelect name="target" label="Lingkungan" required value={draft.target}
          onChange={change} placeholder="Pilih lingkungan"
          options={{ production: "production", staging: "staging", development: "development", internal: "internal" }} /> : <input name="target" required maxLength={253} value={draft.target} onChange={change} />}
      </label>
      <fieldset className="inc-time-filter"><legend>Periode pertama (WIB)</legend>
        <IncidentDate label="Mulai" name="start" value={draft.start} onChange={change} required />
        <IncidentDate label="Berakhir" name="end" value={draft.end} onChange={change} required />
      </fieldset>
      <label className="inc-select-filter">Pengulangan
        <IncidentSelect name="recurrence" label="Pengulangan" value={draft.recurrence}
          options={recurrenceLabels} onChange={change} />
      </label>
      {draft.recurrence !== "once" && <label className="inc-select-filter">Jumlah periode
        <input type="number" name="occurrences" min={2} max={52} required value={draft.occurrences} onChange={change} />
      </label>}
      <label className="inc-select-filter">Alasan
        <input name="reason" required maxLength={1000} value={draft.reason} onChange={change} />
      </label>
      <div className="inc-schedule-actions">
        <label><input type="checkbox" name="mute" checked={draft.mute} onChange={change} /> Jeda alert otomatis</label>
        <label><input type="checkbox" name="excludeSla" checked={draft.excludeSla} onChange={change} /> Kecualikan dari SLA</label>
        <button className="inc-button" type="submit" disabled={saving || Boolean(invalidRange)}>
          {saving ? "Menyimpan…" : "Simpan jadwal"}
        </button>
      </div>
    </form>
    {invalidRange && <p role="alert" className="inc-error">Waktu berakhir harus setelah waktu mulai.</p>}
    {feedback && <p role={feedback.failed ? "alert" : "status"} className={feedback.failed ? "inc-error" : "inc-success"}>
      {feedback.text}
    </p>}
  </details>;
}

export function MaintenancePanel({ admin, revision }) {
  const [data, setData] = useState(null);
  const [error, setError] = useState(null);
  const [refresh, setRefresh] = useState(0);
  useEffect(() => {
    const controller = new AbortController();
    const load = () => api.getMaintenance({ signal: controller.signal }).then(value => {
      if (!controller.signal.aborted) { setData(value); setError(null); }
    }).catch(failure => {
      if (!controller.signal.aborted) setError(failure.message);
    });
    load();
    const timer = setInterval(load, 30000);
    return () => { clearInterval(timer); controller.abort(); };
  }, [revision, refresh]);
  return <section className="inc-panel" aria-labelledby="inc-maintenance-title">
    <header className="inc-panel-heading"><h2 id="inc-maintenance-title">Jadwal maintenance</h2></header>
    {admin && <MaintenanceForm onSaved={() => setRefresh(value => value + 1)} />}
    {error ? <ContentState compact kind="error" title={error} />
      : !data ? <ContentState kind="loading" title="Memuat jadwal…" />
        : !data.windows.length ? <ContentState compact kind="empty" title="Belum ada jadwal maintenance." />
          : <ul className="inc-list inc-notification-list">{data.windows.map(window => <li key={window.id}>
            <div className="inc-row-heading"><h3>{window.target} · {scopeLabels[window.scope]}</h3>
              <strong>{statusLabels[window.status]}</strong></div>
            <p>{window.reason}</p>
            <p className="inc-muted">{fmtDt(window.starts_at)} – {fmtDt(window.ends_at)} WIB · {recurrenceLabels[window.recurrence]}
              {" · "}{window.domain_count} domain{window.mute && " · Alert dijeda"}{window.exclude_sla && " · Dikecualikan dari SLA"}</p>
            {window.summary && <p>Ringkasan · {window.summary.online} online · {window.summary.offline} offline · {window.summary.unknown} tanpa status · {window.summary.open_incidents_at_end} insiden masih terbuka saat berakhir</p>}
          </li>)}</ul>}
  </section>;
}
