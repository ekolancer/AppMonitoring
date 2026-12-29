import { useState } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import { CalendarDays, ChevronDown, Download, FileText, LockKeyhole, Activity, Shield, Clock3, FileSearch, Globe2, Info } from "lucide-react";
import { jakartaMonth } from "../lib/period";
import { wsApi } from "../lib/webshield_api";
import { api } from "../lib/api";
import { saveDownload } from "../lib/download";
import { ReportDateRangePicker } from "../components/AnalyticsFilters";
import { DataSelect } from "../components/data-tools/Controls";
import "./reports.css";

const reports = [
  { kind: "WebShield", tone: "blue", category: "Keamanan & Temuan", icon: Shield, scope: "Semua temuan", description: "Temuan tersimpan dan keputusan operator." },
  { kind: "Monitoring", tone: "green", category: "Uptime & Performa", icon: Activity, scope: "Ikuti filter domain", description: "100 observasi terbaru sesuai filter domain." },
  { kind: "SLA", tone: "amber", category: "Ketersediaan & Insiden", icon: Clock3, scope: "Ikuti domain & periode", description: "Metrik dan insiden pada periode yang dipilih. Data kosong tetap berstatus tidak diketahui." },
  { kind: "Performa", tone: "blue", category: "Performa aplikasi", icon: Activity, scope: "Pilih satu domain & periode", description: "Tren harian, persentil latensi, dan perubahan penting terhadap periode pembanding." },
  { kind: "SSL", tone: "red", category: "Sertifikat & TLS", icon: LockKeyhole, scope: "Semua domain", description: "Domain dengan TLS tidak valid atau sertifikat yang berakhir dalam 30 hari." },
];
const months = Array.from({ length: 12 }, (_, month) =>
  new Intl.DateTimeFormat("id-ID", { month: "long", timeZone: "UTC" }).format(new Date(Date.UTC(2024, month, 1)))
);

function ReportMonth({ value, onChange, disabled }) {
  const [year, month] = value.split("-");
  const [draftYear, setDraftYear] = useState(year);
  const [open, setOpen] = useState(false);
  const validYear = /^\d{4,}$/.test(draftYear) && Number.isSafeInteger(Number(draftYear)) && Number(draftYear) > 0;
  return <Dialog.Root open={open} onOpenChange={next => { if (next) setDraftYear(year); setOpen(next); }}>
      <Dialog.Trigger className="data-control report-filter" disabled={disabled} aria-labelledby="report-month-label report-month-value">
        <span id="report-month-label" className="report-filter-label"><CalendarDays size={17} aria-hidden="true" />Bulan laporan · WIB</span>
        <span id="report-month-value" className="report-filter-value">{months[Number(month) - 1]} {year}</span><ChevronDown size={16} aria-hidden="true" />
      </Dialog.Trigger>
      <Dialog.Portal>
        <Dialog.Overlay className="data-overlay" />
        <Dialog.Content className="data-dialog space-y-4">
          <Dialog.Title>Pilih bulan laporan</Dialog.Title>
          <Dialog.Description className="data-muted">Tentukan bulan laporan dalam zona waktu Asia/Jakarta.</Dialog.Description>
          <label className="data-field"><span>Tahun</span>
            <input className="data-control" inputMode="numeric" value={draftYear} onChange={event => setDraftYear(event.target.value)} />
          </label>
          <div className="grid grid-cols-2 gap-2 sm:grid-cols-3">
            {months.map((label, index) => {
              const key = String(index + 1).padStart(2, "0");
              const selected = draftYear === year && month === key;
              return <button key={label} type="button" aria-pressed={selected}
                className={"data-action" + (selected ? " data-action-primary" : "")} disabled={!validYear || disabled}
                onClick={() => { onChange(draftYear + "-" + key); setOpen(false); }}>{label}</button>;
            })}
          </div>
          <Dialog.Close className="data-action">Batal</Dialog.Close>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>;
}

