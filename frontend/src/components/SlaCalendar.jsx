import { ContentState } from "@/components/ContentState";
import { useEffect, useState } from "react";
import { api } from "../lib/api";

const days = ["Sen", "Sel", "Rab", "Kam", "Jum", "Sab", "Min"];
const defaultHours = { open_minute: 540, close_minute: 1020 };
const clock = minute => [Math.floor(minute / 60), minute % 60].map(value => String(value).padStart(2, "0")).join(":");
const minutes = value => {
  const [hour, minute] = value.split(":").map(Number);
  return hour * 60 + minute;
};
const schedule = hours => `${clock(hours.open_minute)}–${clock(hours.close_minute)}`;
const toTimes = hours => ({ open: clock(hours.open_minute), close: clock(hours.close_minute) });
const fromTimes = ({ open, close }) => ({ open_minute: minutes(open), close_minute: minutes(close) });

function TimeFields({ times, onChange }) {
  return [
    ["open", "Buka", "([01][0-9]|2[0-3]):[0-5][0-9]"],
    ["close", "Tutup", "([01][0-9]|2[0-3]):[0-5][0-9]|24:00"],
  ].map(([key, label, pattern]) => (
    <label key={key}>{label} (JJ:MM)
      <input className="sla-target-input" type="text" required size={5} maxLength={5}
        pattern={pattern} value={times[key]} onChange={event => onChange({ ...times, [key]: event.target.value })} />
    </label>
  ));
}

function CalendarEditor({ domain, onSaved }) {
  const [current, setCurrent] = useState(undefined);
  const [attempt, setAttempt] = useState(0);
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);
  const [saved, setSaved] = useState(false);
  const [enabled, setEnabled] = useState(false);
  const [timezone, setTimezone] = useState("Asia/Jakarta");
  const [weekdays, setWeekdays] = useState([1, 2, 3, 4, 5]);
  const [times, setTimes] = useState(toTimes(defaultHours));
  const [exceptions, setExceptions] = useState([]);

  useEffect(() => {
    const controller = new AbortController();
    api.getSlaCalendar(domain, { signal: controller.signal }).then(({ current: version }) => {
      if (controller.signal.aborted) return;
      setCurrent(version);
      const calendar = version?.calendar;
      setEnabled(Boolean(calendar));
      setTimezone(calendar?.timezone ?? "Asia/Jakarta");
      setWeekdays(calendar?.weekdays ?? [1, 2, 3, 4, 5]);
      setTimes(toTimes(calendar?.hours ?? defaultHours));
      setExceptions(Object.entries(calendar?.exceptions ?? {}).sort().map(([date, hours]) => ({
        id: date, date, closed: hours == null, ...toTimes(hours ?? defaultHours),
      })));
    }).catch(failure => {
      if (!controller.signal.aborted) setError(failure.message);
    });
    return () => controller.abort();
  }, [domain, attempt]);

  function updateException(id, change) {
    setExceptions(rows => rows.map(row => row.id === id ? { ...row, ...change } : row));
  }

  async function save(event) {
    event.preventDefault();
    if (saving || current === undefined) return;
    setError("");
    setSaved(false);
    if (enabled && (!weekdays.length || minutes(times.open) >= minutes(times.close)
      || exceptions.some(row => !row.closed && minutes(row.open) >= minutes(row.close))
      || new Set(exceptions.map(row => row.date)).size !== exceptions.length)) {
      setError("Pilih hari operasional, tetapkan jam tutup setelah jam buka, dan gunakan tanggal pengecualian yang unik.");
      return;
    }
    setSaving(true);
    try {
      const calendar = enabled ? {
        timezone: timezone.trim(), weekdays, hours: fromTimes(times),
        exceptions: Object.fromEntries(exceptions.map(row => [row.date, row.closed ? null : fromTimes(row)])),
      } : null;
      const response = await api.updateSlaCalendar(domain, { calendar, expected_revision: current?.revision ?? null });
      setCurrent(response.current);
      setSaved(true);
      onSaved();
    } catch (failure) {
      setError(failure.message);
      if (failure.code === "SLA_CALENDAR_CHANGED") setCurrent(undefined);
    } finally {
      setSaving(false);
    }
  }

  return <form onSubmit={save}>
    {current === undefined && !error && <ContentState compact kind="loading" title="Memuat kalender saat ini…" />}
    {current !== undefined && <fieldset className="sla-calendar-fields" disabled={saving}>
      <legend>Atur kalender SLA domain</legend>
      <label><input type="checkbox" checked={enabled} onChange={event => setEnabled(event.target.checked)} /> Gunakan jam operasional khusus</label>
      {enabled && <>
        <div className="sla-calendar-row">
          <label>Zona waktu IANA
            <input className="sla-target-input" type="text" required maxLength={80} placeholder="Asia/Jakarta"
              value={timezone} onChange={event => setTimezone(event.target.value)} />
          </label>
          <TimeFields times={times} onChange={setTimes} />
        </div>
        <fieldset className="sla-calendar-row">
          <legend>Hari operasional</legend>
          {days.map((name, index) => {
            const day = index + 1;
            return <label key={day}><input type="checkbox" checked={weekdays.includes(day)} onChange={event => {
              setWeekdays(event.target.checked ? [...weekdays, day] : weekdays.filter(value => value !== day));
            }} /> {name}</label>;
          })}
        </fieldset>
        {exceptions.map(row => <fieldset key={row.id} className="sla-calendar-row">
          <legend>Pengecualian tanggal</legend>
          <label>Tanggal lokal
            <input className="sla-target-input" type="date" required min="1970-01-01" max="2201-12-31"
              value={row.date} onChange={event => updateException(row.id, { date: event.target.value })} />
          </label>
          <label><input type="checkbox" checked={row.closed} onChange={event => updateException(row.id, { closed: event.target.checked })} /> Tutup</label>
          {!row.closed && <TimeFields times={row} onChange={value => updateException(row.id, value)} />}
          <button type="button" data-action="danger" className="nw-btn-secondary" onClick={() => setExceptions(rows => rows.filter(item => item.id !== row.id))}>Hapus</button>
        </fieldset>)}
        <button type="button" className="nw-btn-secondary" disabled={exceptions.length >= 366} onClick={() => {
          setExceptions(rows => [...rows, { id: globalThis.crypto?.randomUUID?.() ?? String(Date.now()), date: "", closed: true, ...toTimes(defaultHours) }]);
        }}>Tambah pengecualian</button>
      </>}
      <button type="submit" data-action="primary" aria-busy={saving} className="nw-btn-secondary">{saving ? "Menyimpan…" : "Simpan kalender"}</button>
      <p className="sla-muted">Perubahan berlaku sejak disimpan. Gunakan 24:00 untuk tutup pada tengah malam.</p>
    </fieldset>}
    {error && <p role="alert">{error} {current === undefined && <button type="button" className="underline" onClick={() => {
      setError("");
      setAttempt(value => value + 1);
    }}>Muat ulang kalender</button>}</p>}
    {saved && <p role="status">Kalender SLA tersimpan.</p>}
  </form>;
}

