import { useState } from "react";
import { jakartaMonth } from "../lib/period";
import { wsApi } from "../lib/webshield_api";
import { api } from "../lib/api";
import { saveDownload } from "../lib/download";
export function ReportsPage({ domains = [] }) {
  const [domain, setDomain] = useState("");
  const [period, setPeriod] = useState(jakartaMonth);
  const [pending, setPending] = useState("");
  const [error, setError] = useState("");
  const [success, setSuccess] = useState("");
  async function download(kind) {
    if (pending) return;
    setPending(kind); setError(""); setSuccess("");
    try {
      const [year, month] = period.split("-").map(Number);
      const blob = kind === "WebShield" ? await wsApi.generateReport() : kind === "SLA" ? await api.exportSlaPdf(year, month, domain) : kind === "SSL" ? await api.exportSslCriticalPdf() : await api.exportPdf(domain);
      saveDownload(blob, `AppMon-${kind}.pdf`); setSuccess(`Laporan ${kind} siap diunduh.`);
    } catch (e) { setError(e.message); } finally { setPending(""); }
  }
  return <div className="h-full overflow-y-auto p-4 sm:p-8 space-y-6"><header><h1 className="text-xl font-semibold">Laporan PDF</h1><p className="text-sm text-nw-text-secondary mt-2">Laporan memakai hasil tersimpan. Waktu observasi dan batas dataset tercantum dalam dokumen.</p></header>
    <div className="nw-card p-5 space-y-5"><div className="flex flex-wrap gap-4"><label className="text-sm min-w-0">Domain laporan<select aria-label="Domain laporan" className="nw-input block mt-2 max-w-full" value={domain} onChange={e => setDomain(e.target.value)} disabled={!!pending}><option value="">Semua domain</option>{domains.map(d => <option key={d.domain} value={d.domain}>{d.domain}</option>)}</select></label><label className="text-sm">Bulan SLA<input aria-label="Bulan SLA" type="month" className="nw-input block mt-2" value={period} onChange={e => { if (e.target.value) setPeriod(e.target.value); }} disabled={!!pending} /></label></div>
      <div className="space-y-4">{[["WebShield", "Temuan WebShield tersimpan dan keputusan operator; filter domain tidak diterapkan."], ["Monitoring", "100 observasi terbaru yang cocok dengan filter domain."], ["SLA", "Metrik dan incident pada bulan Asia/Jakarta yang dipilih; null tetap unknown."], ["SSL", "Seluruh domain dengan TLS invalid atau sisa berlaku tercatat ≤30 hari. Filter domain tidak diterapkan."]].map(([kind, description]) => <div key={kind} className="flex flex-col sm:flex-row sm:items-center justify-between gap-3 border-b border-nw-border pb-4"><p className="text-sm text-nw-text-secondary">{description}</p><button className="nw-btn-secondary shrink-0" disabled={!!pending} onClick={() => download(kind)}>{pending === kind ? "Menyiapkan…" : `Unduh PDF ${kind}`}</button></div>)}</div>
      <p className="text-sm text-nw-text-secondary">Laporan yang melewati batas akan ditolak; tidak ada pemotongan data diam-diam. Laporan WebShield tersedia pada menu WebShield → Laporan.</p>
    </div>{error && <p role="alert">{error}</p>}{success && <p role="status">{success}</p>}
  </div>;
}
