import { CalendarDays as OverlayIcon } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import { CalendarDays, ChevronLeft, ChevronRight } from "lucide-react";
import { Select, SelectTrigger, SelectContent, SelectItem, SelectValue } from "@/components/ui/select";
import { jakartaDate } from "../lib/period";

export function IncidentSelect({ label, name, value, options, empty, placeholder, onChange, id, required, disabled }) {
  const [invalid, setInvalid] = useState(false);
  const field = useRef(null);
  // Radix can select the first native option while its trigger still shows a placeholder.
  useEffect(() => {
    if (!required) return;
    const root = field.current;
    const validate = () => root.querySelector("select")?.setCustomValidity(value ? "" : placeholder);
    // The select is replaced when its options finish registering.
    const observer = new MutationObserver(validate);
    observer.observe(root, { childList: true });
    validate();
    return () => observer.disconnect();
  }, [required, value, placeholder]);
  const selected = empty && !value ? "all" : value;
  return (
    <span ref={field} className="inc-choice" onInvalidCapture={event => {
      event.preventDefault();
      setInvalid(true);
      event.currentTarget.querySelector('[role="combobox"]')?.focus();
    }}>
      <Select name={name} required={required} disabled={disabled} value={selected}
        onValueChange={next => {
          setInvalid(false);
          onChange({ target: { name, value: next === "all" ? "" : next } });
        }}>
        <SelectTrigger id={id} aria-label={label} aria-invalid={invalid && !value} className="inc-filter-select">
          <SelectValue placeholder={placeholder} />
        </SelectTrigger>
        <SelectContent className="inc-filter-options">
          {empty && <SelectItem value="all">{empty}</SelectItem>}
          {Object.entries(options).map(([key, text]) => <SelectItem key={key} value={key}>{text}</SelectItem>)}
        </SelectContent>
      </Select>
      {invalid && !value && <small role="alert" className="inc-error">{placeholder}</small>}
    </span>
  );
}

export function IncidentChoice(props) {
  return <label className="inc-select-filter">{props.label}<IncidentSelect {...props} /></label>;
}

const monthFormat = new Intl.DateTimeFormat("id-ID", { timeZone: "UTC", year: "numeric", month: "long" });
const pad = number => String(number).padStart(2, "0");

// Dates are civil WIB values. Convert to an instant only in the API caller.
export function IncidentDate({ label, name, value, onChange, invalid, required, disabled }) {
  const [open, setOpen] = useState(false);
  const [date, setDate] = useState("");
  const [time, setTime] = useState("");
  const [month, setMonth] = useState("");
  const [year, number] = month.split("-").map(Number);
  const first = Date.UTC(year, number - 1, 1);
  const offset = (new Date(first).getUTCDay() + 6) % 7;
  const days = open ? new Date(Date.UTC(year, number, 0)).getUTCDate() : 0;

  function toggle(next) {
    if (next) {
      const [day, clock] = value ? value.split("T") : [jakartaDate(), "00:00"];
      setMonth(day.slice(0, 7));
      setDate(day);
      setTime(clock);
    }
    setOpen(next);
  }
  function move(delta) {
    setMonth(new Date(Date.UTC(year, number - 1 + delta, 1)).toISOString().slice(0, 7));
  }
  function commit(next) {
    onChange({ target: { name, value: next } });
    setOpen(false);
  }

  return (
    <div className="inc-wib" data-empty={!value}>
      <label>{label}
        <input disabled={disabled} type="datetime-local" name={name} value={value} required={required} aria-invalid={invalid} onChange={onChange} />
      </label>
      <Dialog.Root open={open} onOpenChange={toggle}>
        <Dialog.Trigger disabled={disabled} className="inc-calendar-trigger" aria-label={`Pilih tanggal ${label}`}><CalendarDays size={16} /></Dialog.Trigger>
        <Dialog.Portal>
          <Dialog.Overlay className="inc-dialog-scrim" />
          <Dialog.Content className="inc-dialog inc-calendar">
            <Dialog.Title><OverlayIcon size={19} aria-hidden="true" />Pilih tanggal</Dialog.Title>
            <Dialog.Description>{label} · WIB</Dialog.Description>
            <div className="inc-month">
              <button type="button" aria-label="Bulan sebelumnya" className="inc-button" onClick={() => move(-1)}><ChevronLeft size={16} /></button>
              <strong aria-live="polite">{open && monthFormat.format(first)}</strong>
              <button type="button" aria-label="Bulan berikutnya" className="inc-button" onClick={() => move(1)}><ChevronRight size={16} /></button>
            </div>
            <div className="inc-days">
              {["Sen", "Sel", "Rab", "Kam", "Jum", "Sab", "Min"].map(day => <span key={day}>{day}</span>)}
              {Array.from({ length: days }, (_, index) => {
                const day = month + "-" + pad(index + 1);
                return <button type="button" key={day} style={index === 0 ? { gridColumnStart: offset + 1 } : undefined}
                  aria-pressed={date === day} onClick={() => setDate(day)}>{index + 1}</button>;
              })}
            </div>
            <label className="inc-month">Jam WIB<input type="time" value={time} onChange={e => setTime(e.target.value)} /></label>
            <div className="inc-dialog-actions">
              {!required && <button type="button" className="inc-button" onClick={() => commit("")}>Hapus</button>}
              <Dialog.Close className="inc-button">Batal</Dialog.Close>
              <button type="button" className="inc-button inc-button-confirm" disabled={!time || !date.startsWith(month)}
                onClick={() => commit(date + "T" + time)}>Terapkan</button>
            </div>
          </Dialog.Content>
        </Dialog.Portal>
      </Dialog.Root>
    </div>
  );
}
