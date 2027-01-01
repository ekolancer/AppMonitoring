import { PageScope } from "../components/PageScope";
import { ShieldCheck as HeaderIcon } from "lucide-react";
import { gradeV } from "../lib/helpers";
import { JobBadge, RoleBadge, StatusBadge } from "@/components/StatusBadge";
import { ContentState } from "@/components/ContentState";
import { useEffect, useState } from "react";
import { api } from "../lib/api";
import { useRole } from "../context/AuthContext";
import {
  ChevronRight, FileText, Globe, LayoutGrid, List, LockKeyhole, PanelsTopLeft,
  RefreshCw, Server, ShieldCheck, TriangleAlert,
} from "lucide-react";
import { AnalyticsSelect } from "../components/AnalyticsFilters";
import "../analytics.css";
import "./noc-dashboard.css";
import "./noc-security.css";

const sections = [
  ["issues", "Temuan · Issues", TriangleAlert, "Daftar temuan"],
  ["tls", "TLS", LockKeyhole, "Sertifikat dan koneksi"],
  ["headers", "Headers", List, "Header respons"],
  ["paths", "Paths", PanelsTopLeft, "Hasil pemeriksaan path"],
  ["ports", "Ports", Server, "Hasil pemeriksaan port"],
  ["evidence", "Bukti · Evidence", FileText, "Bukti observasi"],
];

const observationTime = new Intl.DateTimeFormat("id-ID", {
  dateStyle: "medium", timeStyle: "medium", timeZone: "Asia/Jakarta",
});

function formatTime(value) {
  if (!value) return "Tidak diketahui";
  const date = new Date(value);
  return Number.isFinite(date.getTime()) ? observationTime.format(date) + " WIB" : value;
}

function SecurityResults({ data, domain }) {
  const score = data.overall_score;
  const completeness = data.completeness;
  const partial = completeness === "partial";
  const observed = data.scanned_at || data.checked_at || data.timestamp;
  const findings = Array.isArray(data.issues) ? data.issues.length : null;
  const available = sections.filter(([key]) => data[key] != null);
  return <section className="security-results" aria-label="Hasil security scan">
    <div className="security-summary security-panel" data-quality={completeness ?? "unknown"}>
      <div className="security-score">
        <svg viewBox="0 0 120 120" aria-hidden="true">
          {Array.from({ length: 60 }, (_, i) => (
            <circle key={i} cx="60" cy="6" r="2.1" transform={`rotate(${i * 6} 60 60)`}
              fill={score != null && i < Math.round(score * 0.6) ? "currentColor" : "var(--plot-track)"} />
          ))}
        </svg>
        <strong>{score ?? "—"}</strong>
        <span>Skor / 100</span>
      </div>
      <div className="security-domain">
        <h2>{domain}</h2>
        <StatusBadge icon={ShieldCheck} tone={gradeV(typeof data.overall_grade === "string" ? data.overall_grade : null)}>Grade {data.overall_grade ?? "—"}</StatusBadge>
      </div>
      <div className="security-quality">
        <span>Kelengkapan</span>
        <strong>{partial ? "Parsial" : completeness === "complete" ? "Lengkap" :
          !completeness || completeness === "unknown" ? "Tidak diketahui" : completeness}</strong>
      </div>
      <div className="security-time">
        <span>Waktu observasi</span>
        <strong data-tip-detail="" tabIndex={0} data-noc-tip={observed}>{formatTime(observed)}</strong>
      </div>
      <p>{partial && "Hasil parsial tidak membuktikan target bersih. "}Skor adalah indikator. Tinjau bukti sebelum mengambil keputusan.</p>
    </div>
    <header><h2>Detail pemeriksaan</h2><span>Data JSON</span></header>
    {!available.length && <p>Detail pemeriksaan belum tersedia.</p>}
    {available.map(([key, label, Icon, description]) => {
      const issues = key === "issues";
      return <details key={key} className="security-panel" open={issues}>
        <summary>
          <span className="security-icon" data-warning={issues && findings > 0}><Icon size={18} /></span>
          <strong>{label}</strong>
          <span>{issues && findings != null ? findings ? findings + " temuan untuk ditinjau" : "Daftar temuan kosong" : description}</span>
          <ChevronRight size={18} aria-hidden="true" />
        </summary>
        <pre>{JSON.stringify(data[key], null, 2).split("\n").map((line, index) =>
          <span key={index}>{line}{"\n"}</span>
        )}</pre>
      </details>;
    })}
  </section>;
}

