import { useCallback, useEffect, useState } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import { wsApi } from "../lib/webshield_api";
import { api } from "../lib/api";
import { saveDownload } from "../lib/download";
import { useRole } from "../context/AuthContext";
const input = "nw-input block w-full mt-2 min-h-11";
const button = "nw-btn-secondary min-h-11";
function Evidence({ value }) { return <pre className="text-xs whitespace-pre-wrap break-all leading-relaxed">{JSON.stringify(value, null, 2)}</pre>; }
function useCollection(load) {
  const [snapshot, setSnapshot] = useState(null);
  const [failure, setFailure] = useState(null);
  const [revision, setRevision] = useState(0);
  useEffect(() => {
    const controller = new AbortController();
    load({ signal: controller.signal }).then(data => { setSnapshot({ load, data }); setFailure(null); }).catch(e => { if (!controller.signal.aborted) setFailure({ load, message: e.message }); });
    return () => controller.abort();
  }, [load, revision]);
  return { value: snapshot?.load === load ? snapshot.data : null, error: failure?.load === load ? failure.message : "", refresh: () => setRevision(n => n + 1) };
}
function Confirm({ request, close, execute, pending }) {
  return <Dialog.Root open={!!request} onOpenChange={open => { if (!open) close(); }}><Dialog.Portal><Dialog.Overlay className="fixed inset-0 z-50 bg-black/60" /><Dialog.Content className="fixed z-50 top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 nw-card p-6 w-[calc(100%_-_2rem)] max-w-md space-y-4"><Dialog.Title className="font-semibold">{request?.title}</Dialog.Title><Dialog.Description className="text-sm text-nw-text-secondary">{request?.description}</Dialog.Description><div className="flex flex-wrap gap-3"><Dialog.Close className={button}>Batal</Dialog.Close><button className={button} disabled={pending} onClick={execute}>Konfirmasi</button></div></Dialog.Content></Dialog.Portal></Dialog.Root>;
}
function Agents({ isAdmin }) {
  const { value, error, refresh } = useCollection(wsApi.getAgents);
  const [message, setMessage] = useState("");
  const [secret, setSecret] = useState(null);
  const [pending, setPending] = useState(false);
  const [confirmation, setConfirmation] = useState(null);
  async function act(operation) {
    setPending(true); setMessage("");
    try { const data = await operation(); if (data.api_key) setSecret(data); refresh(); setMessage("Perubahan agent tersimpan."); }
    catch (e) { setMessage(e.message); } finally { setPending(false); setConfirmation(null); }
  }
  return <section className="space-y-5"><p className="text-sm text-nw-text-secondary">Status online berdasarkan heartbeat server. Pencabutan key menghentikan akses agent dan mempertahankan histori temuan.</p>{isAdmin && <form className="nw-card p-5 grid sm:grid-cols-2 gap-4" onSubmit={e => { e.preventDefault(); const data = new FormData(e.currentTarget); act(() => wsApi.registerAgent({ name: data.get("name"), ...(data.get("hostname").trim() ? { server_hostname: data.get("hostname").trim() } : {}), ...(data.get("ip").trim() ? { server_ip: data.get("ip").trim() } : {}) })); }}><label className="text-sm">Nama agent<input name="name" required maxLength={128} className={input} /></label><label className="text-sm">Hostname server<input name="hostname" maxLength={253} className={input} /></label><label className="text-sm">IP server<input name="ip" maxLength={64} className={input} /></label><button className={button + " self-end"} disabled={pending}>Daftarkan agent</button></form>}
    {secret && <div role="status" className="nw-card p-5 space-y-3"><p>Credential ditampilkan sekali. Simpan pada konfigurasi agent sebelum menutup pesan ini.</p><p className="break-all text-sm">Agent: {secret.agent_id}</p><code className="block break-all select-all">{secret.api_key}</code><button className={button} onClick={() => setSecret(null)}>Tutup credential</button></div>}
    {(error || message) && <p role="status" className="text-sm">{error || message}</p>}{!value && !error && <p role="status">Memuat agent…</p>}{value?.length === 0 && <p>Belum ada agent terdaftar.</p>}{Array.isArray(value) && value.map(agent => <article className="nw-card p-5 space-y-3" key={agent.id}><h3 className="font-semibold break-all">{agent.name} · {agent.status}</h3><p className="text-sm break-all">{agent.hostname || agent.server_hostname || "Hostname unknown"} · {agent.ip || agent.server_ip || "IP unknown"}</p><p className="text-sm">Heartbeat: {agent.last_heartbeat || "Belum pernah"} · versi {agent.version || "unknown"}</p>{agent.watch_dirs?.length > 0 && <p className="text-sm break-all">Watch roots: {agent.watch_dirs.join(", ")}</p>}{isAdmin && agent.status !== "revoked" && <div className="flex flex-wrap gap-3"><button disabled={pending} className={button} onClick={() => setConfirmation({ title: "Rotasi credential agent?", description: "Key lama langsung tidak berlaku. Key baru ditampilkan sekali dan perlu dipasang pada agent.", run: () => wsApi.rotateAgent(agent.id) })}>Rotasi key</button><button disabled={pending} className={button} onClick={() => setConfirmation({ title: "Cabut akses agent?", description: "Agent tidak dapat mengirim heartbeat atau hasil dengan key ini. Histori tetap disimpan.", run: () => wsApi.deleteAgent(agent.id) })}>Cabut akses</button></div>}</article>)}<Confirm pending={pending} request={confirmation} close={() => setConfirmation(null)} execute={() => act(confirmation.run)} /></section>;
}
function Results({ isAdmin }) {
  const [risk, setRisk] = useState("");
  const load = useCallback(options => wsApi.getResults({ risk_level: risk }, options), [risk]);
  const { value, error, refresh } = useCollection(load);
  const [detail, setDetail] = useState(null);
  const [message, setMessage] = useState("");
  const [pending, setPending] = useState(false);
  async function open(id) { setMessage(""); setPending(true); try { setDetail(await wsApi.getResultDetail(id)); } catch (e) { setMessage(e.message); } finally { setPending(false); } }
  async function triage(e) { e.preventDefault(); const data = new FormData(e.currentTarget); setPending(true); setMessage(""); try { await wsApi.updateResultAction(detail.id, data.get("action"), data.get("reason")); setDetail(await wsApi.getResultDetail(detail.id)); refresh(); setMessage("Keputusan operator tersimpan; tidak ada aksi filesystem."); } catch (err) { setMessage(err.message); } finally { setPending(false); } }
  return <section className="space-y-5"><p className="text-sm text-nw-text-secondary">Evidence dan skor menunjukkan hasil deteksi, bukan bukti otomatis malware. Triage hanya mencatat keputusan operator. Paket ini bekerja dalam mode deteksi; karantina filesystem tidak tersedia.</p><label className="text-sm block max-w-xs">Filter risiko<select className={input} value={risk} onChange={e => { setRisk(e.target.value); setDetail(null); }}><option value="">Semua risiko</option>{["critical", "high", "medium", "low"].map(level => <option key={level}>{level}</option>)}</select></label>{(error || message) && <p role="status">{error || message}</p>}{!value && !error && <p role="status">Memuat temuan…</p>}{value?.length === 0 && <p>Belum ada temuan yang cocok.</p>}{Array.isArray(value) && value.map(item => <article key={item.id} className="nw-card p-5 space-y-3"><h3 className="font-semibold break-all">{item.file_path || item.url || item.id}</h3><p className="text-sm">Severity {item.risk_level || item.severity || "unknown"} · skor {item.risk_score ?? item.score ?? "unknown"} · keputusan {item.status || "unknown"}</p><p className="text-sm break-all">Observasi {item.scanned_at || item.observed_at || item.created_at || "unknown"}</p><button className={button} disabled={pending} onClick={() => open(item.id)}>Lihat evidence</button></article>)}
    {detail && <section className="nw-card p-5 space-y-5" aria-label="Detail evidence"><h3 className="font-semibold">Evidence temuan</h3><Evidence value={detail} />{isAdmin && <form onSubmit={triage} className="space-y-4"><label className="text-sm block">Keputusan operator<select name="action" className={input}><option value="acknowledge">Acknowledged</option><option value="fp">False positive</option><option value="whitelist">Whitelist</option></select></label><label className="text-sm block">Alasan triage<textarea name="reason" required minLength={1} maxLength={1000} className={input} /></label><button disabled={pending} className={button}>Simpan triage</button></form>}</section>}
  </section>;
}
function Rules({ isAdmin }) {
  const { value, error, refresh } = useCollection(wsApi.getRules);
  const [editing, setEditing] = useState(null);
  const [message, setMessage] = useState("");
  const [pending, setPending] = useState(false);
  const [confirmation, setConfirmation] = useState(null);
  async function execute(operation) { setPending(true); setMessage(""); try { await operation(); refresh(); setMessage("Perubahan rule tersimpan. Status validasi/publikasi ditampilkan pada daftar."); setEditing(null); } catch (e) { setMessage(e.message); } finally { setPending(false); setConfirmation(null); } }
  function submit(e) { e.preventDefault(); const data = new FormData(e.currentTarget); const body = { content: data.get("content"), category: data.get("category") }; execute(() => editing ? wsApi.updateRule(editing.id, body) : wsApi.createRule({ ...body, name: data.get("name"), is_active: data.get("active") === "on" })); }
  return <section className="space-y-5"><p className="text-sm text-nw-text-secondary">Rule draft belum menjadi rule aktif. Aktivasi memerlukan validasi compiler; kegagalan tidak mengganti publikasi yang sudah valid.</p>{isAdmin && <form key={editing?.id || "create"} className="nw-card p-5 space-y-4" onSubmit={submit}><h3 className="font-semibold">{editing ? "Edit rule" : "Rule baru"}</h3>{!editing && <label className="text-sm block">Nama rule<input name="name" required maxLength={128} className={input} /></label>}<label className="text-sm block">Kategori<input name="category" required defaultValue={editing?.category || "custom"} maxLength={64} className={input} /></label><label className="text-sm block">Konten YARA<textarea name="content" required defaultValue={editing?.content || ""} maxLength={65536} rows={8} className={input + " font-mono text-xs"} /></label>{!editing && <label className="text-sm flex items-center gap-3"><input type="checkbox" name="active" className="w-5 h-5" />Aktifkan setelah lolos validasi</label>}<div className="flex gap-3"><button className={button} disabled={pending}>Simpan rule</button>{editing && <button type="button" className={button} onClick={() => setEditing(null)}>Batal edit</button>}</div></form>}{(error || message) && <p role="status">{error || message}</p>}{value?.length === 0 && <p>Belum ada rule.</p>}{Array.isArray(value) && value.map(rule => <article className="nw-card p-5 space-y-3" key={rule.id}><h3 className="font-semibold break-all">{rule.name}</h3><p className="text-sm">{rule.category} · versi {rule.version ?? "unknown"} · {rule.is_active ? "aktif" : "draft/nonaktif"} · validasi {rule.validation_status || "unknown"}</p><details><summary className="py-3 cursor-pointer min-h-11">Konten rule</summary><pre className="text-xs whitespace-pre-wrap break-all">{rule.content}</pre></details>{isAdmin && <div className="flex flex-wrap gap-3"><button disabled={pending} className={button} onClick={() => setEditing(rule)}>Edit</button><button disabled={pending} className={button} onClick={() => execute(() => wsApi.updateRule(rule.id, { is_active: !rule.is_active }))}>{rule.is_active ? "Nonaktifkan" : "Validasi & aktifkan"}</button><button disabled={pending} className={button} onClick={() => setConfirmation({ title: "Hapus rule?", description: "Rule dihapus dari koleksi setelah validasi publikasi berhasil.", run: () => wsApi.deleteRule(rule.id) })}>Hapus</button></div>}</article>)}<Confirm pending={pending} request={confirmation} close={() => setConfirmation(null)} execute={() => execute(confirmation.run)} /></section>;
}
function Blackbox({ isAdmin, domains, username }) {
  const [job, setJob] = useState(() => {
    try { return JSON.parse(sessionStorage.getItem(`appmon:blackbox:${username}`) || "null"); } catch { return null; }
  });
  useEffect(() => {
    try { if (job) sessionStorage.setItem(`appmon:blackbox:${username}`, JSON.stringify({ id: job.id, status: job.status })); } catch { /* Accepted job status remains available on the server. */ }
  }, [job, username]);
  const [error, setError] = useState("");
  const [pending, setPending] = useState(false);
  const pendingId = job && !["completed", "failed", "cancelled"].includes(job.status) ? job.id : null;
  useEffect(() => {
    if (!pendingId) return;
    const controller = new AbortController(); let active = false;
    async function poll() { if (active) return; active = true; try { const value = await api.getJob(pendingId, { signal: controller.signal }); if (!controller.signal.aborted) setJob({ ...value, id: pendingId }); } catch (e) { if (!controller.signal.aborted) setError(e.message); } finally { active = false; } }
    poll(); const timer = setInterval(poll, 2000); return () => { controller.abort(); clearInterval(timer); };
  }, [pendingId]);
  async function submit(e) { e.preventDefault(); setError(""); setPending(true); const data = new FormData(e.currentTarget); try { const accepted = await wsApi.triggerBlackboxScan(data.get("url")); setJob({ id: accepted.job_id, status: accepted.status }); } catch (err) { setError(err.message); } finally { setPending(false); } }
  return <section className="nw-card p-5 space-y-4"><h2 className="font-semibold">Blackbox detection</h2><p className="text-sm text-nw-text-secondary">Periksa target terdaftar yang diotorisasi admin. Keyword dan fingerprint dicatat sebagai evidence; hasil tidak otomatis membuktikan malware.</p>{isAdmin && <form onSubmit={submit} className="space-y-4"><label className="text-sm block">URL target<input name="url" type="url" required list="webshield-targets" className={input} placeholder="https://domain-terdaftar" /><datalist id="webshield-targets">{domains.map(d => <option key={d.domain} value={`https://${d.domain}`} />)}</datalist></label><button disabled={pending || !!pendingId} className={button}>Mulai blackbox scan</button></form>}{error && <p role="alert">{error}</p>}{job && <div role="status"><p className="break-all">Job {job.id}: {job.status}</p><p className="text-sm">Progress {job.progress?.completed ?? job.completed ?? 0}/{job.progress?.total ?? job.total ?? "unknown"} · gagal {job.progress?.failed ?? job.failed ?? 0}</p>{job.error_code && <p>{job.error_code}</p>}{job.results?.length > 0 && <details><summary className="py-3 cursor-pointer min-h-11">Hasil per target</summary><Evidence value={job.results} /></details>}</div>}<p className="text-sm">Hasil selesai tersedia pada tab Temuan.</p></section>;
}
function Reports() {
  const [message, setMessage] = useState(""); const [pending, setPending] = useState(false);
  async function download() { setPending(true); setMessage(""); try { saveDownload(await wsApi.generateReport(), "AppMon-WebShield.pdf"); setMessage("PDF WebShield siap diunduh."); } catch (e) { setMessage(e.message); } finally { setPending(false); } }
  return <section className="nw-card p-5 space-y-4"><h2 className="font-semibold">Laporan WebShield</h2><p className="text-sm text-nw-text-secondary">Laporan mengambil temuan tersimpan dan keputusan operator. Laporan tidak memulai scan.</p><button className={button} disabled={pending} onClick={download}>{pending ? "Menyiapkan…" : "Unduh PDF WebShield"}</button>{message && <p role="status">{message}</p>}</section>;
}
function Overview() {
  const { value, error, refresh } = useCollection(wsApi.getDashboardStats);
  return <section className="nw-card p-5 space-y-4"><h2 className="font-semibold">Ringkasan WebShield</h2><button className={button} onClick={refresh}>Muat ringkasan</button>{error && <p role="alert">{error}</p>}{value ? <><dl className="grid sm:grid-cols-2 gap-4">{[["Agent terdaftar", value.agents?.total], ["Agent online", value.agents?.online], ["Hasil scan tersimpan", value.scans?.total], ["Alert kritis belum diakui", value.scans?.critical_alerts]].map(([label, count]) => <div key={label} className="border-b border-nw-border pb-3"><dt className="text-sm text-nw-text-secondary">{label}</dt><dd className="text-xl font-semibold mt-2">{count ?? "unknown"}</dd></div>)}</dl><p className="text-sm">Scan terakhir: {value.last_scan_time || "Belum ada"}</p>{value.risk_map?.length > 0 && <div className="space-y-3"><h3 className="font-medium">Temuan berisiko tinggi per agent</h3>{value.risk_map.map(item => <p className="text-sm break-all" key={item.agent_id}>{item.agent_name}: {item.high_risks ?? "unknown"}</p>)}</div>}</> : !error && <p role="status">Memuat ringkasan…</p>}<p className="text-sm text-nw-text-secondary">Tidak ada klaim karantina filesystem sebelum command dikonfirmasi agent.</p></section>;
}
export function WebShieldPage({ domains = [], username }) {
  const { isAdmin } = useRole();
  const [tab, setTab] = useState("Ringkasan");
  return <div className="h-full overflow-y-auto p-4 sm:p-8 space-y-6"><header><h1 className="text-xl font-semibold">WebShield</h1><p className="text-sm text-nw-text-secondary mt-2">Agent, evidence deteksi dan keputusan operator.</p></header><nav aria-label="Bagian WebShield" className="flex flex-wrap gap-2">{["Ringkasan", "Agent", "Temuan", "Rules", "Blackbox", "Laporan"].map(name => <button className={tab === name ? "nw-btn-primary min-h-11" : button} key={name} aria-current={name === tab ? "page" : undefined} onClick={() => setTab(name)}>{name}</button>)}</nav>{tab === "Ringkasan" ? <Overview /> : tab === "Agent" ? <Agents isAdmin={isAdmin} /> : tab === "Temuan" ? <Results isAdmin={isAdmin} /> : tab === "Rules" ? <Rules isAdmin={isAdmin} /> : tab === "Blackbox" ? <Blackbox isAdmin={isAdmin} domains={domains} username={username} /> : <Reports />}</div>;
}
