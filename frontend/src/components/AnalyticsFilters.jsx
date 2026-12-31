import { useState } from "react";
import { jakartaDate, reportDateRangeError } from "../lib/period";
import * as Dialog from "@radix-ui/react-dialog";
import * as Select from "@radix-ui/react-select";
import { CalendarDays, Check, ChevronDown, ChevronUp, X } from "lucide-react";

const monthNames = Array.from({ length: 12 }, (_, index) =>
  new Intl.DateTimeFormat("id-ID", { month: "long", timeZone: "UTC" }).format(
    new Date(Date.UTC(2000, index, 1)),
  ),
);
const years = Array.from({ length: 231 }, (_, index) => ({
  value: String(2200 - index),
  label: String(2200 - index),
}));

export function AnalyticsSelect({ label, value, onChange, options, placeholder }) {
  return (
    <div className="sla-filter">
      <span>{label}</span>
      <Select.Root value={value} onValueChange={onChange}>
        <Select.Trigger className="sla-filter-trigger" aria-label={label}>
          <span className="sla-filter-value"><Select.Value placeholder={placeholder} /></span>
          <Select.Icon asChild><ChevronDown size={15} aria-hidden="true" /></Select.Icon>
        </Select.Trigger>
        <Select.Portal>
          <Select.Content position="popper" sideOffset={6} className="sla-filter-menu">
            <Select.ScrollUpButton className="sla-filter-scroll"><ChevronUp size={15} /></Select.ScrollUpButton>
            <Select.Viewport className="sla-filter-viewport">
              {options.map(option => (
                <Select.Item key={option.value} value={option.value} className="sla-filter-option">
                  <Select.ItemText>{option.label}</Select.ItemText>
                  <Select.ItemIndicator><Check size={14} aria-hidden="true" /></Select.ItemIndicator>
                </Select.Item>
              ))}
            </Select.Viewport>
            <Select.ScrollDownButton className="sla-filter-scroll"><ChevronDown size={15} /></Select.ScrollDownButton>
          </Select.Content>
        </Select.Portal>
      </Select.Root>
    </div>
  );
}

export function AnalyticsMonthPicker({ value, onChange, label = "Bulan laporan · WIB" }) {
  const [selectedYear, selectedMonth] = value.split("-");
  const [year, setYear] = useState(selectedYear);
  const [open, setOpen] = useState(false);

  function changeOpen(next) {
    if (next) setYear(selectedYear);
    setOpen(next);
  }

  return (
    <div className="sla-filter">
      <span>{label}</span>
      <Dialog.Root open={open} onOpenChange={changeOpen}>
        <Dialog.Trigger className="sla-filter-trigger" aria-label={label}>
          <CalendarDays size={16} aria-hidden="true" />
          <span className="sla-filter-value">{monthNames[Number(selectedMonth) - 1]} {selectedYear}</span>
          <ChevronDown size={15} aria-hidden="true" />
        </Dialog.Trigger>
        <Dialog.Portal>
          <Dialog.Overlay className="sla-picker-scrim" />
          <Dialog.Content className="sla-picker">
            <div className="sla-picker-heading">
              <Dialog.Title>Bulan laporan</Dialog.Title>
              <Dialog.Close aria-label="Tutup pemilih bulan"><X size={18} /></Dialog.Close>
            </div>
            <Dialog.Description className="sla-muted">Pilih periode laporan dalam WIB.</Dialog.Description>
            <AnalyticsSelect label="Tahun" value={year} onChange={setYear} options={years} />
            <div className="sla-month-grid">
              {monthNames.map((month, index) => {
                const monthValue = `${year}-${String(index + 1).padStart(2, "0")}`;
                return <button type="button" key={month} aria-pressed={monthValue === value}
                  onClick={() => { onChange(monthValue); setOpen(false); }}>
                  {month}
                </button>;
              })}
            </div>
          </Dialog.Content>
        </Dialog.Portal>
      </Dialog.Root>
    </div>
  );
}

