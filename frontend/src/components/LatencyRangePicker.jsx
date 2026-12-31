import { useAnchoredPanel } from "./useAnchoredPanel";
import { useEffect, useId, useRef, useState } from "react";
import { ChevronDown, Clock3 } from "lucide-react";

import { latencyPreset, localInput, presets } from "../lib/latency-range";

export function LatencyRangePicker({ range, onChange }) {
  const id = useId();
  const root = useRef(null);
  const trigger = useRef(null);
  const [open, setOpen] = useState(false);
  const panel = useAnchoredPanel(trigger, open, "bottom-end");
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
    const parseWib = (value) => {
      const normalized = value.trim().replace(" ", "T");
      if (!/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}$/.test(normalized)) return NaN;
      const time = Date.parse(normalized + ":00+07:00");
      return Number.isFinite(time) && localInput(new Date(time).toISOString()) === normalized ? time : NaN;
    };
    const start = parseWib(from);
    const end = parseWib(to);
    if (!Number.isFinite(start) || !Number.isFinite(end)) {
      setError("Gunakan format YYYY-MM-DD HH:mm dalam WIB.");
      return;
    }
    if (start >= end) {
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
            setFrom(localInput(range.start).replace("T", " "));
            setTo(localInput(range.end).replace("T", " "));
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
        <div ref={panel} id={id} className="monitoring-range-panel" role="group" aria-label="Rentang waktu WIB">
          <form className="monitoring-range-custom" onSubmit={apply}>
            <h3>Rentang khusus</h3>
            <p>Format tanggal dan waktu WIB: YYYY-MM-DD HH:mm.</p>
            <label>
              Dari
              <input type="text" placeholder="YYYY-MM-DD HH:mm" aria-describedby={error ? id + "-error" : undefined} maxLength={16} autoComplete="off" value={from}
                onChange={(event) => { setFrom(event.target.value); setError(""); }} />
            </label>
            <label>
              Sampai
              <input type="text" placeholder="YYYY-MM-DD HH:mm" aria-describedby={error ? id + "-error" : undefined} maxLength={16} autoComplete="off" value={to}
                onChange={(event) => { setTo(event.target.value); setError(""); }} />
            </label>
            {error && <p role="alert" id={id + "-error"} className="monitoring-range-error">{error}</p>}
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