export function ReportsPage({ domains = [] }) {
  const [domain, setDomain] = useState("");
  const [period, setPeriod] = useState(jakartaMonth);
  const [range, setRange] = useState(null);
  const [pending, setPending] = useState("");
  const [error, setError] = useState("");
  const [success, setSuccess] = useState("");
  async function download(kind) {
    if (pending) return;
    setPending(kind); setError(""); setSuccess("");
    try {
      const [year, month] = period.split("-").map(Number);
      const loaders = {
        WebShield: () => wsApi.generateReport(),
        Monitoring: () => api.exportPdf(domain),
        SLA: () => api.exportSlaPdf(year, month, domain, { range }),
        Performa: () => api.exportPerformancePdf(year, month, domain, { range }),
        SSL: () => api.exportSslCriticalPdf(),
      };
      const blob = await loaders[kind]();
      saveDownload(blob, `AppMon-${kind}.pdf`); setSuccess(`Laporan ${kind} siap diunduh.`);
    } catch (e) { setError(e.message); } finally { setPending(""); }
  }
  const domainOptions = [
    { value: "all", label: "Semua domain" },
    ...domains.map(d => ({ value: "domain:" + d.domain, label: d.domain })),
  ];
  const [year, month] = period.split("-");
  const periodLabel = range ? `${range.startDate} – ${range.endDate} WIB` : `${months[Number(month) - 1]} ${year}`;

  return <div className="data-page reports-page">
    <div className="data-stack">
      <header className="report-intro">
        <span className="report-header-icon"><FileText size={19} aria-hidden="true" /></span>
        <h1>Laporan PDF</h1>
        <p className="data-muted">Unduh laporan dari hasil tersimpan. Waktu observasi dan batas data tercantum di PDF.</p>
        <span className="report-badge">{reports.length} jenis laporan tersedia · Format PDF</span>
      </header>

      <section className="report-scope" aria-labelledby="report-scope">
        <div className="report-scope-title">
          <FileSearch size={25} aria-hidden="true" />
          <div><h2 id="report-scope">Cakupan laporan</h2><p className="data-muted">Filter domain berlaku untuk Monitoring, SLA, dan Performa. Periode berlaku untuk SLA dan Performa.</p></div>
        </div>
        <div className="report-filters">
          <DataSelect label="Domain laporan" inlineIcon={Globe2} options={domainOptions} value={domain ? "domain:" + domain : "all"}
            onValueChange={value => setDomain(value === "all" ? "" : value.slice("domain:".length))} disabled={!!pending} />
          <ReportMonth value={period} onChange={value => { setPeriod(value); setRange(null); }} disabled={!!pending} />
          <ReportDateRangePicker value={range} onChange={setRange} disabled={!!pending} />
          <p className="report-badge report-filter-summary" aria-live="polite">
            Filter aktif: {domain || "Semua domain"} · {periodLabel}
          </p>
        </div>
      </section>

      <section aria-labelledby="report-list">
        <div className="report-grid report-list-header">
          <h2 id="report-list">Pilih laporan</h2>
          <span className="data-muted report-scope-column" aria-hidden="true">Cakupan</span>
        </div>
        <ul className="report-list">
          {reports.map(({ kind, tone, category, icon: Icon, scope, description }) => <li key={kind} className="report-grid report-card" data-tone={tone}>
            <div className="report-card-content">
              <span className="report-card-icon"><Icon size={25} aria-hidden="true" /></span>
              <div className="min-w-0">
                <div className="report-card-heading"><h3>{kind}</h3><span className="report-badge report-accent">{category}</span></div>
                <p className="data-muted">{description}</p>
              </div>
            </div>
            <p className="report-badge report-accent report-card-scope"><span className="sr-only">Cakupan: </span>{scope}</p>
            <button className="data-action report-download" type="button" disabled={!!pending || (kind === "Performa" && !domain)} onClick={() => download(kind)}>
              <Download size={16} aria-hidden="true" />{pending === kind ? "Menyiapkan…" : `Unduh PDF ${kind}`}
            </button>
          </li>)}
        </ul>
      </section>

      {error && <p role="alert" className="data-panel text-nw-danger">{error}</p>}
      {success && <p role="status" className="data-panel">{success}</p>}
      <p className="report-note data-muted">
        <Info size={18} aria-hidden="true" />
        <span>Laporan yang melebihi batas data ditolak. Laporan WebShield juga tersedia dari menu WebShield → Laporan.</span>
      </p>
    </div>
  </div>;
}