function RangeCalendar({ start, end, max, onPick }) {
  const [first, setFirst] = useState(true);
  const [view, setView] = useState(start.slice(0, 7));
  const [year, month] = view.split("-");
  const offset = (new Date(view + "-01").getUTCDay() + 6) % 7;
  const count = new Date(Date.UTC(Number(year), Number(month), 0)).getUTCDate();
  return <>
    <div className="da-dates">
      {[start, end].map((date, index) =>
        <button key={index} type="button" aria-pressed={first === (index === 0)}
          onClick={() => { setFirst(index === 0); setView(date.slice(0, 7)); }}>
          {index ? "Sampai" : "Dari"}<br />{date}
        </button>)}
      <AnalyticsSelect label="Bulan" value={month} onChange={m => setView(year + "-" + m)}
        options={monthNames.map((label, i) => ({ label, value: String(i + 1).padStart(2, "0") }))} />
      <AnalyticsSelect label="Tahun" value={year} onChange={y => setView(y + "-" + month)}
        options={years.filter(option => option.value <= max.slice(0, 4))} />
    </div>
    <div className="da-days">
      {["Sen", "Sel", "Rab", "Kam", "Jum", "Sab", "Min"].map(label => <span key={label}>{label}</span>)}
      {Array.from({ length: count }, (_, i) => {
        const date = view + "-" + String(i + 1).padStart(2, "0");
        return <button key={date} type="button" aria-label={date} disabled={date > max}
          aria-pressed={date === start || date === end} data-between={date > start && date < end}
          style={i === 0 ? { gridColumnStart: offset + 1 } : undefined}
          onClick={() => { onPick(first, date); setFirst(false); }}>{i + 1}</button>;
      })}
    </div>
  </>;
}

export function ReportDateRangePicker({ calendar = false, value, onChange, disabled = false, placeholder = "Rentang tanggal · WIB" }) {
  const [open, setOpen] = useState(false);
  const [startDate, setStartDate] = useState("");
  const [endDate, setEndDate] = useState("");
  const [error, setError] = useState("");
  const today = jakartaDate();
  const max = today > "2200-12-31" ? "2200-12-31" : today;

  function changeOpen(next) {
    if (next) {
      setStartDate(value?.startDate ?? today);
      setEndDate(value?.endDate ?? today);
      setError("");
    }
    setOpen(next);
  }

  function apply(event) {
    event.preventDefault();
    const invalid = reportDateRangeError(startDate, endDate, today);
    setError(invalid);
    if (invalid) return;
    onChange({ startDate, endDate });
    setOpen(false);
  }

  return <Dialog.Root open={open} onOpenChange={changeOpen}>
    <Dialog.Trigger className="sla-filter-trigger" disabled={disabled}>
      <CalendarDays size={16} aria-hidden="true" />
      <span>{value ? `${value.startDate} – ${value.endDate} WIB` : placeholder}</span>
    </Dialog.Trigger>
    <Dialog.Portal>
      <Dialog.Overlay className="sla-picker-scrim" />
      <Dialog.Content className="sla-picker">
        <div className="sla-picker-heading">
          <Dialog.Title>Rentang tanggal laporan</Dialog.Title>
          <Dialog.Close aria-label="Tutup pemilih tanggal"><X size={18} /></Dialog.Close>
        </div>
        <Dialog.Description className="sla-muted">
          Kedua tanggal dihitung dalam WIB. Maksimal 31 hari. Hari ini dihitung hingga waktu laporan.
        </Dialog.Description>
        <form className="sla-date-range" onSubmit={apply} noValidate>
          {calendar ? <RangeCalendar start={startDate} end={endDate} max={max}
            onPick={(first, date) => {
              if (first) setStartDate(date);
              else setEndDate(date);
              setError("");
            }} /> : <>
          <label>Tanggal mulai<input className="sla-target-input" type="date" min="1970-01-01" max={max}
            required value={startDate} onChange={event => { setStartDate(event.target.value); setError(""); }} /></label>
          <label>Tanggal akhir<input className="sla-target-input" type="date" min="1970-01-01" max={max}
            required value={endDate} onChange={event => { setEndDate(event.target.value); setError(""); }} /></label>
          </>}
          {error && <p role="alert">{error}</p>}
          <div className="sla-date-range-actions">
            <button type="submit" className="nw-btn-secondary">Terapkan rentang</button>
            {value && <button type="button" className="nw-btn-secondary" onClick={() => { onChange(null); setOpen(false); }}>
              Gunakan bulan laporan
            </button>}
          </div>
        </form>
      </Dialog.Content>
    </Dialog.Portal>
  </Dialog.Root>;
}