function JobStatus({ job }) {
  const completed = job.progress?.completed ?? job.completed ?? 0;
  const total = job.progress?.total ?? job.total;
  const failed = job.progress?.failed ?? job.failed ?? 0;
  const labels = { pending: "Antrean", running: "Berjalan", completed: "Selesai", failed: "Gagal", cancelled: "Dibatalkan" };
  return <div className="security-job" role="status">
    <header><strong>Job {job.id}</strong>
      <JobBadge status={job.status}>{labels[job.status] ?? job.status}</JobBadge>
    </header>
    <p>{completed} / {total ?? "—"} selesai · {failed} gagal {job.error_code && " · " + job.error_code}</p>
    {total > 0 && <progress aria-label="Progres pekerjaan" max={total} value={completed} />}
  </div>;
}

const finished = status => ["completed", "failed", "cancelled"].includes(status);
export function SecurityPage({ domains = [], username }) {
  const { isAdmin } = useRole();
  const [domain, setDomain] = useState(domains[0]?.domain || "");
  const [result, setResult] = useState(null);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [busy, setBusy] = useState(false);
  const [reload, setReload] = useState(0);
  const [job, setJob] = useState(() => {
    try { return JSON.parse(sessionStorage.getItem(`appmon:security:${username}`) || "null"); } catch { return null; }
  });
  useEffect(() => {
    if (!domain) return;
    const controller = new AbortController();
    api.securityLatest(domain, { signal: controller.signal }).then(value => { setResult({ domain, value }); setError(""); }).catch(e => { if (!controller.signal.aborted) { setResult(null); setError(e.status === 404 ? "Belum ada hasil scan tersimpan untuk domain ini." : e.message); } });
    return () => controller.abort();
  }, [domain, reload]);
  useEffect(() => {
    try { if (job) sessionStorage.setItem(`appmon:security:${username}`, JSON.stringify({ id: job.id, status: job.status })); } catch { /* Server retains accepted jobs when session storage is unavailable. */ }
  }, [job, username]);
  const pendingId = job && !finished(job.status) ? job.id : null;
  useEffect(() => {
    if (!pendingId) return;
    const controller = new AbortController();
    let active = false;
    async function poll() {
      if (active) return;
      active = true;
      try { const value = await api.getJob(pendingId, { signal: controller.signal }); if (!controller.signal.aborted) { setJob({ ...value, id: pendingId }); if (finished(value.status)) setReload(n => n + 1); } }
      catch (e) { if (!controller.signal.aborted) setError(e.message); }
      finally { active = false; }
    }
    poll(); const timer = setInterval(poll, 2000);
    return () => { controller.abort(); clearInterval(timer); };
  }, [pendingId]);
  async function scan(all) {
    setBusy(true); setError(""); setNotice("");
    try { const accepted = all ? await api.securityScanAll() : await api.securityScan(domain); setJob({ id: accepted.job_id, status: accepted.status }); setNotice("Job diterima dan tersimpan. Hasil lama tetap merupakan observasi sebelumnya sampai job selesai."); }
    catch (e) { setError(e.message); } finally { setBusy(false); }
  }
  const data = result?.domain === domain ? result.value : null;
  const options = [
    { value: "none", label: "Pilih domain" },
    ...domains.map(item => ({ value: "domain:" + item.domain, label: item.domain })),
  ];
  return <div className="security-noc">
    <header>
      <PageScope icon={HeaderIcon}>Keamanan</PageScope>
      <h1>Security scan</h1>
      <RoleBadge admin={isAdmin}>{isAdmin ? "Admin" : "Operator"}</RoleBadge>
      <p>Periksa hasil TLS, header, path, dan port untuk domain terdaftar sesuai kebijakan admin.</p>
    </header>
    <section className="security-panel security-controls" aria-label="Kontrol security scan">
      <div className="security-toolbar">
        <div className="security-picker">
          <Globe size={16} aria-hidden="true" />
          <AnalyticsSelect label="Domain scan" value={domain ? "domain:" + domain : "none"}
            onChange={value => setDomain(value === "none" ? "" : value.slice(7))} options={options} />
        </div>
        <button type="button" onClick={() => setReload(n => n + 1)}><RefreshCw size={16} />Muat hasil</button>
        {isAdmin && <div className="security-actions">
          <button type="button" className="security-primary" disabled={busy || !!pendingId || !domain}
            onClick={() => scan(false)}><ShieldCheck size={16} />Scan domain</button>
          <button type="button" disabled={busy || !!pendingId || !domains.length}
            onClick={() => scan(true)}><LayoutGrid size={16} />Scan semua</button>
        </div>}
      </div>
      {job && <JobStatus job={job} />}
      {notice && <p role="status">{notice}</p>}
      {error && <ContentState compact kind="error" title={error} />}
    </section>
    {data ? <SecurityResults key={domain} data={data} domain={domain} /> : !error &&
      <ContentState kind={domain ? "loading" : "empty"} title={domain ? "Memuat hasil tersimpan…" :
        domains.length ? "Pilih domain untuk melihat hasil tersimpan." : "Belum ada domain terdaftar."} />}
  </div>;
}
