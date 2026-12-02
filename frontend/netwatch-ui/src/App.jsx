import { useState, useEffect, useCallback, useMemo, useRef } from "react";
import { Globe, CheckCircle2, WifiOff, ShieldAlert, Database, Bell, Menu, Settings, Users, LogOut, RefreshCw, Search, BarChart3, FileDown } from "lucide-react";
import * as Dialog from "@radix-ui/react-dialog";
import { AuthProvider, useAuth, useRole } from "./context/AuthContext";
import { LoginPage } from "./pages/LoginPage";
import { DashboardPage } from "./pages/DashboardPage";
import { DetailPage } from "./pages/DetailPage";
import { DomainManagementPage } from "./pages/DomainManagementPage";
import { AnalyticsPage } from "./pages/AnalyticsPage";
import { ReportsPage } from "./pages/ReportsPage";
import { SecurityPage } from "./pages/SecurityPage";
import { WebShieldPage } from "./pages/WebShieldPage";
import { BackupPage } from "./pages/BackupPage";
import { IncidentsPage } from "./pages/IncidentsPage";
import { HelpPage } from "./pages/HelpPage";
import { CommandPalette } from "./components/CommandPalette";
import { ThemeToggle } from "./components/ThemeToggle";
import { ThemeProvider } from "./context/ThemeProvider";
import { ConfigModal } from "./components/modals/ConfigModal";
import { UserManageModal } from "./components/modals/UserManageModal";
import { api } from "./lib/api";
import { cn } from "./lib/utils";

const terminal = (status) => ["completed", "failed", "cancelled", "unavailable"].includes(status);
function readJobs(username) {
  try {
    const value = JSON.parse(sessionStorage.getItem(`appmon:jobs:${username}`) || "[]");
    return Array.isArray(value) ? value.filter((job) => /^[a-f0-9-]{36}$/i.test(job.id) && Array.isArray(job.domains)).slice(0, 100) : [];
  } catch { return []; }
}
function storedLanguage() {
  try { return localStorage.getItem("nw-lang") || "EN"; } catch { return "EN"; }
}

