import { PageScope } from "../components/PageScope";
import { FileText as HeaderIcon } from "lucide-react";
import { StatusBadge } from "@/components/StatusBadge";
import { Globe as ScopeIcon, List as ListIcon } from "lucide-react";
import { ContentState } from "@/components/ContentState";
import { useToast } from "../components/useToast";
import { useState } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import { CalendarDays, ChevronDown, Download, RefreshCw, ChartNoAxesCombined, LockKeyhole, Activity, ShieldCheck, Clock3, SlidersHorizontal, Globe2 } from "lucide-react";
import { jakartaMonth } from "../lib/period";
import { wsApi } from "../lib/webshield_api";
import { api } from "../lib/api";
import { saveDownload } from "../lib/download";
import { ReportDateRangePicker } from "../components/AnalyticsFilters";
import { DataSelect } from "../components/data-tools/Controls";
import "./noc-dashboard.css";
import "./reports.css";

const reports = [
  { kind: "WebShield", tone: "blue", category: "Keamanan & temuan", icon: ShieldCheck, scope: "Semua temuan", description: "Temuan tersimpan dan keputusan operator." },
  { kind: "Monitoring", tone: "green", category: "Uptime & performa", icon: Activity, scope: "Filter domain", description: "100 observasi terbaru sesuai filter domain." },
  { kind: "SLA", tone: "amber", category: "Ketersediaan & insiden", icon: Clock3, scope: "Domain dan periode", description: "Metrik dan insiden pada periode yang dipilih. Data kosong tetap berstatus tidak diketahui." },
  { kind: "Performa", tone: "blue", category: "Performa aplikasi", icon: ChartNoAxesCombined, scope: "Domain dan periode", description: "Tren harian, persentil latensi, dan perubahan penting terhadap periode pembanding." },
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
  return <div className="data-field">
    <span id="report-month-label">Bulan laporan · WIB</span>
    <Dialog.Root open={open} onOpenChange={next => { if (next) setDraftYear(year); setOpen(next); }}>
      <Dialog.Trigger className="data-control report-filter" disabled={disabled} aria-labelledby="report-month-label report-month-value">
        <CalendarDays size={16} aria-hidden="true" />
        <span id="report-month-value" className="report-filter-value">{months[Number(month) - 1]} {year}</span><ChevronDown size={16} aria-hidden="true" />
      </Dialog.Trigger>
      <Dialog.Portal>
        <Dialog.Overlay className="data-overlay" />
        <Dialog.Content className="data-dialog space-y-4">
          <Dialog.Title><CalendarDays size={19} aria-hidden="true" />Pilih bulan laporan</Dialog.Title>
          <Dialog.Description className="data-muted">Tentukan bulan laporan dalam zona waktu Asia/Jakarta.</Dialog.Description>
          <label className="data-field"><span>Tahun</span>
            <input className="data-control" inputMode="numeric" value={draftYear} onChange={event => setDraftYear(event.target.value)} />
          </label>
          {!validYear && <p role="alert">Masukkan tahun positif minimal empat digit.</p>}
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
    </Dialog.Root>
  </div>;
}

export function ReportsPage({ domains = [] }) {
  const [domain, setDomain] = useState("");
  const [period, setPeriod] = useState(jakartaMonth);
  const [range, setRange] = useState(null);
  const [pending, setPending] = useState("");
  const [error, setError] = useState("");
  const notify = useToast();
  async function download(kind) {
    if (pending) return;
    setPending(kind); setError("");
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
      saveDownload(blob, `AppMon-${kind}.pdf`);
      notify(`Laporan ${kind} siap diunduh`, `AppMon-${kind}.pdf`, { pdf: true });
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
        <PageScope icon={HeaderIcon}>Pelaporan</PageScope>
        <h1>Laporan PDF</h1>
        <StatusBadge tone="info" icon={ListIcon}>{reports.length} jenis</StatusBadge>
        <p className="data-muted">Unduh hasil tersimpan. Waktu observasi dan batas data tercantum di setiap PDF.</p>
      </header>

      <section className="report-scope" aria-labelledby="report-scope">
        <h2 id="report-scope"><SlidersHorizontal size={18} aria-hidden="true" />Cakupan laporan</h2>
        <div className="report-filters">
          <div className="report-domain">
            <Globe2 size={16} aria-hidden="true" />
            <DataSelect label="Domain laporan" options={domainOptions} value={domain ? "domain:" + domain : "all"}
              onValueChange={value => setDomain(value === "all" ? "" : value.slice("domain:".length))} disabled={!!pending} />
          </div>
          <ReportMonth value={period} onChange={value => { setPeriod(value); setRange(null); }} disabled={!!pending} />
          <div className="data-field report-range">
            <span>Rentang tanggal · WIB</span>
            <ReportDateRangePicker value={range} onChange={setRange} disabled={!!pending} placeholder="Gunakan rentang khusus" />
            <ChevronDown size={16} aria-hidden="true" />
          </div>
        </div>
        <p className="report-filter-summary" aria-live="polite">
          Aktif · {domain || "Semua domain"} / {periodLabel}{!range && " WIB"}
        </p>
      </section>

      <section aria-labelledby="report-list">
        <div className="report-grid report-list-header">
          <h2 id="report-list">Pilih laporan</h2>
          <span className="data-muted report-scope-column" aria-hidden="true">Cakupan</span>
          <span className="data-muted report-scope-column" aria-hidden="true">Dokumen PDF</span>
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
            <p id={`report-scope-${kind}`} className="report-card-scope"><StatusBadge tone={kind === "Performa" && !domain ? "warn" : "info"} icon={kind === "Performa" && !domain ? undefined : ScopeIcon}><span className="sr-only">Cakupan: </span>{kind === "Performa" && !domain ? "Pilih satu domain" : scope}</StatusBadge></p>
            <button className="data-action report-download" type="button"
              data-action={kind === "Performa" ? "primary" : "secondary"}
              aria-label={pending === kind ? "Menyiapkan PDF " + kind : "Unduh PDF " + kind}
              aria-describedby={`report-scope-${kind}`} aria-busy={pending === kind}
              disabled={!!pending || (kind === "Performa" && !domain)} onClick={() => download(kind)}>
              {pending === kind ? <><RefreshCw className="animate-spin" size={16} aria-hidden="true" />Menyiapkan…</>
                : <><Download size={16} aria-hidden="true" />Unduh PDF</>}
            </button>
          </li>)}
        </ul>
      </section>

      {error && <ContentState kind="error" compact title={error} />}
      <p className="report-note data-muted">
        <span>Laporan yang melebihi batas data ditolak. Laporan WebShield juga tersedia dari menu WebShield → Laporan.</span>
      </p>
    </div>
  </div>;
}
