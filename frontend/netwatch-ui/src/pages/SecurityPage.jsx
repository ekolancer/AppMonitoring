import { useEffect, useState } from "react";
import { api } from "../lib/api";
import { useRole } from "../context/AuthContext";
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
  return <div className="h-full overflow-y-auto p-4 sm:p-8 space-y-6"><header><h1 className="text-xl font-semibold">Security scan</h1><p className="text-sm text-nw-text-secondary mt-2">TLS, header, path dan port pada domain terdaftar mengikuti kebijakan target admin. Skor adalah indikator; periksa evidence sebelum mengambil keputusan.</p></header>
    <section className="nw-card p-5 space-y-4" aria-label="Kontrol security scan"><div className="flex flex-wrap items-end gap-3"><label className="text-sm min-w-0 flex-1">Domain scan<select className="nw-input block w-full mt-2 min-h-11" value={domain} onChange={e => setDomain(e.target.value)}><option value="">Pilih domain</option>{domains.map(d => <option key={d.domain}>{d.domain}</option>)}</select></label><button className="nw-btn-secondary min-h-11" onClick={() => setReload(n => n + 1)}>Muat hasil</button>{isAdmin && <><button className="nw-btn-primary min-h-11" disabled={busy || !!pendingId || !domain} onClick={() => scan(false)}>Scan domain</button><button className="nw-btn-secondary min-h-11" disabled={busy || !!pendingId || !domains.length} onClick={() => scan(true)}>Scan semua</button></>}</div>
      {job && <div role="status" className="text-sm break-words"><p>Job {job.id}: {job.status}</p><p>Progress {job.progress?.completed ?? job.completed ?? 0}/{job.progress?.total ?? job.total ?? "unknown"} · gagal {job.progress?.failed ?? job.failed ?? 0}</p>{job.error_code && <p>{job.error_code}</p>}</div>}{notice && <p role="status" className="text-sm">{notice}</p>}{error && <p role="alert" className="text-sm">{error}</p>}
    </section>
    {data && <section className="nw-card p-5 space-y-4" aria-label="Hasil security scan"><h2 className="font-semibold break-all">{domain}</h2><p className="text-sm">Skor {data.overall_score ?? "unknown"} · grade {data.overall_grade ?? "unknown"} · kelengkapan {data.completeness ?? "unknown"}</p><p className="text-sm text-nw-text-secondary">Observasi: {data.scanned_at || data.checked_at || data.timestamp || "unknown"}. Hasil parsial tidak membuktikan target bersih.</p>{["tls", "headers", "paths", "ports", "issues", "evidence"].filter(key => data[key] != null).map(key => <details key={key} open={key === "issues"}><summary className="cursor-pointer py-3 min-h-11 font-medium">{key.toUpperCase()}</summary><pre className="text-xs whitespace-pre-wrap break-all border-t border-nw-border py-3">{JSON.stringify(data[key], null, 2)}</pre></details>)}</section>}
  </div>;
}