function AppInner() {
  const { auth, logout, authNotice } = useAuth();
  const { isAdmin } = useRole();
  const [lang, setLang] = useState(storedLanguage);
  const [page, setPage] = useState("dashboard");
  const [filter, setFilter] = useState("all");
  const [search, setSearch] = useState("");
  const [mobileNav, setMobileNav] = useState(false);
  const [showConfig, setShowConfig] = useState(false);
  const [showUsers, setShowUsers] = useState(false);
  const [snapshot, setSnapshot] = useState(null);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState("");
  const [actionError, setActionError] = useState("");
  const [jobs, setJobs] = useState(() => readJobs(auth.username));
  const [submitting, setSubmitting] = useState(false);
  const alive = useRef(false);
  const inFlight = useRef(null);
  const id = lang === "ID";
  const text = (en, indonesia) => id ? indonesia : en;

  const refresh = useCallback(async (signal) => {
    if (inFlight.current) return;
    const pendingRequest={};
    inFlight.current=pendingRequest;
    try {
      const [results, domains, status, config, intervals] = await Promise.all([
        api.getResults({ signal }), api.getDomains({ signal }), api.getStatus({ signal }), api.getConfig({ signal }), api.getIntervals({signal}),
      ]);
      if (!signal?.aborted && alive.current) {
        setSnapshot((previous) => ({ results: results.results, domains, status, intervals, config: previous?.config.revision >= config.revision ? previous.config : config }));
        setLoadError("");
      }
    } catch (error) {
      if (error.name !== "AbortError" && alive.current) setLoadError(error.message);
    } finally {
      if(inFlight.current===pendingRequest){inFlight.current=null;if(alive.current)setLoading(false);}
    }
  }, []);

  useEffect(() => {
    alive.current = true;
    const controller = new AbortController();
    refresh(controller.signal);
    const timer = setInterval(() => { if (!document.hidden) refresh(controller.signal); }, 5000);
    const visible = () => { if (!document.hidden) refresh(controller.signal); };
    document.addEventListener("visibilitychange", visible);
    return () => { alive.current = false; controller.abort(); inFlight.current=null; clearInterval(timer); document.removeEventListener("visibilitychange", visible); };
  }, [refresh]);

  useEffect(() => {
    document.documentElement.lang=lang==="ID"?"id":"en";
    try { localStorage.setItem("nw-lang", lang); } catch { /* Language remains usable without storage. */ }
  }, [lang]);
  useEffect(() => {
    try { sessionStorage.setItem(`appmon:jobs:${auth.username}`, JSON.stringify(jobs.filter((job) => !terminal(job.status)))); } catch { /* Accepted jobs remain durable on the backend. */ }
  }, [jobs, auth.username]);

  const pendingJobIds=jobs.filter((job)=>!terminal(job.status)).map((job)=>job.id).join(",");
  useEffect(() => {
    const pending = pendingJobIds.split(",").filter(Boolean).map((jobId)=>({id:jobId}));
    if (!pending.length) return;
    const controller = new AbortController();
    let polling = false;
    async function poll() {
      if (polling || document.hidden) return;
      polling = true;
      let changed = false;
      for (const tracked of pending) {
        if (controller.signal.aborted) break;
        try {
          const job = await api.getJob(tracked.id, { signal: controller.signal });
          if (controller.signal.aborted) break;
          setJobs((current) => current.map((item) => item.id === tracked.id ? { ...item, status: job.status, progress: job.progress, error: job.error_code } : item));
          changed ||= terminal(job.status);
        } catch (error) {
          if (controller.signal.aborted) break;
          if ([403, 404].includes(error.status)) setJobs((current) => current.map((item) => item.id === tracked.id ? { ...item, status: "unavailable", error: error.message } : item));
          else setActionError(error.message);
        }
      }
      if (changed) refresh(controller.signal);
      polling = false;
    }
    poll();
    const timer = setInterval(poll, 1500);
    return () => { controller.abort(); clearInterval(timer); };
  }, [pendingJobIds, refresh]);

  const domains = useMemo(() => new Map((snapshot?.domains || []).map((domain) => [domain.domain, domain])), [snapshot?.domains]);
  const entries = useMemo(() => (snapshot?.results || []).filter((entry) => domains.has(entry.domain)).map((entry) => ({
    ...entry,
    stale: entry.stale || Boolean(loadError),
    _checking: jobs.some((job) => !terminal(job.status) && job.domains.includes(entry.domain)),
    is_active: domains.get(entry.domain).is_active,
    in_use: domains.get(entry.domain).in_use,
    environment: domains.get(entry.domain).environment,
  })), [snapshot?.results, domains, jobs, loadError]);
  const activeEntries = useMemo(() => entries.filter((entry) => entry.in_use && entry.is_active), [entries]);
  const shownEntries = activeEntries.filter((entry) => !search || entry.domain.toLowerCase().includes(search.toLowerCase()));
  const current = entries.find((entry) => entry.domain === page);
  const settings = snapshot?.config.settings;
  const known = activeEntries.filter((entry) => !entry.stale && entry.http?.online !== null && entry.http?.online !== undefined);
  const stats = { all: activeEntries.length, online: known.filter((entry) => entry.http.online).length, offline: known.filter((entry) => !entry.http.online).length, "ssl-warn": activeEntries.filter((entry) => entry.ssl?.days_remaining != null && entry.ssl.days_remaining <= (settings?.ssl_warn_days ?? 30)).length };

  function navigate(next) { setPage(next); setMobileNav(false); setSearch(""); }
  function track(accepted, checkedDomains) {
    setJobs((currentJobs) => {
      const next=[{id:accepted.job_id,status:accepted.status,domains:checkedDomains},...currentJobs.filter((job)=>job.id!==accepted.job_id)];
      return [...next.filter((job)=>!terminal(job.status)),...next.filter((job)=>terminal(job.status)).slice(0,10)];
    });
  }
  async function addDomains(values) {
    setActionError("");
    const result = await api.addDomains(values);
    await refresh();
    return result;
  }
  async function removeDomain(domain) {
    setActionError("");
    try {
      await api.removeDomain(domain, false);
      if (page === domain) navigate("dashboard");
      await refresh();
    } catch (error) { setActionError(error.message); throw error; }
  }
  async function check(domain) {
    setActionError(""); setSubmitting(true);
    try { const accepted = await api.checkOne(domain); track(accepted, [domain]); }
    catch (error) { setActionError(error.message); }
    finally { setSubmitting(false); }
  }
  async function checkAll() {
    setActionError(""); setSubmitting(true);
    try { const accepted = await api.triggerNow(); track(accepted, activeEntries.map((entry) => entry.domain)); }
    catch (error) { setActionError(error.message); }
    finally { setSubmitting(false); }
  }
  async function saveConfig(patch) {
    const result = await api.saveConfig(patch);
    setSnapshot((previous) => ({ ...previous, config: result }));
    refresh();
    return result;
  }
  const filters = [
    ["all", Globe, text("All domains", "Semua domain")], ["online", CheckCircle2, "Online"],
    ["offline", WifiOff, "Offline"], ["ssl-warn", ShieldAlert, text("SSL warning", "Peringatan SSL")],
  ];
  const navigation = <>
    <div className="h-[70px] px-5 border-b border-nw-border flex items-center gap-3">
      <img src="/NetwatchLogo.png" alt="" className="w-9 h-9 object-contain" />
      <div><div className="text-sm font-bold text-nw-text">APPMON</div><div className="text-xs text-nw-text-secondary">Domain Monitoring</div></div>
    </div>
    <nav aria-label={text("Main navigation", "Navigasi utama")} className="p-4 space-y-2 overflow-auto flex-1">
      <button onClick={() => navigate("domain-management")} className={cn("nw-nav-item w-full", page === "domain-management" && "active")}><Database size={17} /><span>{text("Domain Management", "Manajemen Domain")}</span></button>
      <p className="text-xs text-nw-text-secondary pt-4 pb-1">{text("Monitoring", "Monitoring")}</p>
      {filters.map(([key, Icon, label]) => <button key={key} onClick={() => { setFilter(key); navigate("dashboard"); }} className={cn("nw-nav-item w-full", page === "dashboard" && filter === key && "active")} aria-current={page === "dashboard" && filter === key ? "page" : undefined}><Icon size={17} /><span className="flex-1 text-left">{label}</span><span>{stats[key]}</span></button>)}
      <button onClick={() => navigate("incidents")} className={cn("nw-nav-item w-full", page === "incidents" && "active")}><Bell size={17} /><span>{text("Incidents & alerts", "Insiden & alert")}</span></button>
      <button onClick={() => navigate("analytics")} className={cn("nw-nav-item w-full", page === "analytics" && "active")}><BarChart3 size={17} /><span>SLA & time-series</span></button>
      <button onClick={() => navigate("reports")} className={cn("nw-nav-item w-full", page === "reports" && "active")}><FileDown size={17} /><span>Laporan PDF</span></button>
      {isAdmin && <button onClick={() => navigate("backups")} className={cn("nw-nav-item w-full", page === "backups" && "active")}><Database size={17} /><span>Backup & pemulihan</span></button>}
      <button onClick={() => navigate("security")} className={cn("nw-nav-item w-full", page === "security" && "active")}><ShieldAlert size={17} /><span>Security scan</span></button>
      <button onClick={() => navigate("webshield")} className={cn("nw-nav-item w-full", page === "webshield" && "active")}><ShieldAlert size={17} /><span>WebShield</span></button>
      <button onClick={() => navigate("help")} className={cn("nw-nav-item w-full", page === "help" && "active")}>{text("Help", "Bantuan")}</button>
    </nav>
    <div className="border-t border-nw-border p-4 text-xs text-nw-text-secondary space-y-2"><p>{loadError ? text("Backend unavailable; data may be stale", "Backend tidak tersedia; data mungkin lama") : snapshot ? text("Connected to Rust backend", "Terhubung ke backend Rust") : text("Connecting…", "Menghubungkan…")}</p><p>{auth.username} · {auth.role}</p></div>
  </>;

  return <div className="flex h-dvh overflow-hidden bg-nw-bg text-nw-text font-sans">
    <aside className="hidden lg:flex w-[260px] shrink-0 flex-col nw-sidebar">{navigation}</aside>
    <Dialog.Root open={mobileNav} onOpenChange={setMobileNav}><Dialog.Portal><Dialog.Overlay className="fixed inset-0 z-50 bg-black/60 lg:hidden" /><Dialog.Content className="fixed left-0 top-0 bottom-0 w-[min(280px,90vw)] z-50 nw-sidebar flex flex-col lg:hidden"><Dialog.Title className="sr-only">{text("Navigation", "Navigasi")}</Dialog.Title><Dialog.Description className="sr-only">{text("Choose a monitoring page", "Pilih halaman monitoring")}</Dialog.Description><Dialog.Close className="absolute right-2 top-2 p-2" aria-label={text("Close navigation", "Tutup navigasi")}>×</Dialog.Close>{navigation}</Dialog.Content></Dialog.Portal></Dialog.Root>
    <div className="flex flex-col min-w-0 flex-1">
      <header className="min-h-[70px] border-b border-nw-border bg-nw-surface px-3 sm:px-6 flex flex-wrap items-center gap-3 py-3">
        <button onClick={() => setMobileNav(true)} className="lg:hidden nw-btn-ghost p-2" aria-label={text("Open navigation", "Buka navigasi")}><Menu size={20} /></button>
        <label className="flex items-center gap-2 min-w-0 flex-1 order-last basis-full sm:order-none sm:basis-auto"><Search size={16} className="shrink-0" /><span className="sr-only">{text("Search domains", "Cari domain")}</span><input value={search} onChange={(event) => { setSearch(event.target.value); setPage("dashboard"); }} className="bg-transparent min-w-0 min-h-10 w-full outline-none text-sm" placeholder={text("Search domains…", "Cari domain…")} /></label>
        <select aria-label="Language" value={lang} onChange={(event) => setLang(event.target.value)} className="bg-nw-bg border border-nw-border rounded-sm p-1 text-xs"><option value="EN">EN</option><option value="ID">ID</option></select>
        <CommandPalette entries={entries} onNavigate={navigate} onOpenAdd={() => navigate("domain-management")} onOpenConfig={() => setShowConfig(true)} lang={lang} />
        <ThemeToggle lang={lang} />
        {isAdmin && <><button onClick={() => setShowConfig(true)} className="nw-btn-ghost p-2" aria-label={text("Global configuration", "Konfigurasi global")}><Settings size={18} /></button><button onClick={() => setShowUsers(true)} className="nw-btn-ghost p-2" aria-label={text("User management", "Manajemen pengguna")}><Users size={18} /></button></>}
        <button onClick={logout} className="nw-btn-ghost p-2" aria-label={text("Sign out", "Keluar")}><LogOut size={18} /></button>
      </header>
      {authNotice && <p role="status" className="p-3 text-sm border-b border-nw-border">{authNotice}</p>}
      {loadError && <div role="alert" className="p-3 border-b border-nw-danger/30 bg-nw-danger/10 text-sm flex flex-wrap gap-3 items-center"><span>{loadError} {text("Last loaded data is marked stale.", "Data terakhir ditandai lama.")}</span><button className="underline" onClick={() => refresh()}>{text("Retry", "Coba lagi")}</button></div>}
      {actionError && <div role="alert" className="p-3 text-sm bg-nw-danger/10 border-b border-nw-danger/30 flex gap-3"><span>{actionError}</span><button className="ml-auto" onClick={() => setActionError("")} aria-label={text("Dismiss error", "Tutup pesan error")}>×</button></div>}
      {jobs.length > 0 && <div className="border-b border-nw-border px-4 py-2 space-y-1 max-h-36 overflow-auto" aria-live="polite">{jobs.map((job) => <div key={job.id} className="text-xs flex flex-wrap gap-2 items-center"><RefreshCw size={12} className={!terminal(job.status) ? "animate-spin" : ""} /><span className="break-all">{job.domains.join(", ")}: {job.status}{job.progress ? ` ${job.progress.completed}/${job.progress.total}` : ""}{job.error ? ` · ${job.error}` : ""}</span><span className="text-nw-text-secondary">{job.id}</span>{terminal(job.status) && <button className="underline" onClick={() => setJobs((items) => items.filter((item) => item.id !== job.id))}>{text("Dismiss", "Tutup")}</button>}</div>)}</div>}
      <main className="flex-1 overflow-hidden relative min-h-0" aria-busy={loading || submitting}>
        {loading && !snapshot ? <div role="status" className="p-8 text-sm">{text("Loading monitoring data…", "Memuat data monitoring…")}</div> : !snapshot ? <div className="p-8"><p>{text("Monitoring data could not be loaded.", "Data monitoring belum dapat dimuat.")}</p><button className="nw-btn-secondary mt-4" onClick={() => refresh()}>{text("Retry", "Coba lagi")}</button></div> :
          page === "domain-management" ? <DomainManagementPage lang={lang} entries={entries} onAdd={isAdmin ? addDomains : null} onRemove={isAdmin ? removeDomain : null} onRecheck={isAdmin ? check : null} /> :
          page === "incidents" ? <IncidentsPage lang={lang} onSelect={navigate} /> :
          page === "security" ? <SecurityPage domains={snapshot.domains} username={auth.username} /> :
          page === "webshield" ? <WebShieldPage domains={snapshot.domains} username={auth.username} /> :
          page === "analytics" ? <AnalyticsPage domains={snapshot.domains} /> :
          page === "reports" ? <ReportsPage domains={snapshot.domains} /> :
          page === "backups" && isAdmin ? <BackupPage username={auth.username} /> :
          page === "help" ? <HelpPage lang={lang} /> :
          page === "dashboard" ? <DashboardPage entries={shownEntries} onSelect={navigate} onRecheck={isAdmin && !submitting ? check : null} onRemove={isAdmin ? (domain)=>removeDomain(domain).catch(()=>{}) : null} recheckAll={isAdmin && !submitting ? checkAll : null} onAddDomain={isAdmin ? () => navigate("domain-management") : null} filter={filter} search={search} schedStatus={loadError ? null : snapshot.status} config={settings} lang={lang} /> :
          current ? <DetailPage key={current.domain} entry={current} onBack={() => navigate("dashboard")} onRecheck={isAdmin && !submitting ? () => check(current.domain) : null} onRemove={isAdmin ? () => removeDomain(current.domain).catch(()=>{}) : null} config={settings} lang={lang} /> : <div className="p-8"><p>{text("Domain no longer available.", "Domain tidak lagi tersedia.")}</p><button className="nw-btn-secondary mt-4" onClick={() => navigate("dashboard")}>{text("Dashboard", "Dashboard")}</button></div>}
      </main>
    </div>
    {showConfig && isAdmin && snapshot && <ConfigModal onClose={() => setShowConfig(false)} config={snapshot.config} schedStatus={snapshot.status} onSave={saveConfig} intervalOptions={snapshot.intervals?.options || []} lang={lang} />}
    {showUsers && isAdmin && <UserManageModal onClose={() => setShowUsers(false)} />}
  </div>;
}
function AuthGate() {
  const { auth, isAuth } = useAuth();
  return isAuth ? <AppInner key={auth.username} /> : <><div className="fixed right-4 top-4 z-30"><ThemeToggle /></div><LoginPage /></>;
}
export default function App() { return <ThemeProvider><AuthProvider><AuthGate /></AuthProvider></ThemeProvider>; }
