import { useState } from "react";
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

export function AnalyticsSelect({ label, value, onChange, options }) {
  return (
    <div className="sla-filter">
      <span>{label}</span>
      <Select.Root value={value} onValueChange={onChange}>
        <Select.Trigger className="sla-filter-trigger" aria-label={label}>
          <span className="sla-filter-value"><Select.Value /></span>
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