function CalendarVersion({ entry, formatTime }) {
  const { calendar } = entry;
  return <li>
    <strong>{calendar ? `${calendar.timezone} · ${calendar.weekdays.map(day => days[day - 1]).join(", ")} · ${schedule(calendar.hours)}` : "24/7"}</strong>
    <p>{formatTime(entry.period_start)} – {formatTime(entry.period_end)} WIB</p>
    {Object.keys(calendar?.exceptions ?? {}).length > 0 && <details>
      <summary>Pengecualian tanggal lokal</summary>
      <ul>{Object.entries(calendar.exceptions).sort().map(([date, hours]) => <li key={date}>{date} · {hours ? schedule(hours) : "Tutup"}</li>)}</ul>
    </details>}
  </li>;
}

export default function SlaCalendar({ domain, row, isAdmin, onSaved, formatTime }) {
  const policy = row?.sla_calendar_policy;
  return <section className="sla-target-periods" aria-labelledby="sla-calendar-title">
    <h3 id="sla-calendar-title">Kalender jam operasional</h3>
    {policy && <>
      <p>Di luar jam operasional, setelah deduplikasi dengan maintenance · {Number(row.calendar_excluded_secs).toLocaleString("id-ID", { maximumFractionDigits: 4 })} s</p>
      {policy.periods.length === 0 ? <p>Kalender laporan 24/7.</p> : <details>
        <summary>Kalender yang berlaku pada laporan</summary>
        <p className="sla-muted">Waktu sebelum revisi pertama memakai kalender 24/7.</p>
        <ul>{policy.periods.map(entry => <CalendarVersion key={entry.revision} entry={entry} formatTime={formatTime} />)}</ul>
        {policy.periods_truncated && <p>Menampilkan {policy.periods.length} dari {policy.period_count} revisi.</p>}
      </details>}
    </>}
    {isAdmin && <CalendarEditor key={domain} domain={domain} onSaved={onSaved} />}
  </section>;
}
