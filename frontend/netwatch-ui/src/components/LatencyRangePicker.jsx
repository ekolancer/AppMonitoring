import { useEffect, useId, useRef, useState } from "react";
import { ChevronDown, Clock3 } from "lucide-react";

const presets = [
  ["30m", "30 menit terakhir", 30],
  ["1h", "1 jam terakhir", 60],
  ["6h", "6 jam terakhir", 360],
  ["24h", "24 jam terakhir", 1440],
  ["7d", "7 hari terakhir", 7 * 1440],
  ["30d", "30 hari terakhir", 30 * 1440],
  ["today", "Hari ini"],
  ["month", "Bulan ini"],
  ["year", "Tahun ini"],
];
const offset = 7 * 60 * 60 * 1000;
const localInput = (time) => new Date(Date.parse(time) + offset).toISOString().slice(0, 16);

export function latencyPreset(id, now = new Date()) {
  const [, label, minutes] = presets.find(([key]) => key === id);
  const end = now.toISOString();
  const localDay = localInput(end).slice(0, 10);
  const midnight = id === "year" ? localDay.slice(0, 4) + "-01-01" :
    id === "month" ? localDay.slice(0, 7) + "-01" : localDay;
  const start = minutes ? now.getTime() - minutes * 60000 :
    Date.parse(midnight + "T00:00:00+07:00");
  return { id, label, start: new Date(start).toISOString(), end };
}

export function LatencyRangePicker({ range, onChange }) {
  const id = useId();
  const root = useRef(null);
  const trigger = useRef(null);
  const [open, setOpen] = useState(false);
  const [from, setFrom] = useState("");
  const [to, setTo] = useState("");
  const [error, setError] = useState("");

  useEffect(() => {
    if (!open) return;
    const dismiss = (event) => {
      if (!root.current?.contains(event.target)) setOpen(false);
    };
    const escape = (event) => {
      if (event.key === "Escape") {
        setOpen(false);
        trigger.current?.focus();
      }
    };
    document.addEventListener("pointerdown", dismiss);
    document.addEventListener("keydown", escape);
    return () => {
      document.removeEventListener("pointerdown", dismiss);
      document.removeEventListener("keydown", escape);
    };
  }, [open]);

  function select(next) {
    onChange(next);
    setOpen(false);
    trigger.current?.focus();
  }

  function apply(event) {
    event.preventDefault();
    const start = Date.parse(from + ":00+07:00");
    const end = Date.parse(to + ":00+07:00");
    if (!Number.isFinite(start) || !Number.isFinite(end) || start >= end) {
      setError("Waktu Sampai harus setelah Dari.");
      return;
    }
    if (end > Date.now()) {
      setError("Waktu Sampai tidak boleh melebihi waktu sekarang.");
      return;
    }
    select({ id: "custom", label: "Rentang khusus",
      start: new Date(start).toISOString(), end: new Date(end).toISOString() });
  }

  return (
    <div className="monitoring-range" ref={root}>
      <button type="button" className="monitoring-button monitoring-range-trigger"
        ref={trigger} aria-expanded={open} aria-controls={open ? id : undefined}
        onClick={() => {
          if (!open) {
            setFrom(localInput(range.start));
            setTo(localInput(range.end));
            setError("");
          }
          setOpen(!open);
        }}>
        <Clock3 size={15} aria-hidden="true" />
        <span>{range.label}</span>
        <strong>WIB</strong>
        <ChevronDown size={14} aria-hidden="true" />
      </button>
      {open && (
        <div id={id} className="monitoring-range-panel" role="group" aria-label="Rentang waktu WIB">
          <form className="monitoring-range-custom" onSubmit={apply}>
            <h3>Rentang khusus</h3>
            <label>
              Dari
              <input type="datetime-local" required min="1970-01-02T00:00"
                max={localInput(new Date().toISOString())} value={from}
                onChange={(event) => { setFrom(event.target.value); setError(""); }} />
            </label>
            <label>
              Sampai
              <input type="datetime-local" required min="1970-01-02T00:00"
                max={localInput(new Date().toISOString())} value={to}
                onChange={(event) => { setTo(event.target.value); setError(""); }} />
            </label>
            {error && <p role="alert" className="monitoring-range-error">{error}</p>}
            <button type="submit" className="monitoring-button monitoring-range-apply">Terapkan rentang</button>
          </form>
          <div className="monitoring-range-presets" role="group" aria-label="Pilihan cepat">
            <h3>Pilihan cepat</h3>
            {presets.map(([key, label]) => (
              <button key={key} type="button" aria-pressed={range.id === key}
                onClick={() => select(latencyPreset(key))}>{label}</button>
            ))}
          </div>
          <div className="monitoring-range-zone">WIB · Asia/Jakarta (UTC+07:00)</div>
        </div>
      )}
    </div>
  );
}
