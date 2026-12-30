import { useWallboard } from "./components/useWallboard";
import { WallboardHeader } from "./components/WallboardHeader";
import { useDashboardFilter } from "./components/useDashboardFilter";
import { useUnreadNotifications } from "./components/useUnreadNotifications";
import { Component, lazy, Suspense, useState, useLayoutEffect, useEffect, useCallback, useMemo, useRef } from "react";
import { RefreshCw } from "lucide-react";
import * as Dialog from "@radix-ui/react-dialog";
import { AuthProvider, useAuth, useRole } from "./context/AuthContext";
import { LoginPage } from "./pages/LoginPage";
import { MonitoringFreshness } from "./components/MonitoringFreshness";
import { Sidebar } from "./components/shell/Sidebar";
import { Topbar } from "./components/shell/Topbar";
import { api } from "./lib/api";
import { mergeMonitoringResults } from "./lib/monitoring-results.js";
import { startMonitoringUpdates } from "./lib/monitoring-stream.js";
import { dashboardSummary, summarizeDomains } from "./lib/dashboard-summary.js";
import { useTagFilter } from "./components/useTagFilter";
import { observationInterval, monitoringNow, observationAge, observationState } from "./lib/observation-freshness.js";

import { incidentIdFromPath } from "./lib/incident-navigation.js";

const loadDashboard = () => import("./pages/DashboardPage");
const LazyDashboard = lazy(() => loadDashboard().then(m => ({ default: m.DashboardPage })));

const DomainAnalyticsPage = lazy(() => import("./pages/DomainAnalyticsPage").then(m => ({ default: m.DomainAnalyticsPage })));
const DetailPage = lazy(() => import("./pages/DetailPage").then(m => ({ default: m.DetailPage })));
const DomainManagementPage = lazy(() => import("./pages/DomainManagementPage").then(m => ({ default: m.DomainManagementPage })));
const AnalyticsPage = lazy(() => import("./pages/AnalyticsPage").then(m => ({ default: m.AnalyticsPage })));
const ReportsPage = lazy(() => import("./pages/ReportsPage").then(m => ({ default: m.ReportsPage })));
const SecurityPage = lazy(() => import("./pages/SecurityPage").then(m => ({ default: m.SecurityPage })));
const WebShieldPage = lazy(() => import("./pages/WebShieldPage").then(m => ({ default: m.WebShieldPage })));
const BackupPage = lazy(() => import("./pages/BackupPage").then(m => ({ default: m.BackupPage })));
const IncidentsPage = lazy(() => import("./pages/IncidentsPage").then(m => ({ default: m.IncidentsPage })));
const HelpPage = lazy(() => import("./pages/HelpPage").then(m => ({ default: m.HelpPage })));
const ConfigModal = lazy(() => import("./components/modals/ConfigModal").then(m => ({ default: m.ConfigModal })));
const SessionsDialog = lazy(() => import("./components/modals/SessionsDialog").then(m => ({ default: m.SessionsDialog })));
const UserManageModal = lazy(() => import("./components/modals/UserManageModal").then(m => ({ default: m.UserManageModal })));

class ModuleBoundary extends Component {
  state = { failed: false };

  static getDerivedStateFromError() {
    return { failed: true };
  }

  render() {
    const position = this.props.overlay ? "fixed inset-x-0 top-0 z-50 bg-nw-bg" : "";
    if (this.state.failed) {
      return <div role="alert" className={`p-6 text-sm ${position}`}>
        Tampilan gagal dimuat.
        <button className="nw-btn-secondary ml-3" onClick={() => window.location.reload()}>Muat ulang</button>
      </div>;
    }
    return <Suspense fallback={<div role="status" className={`p-6 text-sm ${position}`}>Memuat tampilan…</div>}>
      {this.props.children}
    </Suspense>;
  }
}

const terminal = (status) => ["completed", "failed", "cancelled", "unavailable"].includes(status);
function readJobs(username) {
  try {
    const value = JSON.parse(sessionStorage.getItem(`appmon:jobs:${username}`) || "[]");
    return Array.isArray(value) ? value.filter((job) => /^[a-f0-9-]{36}$/i.test(job.id) && Array.isArray(job.domains)).slice(0, 100) : [];
  } catch { return []; }
}

function preserveFavorites(incoming, current) {
  const favorites = new Map(current.map(item => [item.domain, item.favorite]));
  return incoming.map(item => favorites.has(item.domain)
    ? { ...item, favorite: favorites.get(item.domain) } : item);
}

function AppInner({ DashboardPage }) {
  const { auth, signOut, authNotice } = useAuth();
  const { isAdmin } = useRole();
  const unread = useUnreadNotifications();
  const [notificationRequest, setNotificationRequest] = useState(0);
  function openNotifications() {
    dismissIncidentLink();
    setPage("incidents");
    setMobileNav(false);
    setAnalyticsDomain(null);
    setNotificationRequest(value => value + 1);
    unread.reload();
  }
  const [linkedIncident, setLinkedIncident] = useState(() => incidentIdFromPath(window.location.pathname));
  const [page, setPage] = useState(linkedIncident ? "incidents" : "dashboard");
  const wall = useWallboard(page === "dashboard");
  const [live, setLive] = useState(false);
  function dismissIncidentLink() {
    setLinkedIncident(null);
    if (incidentIdFromPath(window.location.pathname)) window.history.replaceState(null, "", "/");
  }
  const [analyticsDomain, setAnalyticsDomain] = useState(null);
  const [addRequest, setAddRequest] = useState(0);
  const [mobileNav, setMobileNav] = useState(false);
  const [showConfig, setShowConfig] = useState(false);
  const [showUsers, setShowUsers] = useState(false);
  const [showSessions, setShowSessions] = useState(false);
  const [snapshot, setSnapshot] = useState(null);
  const preferences = useDashboardFilter(snapshot?.domains);
  const { status: filter, tag: activeTag, domain_id: domainId } = preferences.filter;
  const setFilter = status => preferences.change({ status });
  const setActiveTag = tag => preferences.change({ tag });
  const [systemHealth, setSystemHealth] = useState(null);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState("");
  const [actionError, setActionError] = useState("");
  const [jobs, setJobs] = useState(() => readJobs(auth.username));
  const [submitting, setSubmitting] = useState(false);
  const alive = useRef(false);
  const inFlight = useRef(null);
  const text = (en, indonesia) => indonesia;

  const favoriteRevision = useRef(0);
  const metadataRefreshedAt = useRef(null);
  const resultSet = useRef({ revision: null, results: [] });
  const retryResults = useRef(false);
  const serverClock = useRef(null);
  const [observationNow, setObservationNow] = useState(() => Date.now());

  const refresh = useCallback(async (signal, { periodic = false, includeResults = true, includeStatus = true } = {}) => {
    while (inFlight.current) {
      await inFlight.current;
    }
    if (!alive.current || signal?.aborted) return;

    const loadMetadata = !periodic || metadataRefreshedAt.current === null
      || performance.now() - metadataRefreshedAt.current >= 30000;
    const request = async () => {
      try {
        const favoriteAtStart = favoriteRevision.current;
        const previousResults = resultSet.current;
        const fetchResults = includeResults || retryResults.current || !previousResults.revision;
        const fetchStatus = includeStatus || retryResults.current;
        const requests = [
          fetchResults ? api.getResults({ signal, since: previousResults.revision }) : null,
          fetchStatus ? api.getStatus({ signal }).then((data) => ({ data, receivedAt: performance.now() })) : null,
        ];
        if (loadMetadata) {
          requests.push(api.getDomains({ signal }), api.getConfig({ signal }), api.getIntervals({ signal }));
        }
        const responses = await Promise.allSettled(requests);
        const failure = responses.find((response) => response.status === "rejected");
        if (failure) throw failure.reason;
        const [response, statusResult, domains, config, intervals] = responses.map((item) => item.value);
        const status = statusResult?.data;
        let merged = fetchResults ? mergeMonitoringResults(previousResults, response) : previousResults;
        if (!merged && !signal?.aborted && alive.current) {
          merged = mergeMonitoringResults(previousResults, await api.getResults({ signal }));
        }
        if (signal?.aborted || !alive.current) return;
        if (!merged) throw new Error("Hasil monitoring tidak dapat disinkronkan.");

        let updatedDomains = domains;
        if (fetchResults && !loadMetadata && merged.refreshDomains) {
          updatedDomains = await api.getDomains({ signal });
        }
        if (signal?.aborted || !alive.current) return;
        if (loadMetadata) metadataRefreshedAt.current = performance.now();
        const serverObservedAt = Date.parse(status?.observed_at);
        if (Number.isFinite(serverObservedAt)) {
          serverClock.current = { time: serverObservedAt, receivedAt: statusResult.receivedAt };
        }
        const receivedAt = monitoringNow(serverClock.current, performance.now(), Date.now());
        setObservationNow(receivedAt);
        resultSet.current = merged;
        retryResults.current = false;
        // Preserve committed toggles when an older metadata request finishes late.
        const staleFavorites = favoriteAtStart !== favoriteRevision.current;
        setSnapshot((previous) => ({
          ...previous,
          results: merged.results,
          ...(fetchResults ? { resultsUpdatedAt: receivedAt } : {}),
          ...(fetchStatus ? { status } : {}),
          ...(updatedDomains ? { domains: staleFavorites
            ? preserveFavorites(updatedDomains, previous.domains)
            : updatedDomains } : {}),
          ...(loadMetadata ? {
            intervals,
            config: previous?.config?.instance_epoch === config.instance_epoch
              && previous?.config?.revision >= config.revision ? previous.config : config,
          } : {}),
        }));
        setLoadError("");
      } catch (error) {
        if (error.name !== "AbortError" && !signal?.aborted && alive.current) {
          retryResults.current = true;
          setLoadError(error.message || "Koneksi monitoring gagal.");
        }
      }
    };

    const pending = request();
    inFlight.current = pending;
    try {
      await pending;
    } finally {
      if (inFlight.current === pending) {
        inFlight.current = null;
        if (alive.current) setLoading(false);
      }
    }
  }, []);

  // Start the initial snapshot before passive effects compete for browser connections.
  useLayoutEffect(() => {
    alive.current = true;
    metadataRefreshedAt.current = null;
    resultSet.current = { revision: null, results: [] };
    retryResults.current = false;
    const controller = new AbortController();
    refresh(controller.signal);
    startMonitoringUpdates({
      open: api.openResultEvents,
      onLiveChange: setLive,
      getRevision: () => resultSet.current.revision,
      refresh: (options) => refresh(controller.signal, { periodic: true, ...options }),
      isVisible: () => !document.hidden,
      signal: controller.signal,
    });
    const updateClock = () => {
      if (document.hidden) return;
      const reference = serverClock.current;
      setObservationNow(monitoringNow(reference, performance.now(), Date.now()));
    };
    const clockTimer = setInterval(updateClock, 5000);
    const visible = () => {
      if (document.hidden) return;
      updateClock();
      refresh(controller.signal);
    };
    document.addEventListener("visibilitychange", visible);
    return () => {
      alive.current = false;
      controller.abort();
      clearInterval(clockTimer);
      document.removeEventListener("visibilitychange", visible);
    };
  }, [refresh]);

  useEffect(() => {
    const controller = new AbortController();
    const { signal } = controller;
    let pending = false;
    async function refreshSystemHealth() {
      if (document.hidden || pending) return;
      pending = true;
      const startedAt = performance.now();
      try {
        const data = await api.getSystemHealth({ signal, timeoutMs: 5000 });
        if (!signal.aborted) setSystemHealth({ data, latencyMs: Math.round(performance.now() - startedAt) });
      } catch {
        if (!signal.aborted) setSystemHealth({ unavailable: true });
      } finally {
        pending = false;
      }
    }
    refreshSystemHealth();
    const timer = setInterval(refreshSystemHealth, 30000);
    document.addEventListener("visibilitychange", refreshSystemHealth);
    return () => {
      controller.abort();
      clearInterval(timer);
      document.removeEventListener("visibilitychange", refreshSystemHealth);
    };
  }, []);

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
  const serviceTypes = useMemo(() =>
    [...new Set((snapshot?.domains ?? []).map(item => item.service_type).filter(Boolean))].sort(),
  [snapshot?.domains]);
  const settings = snapshot?.config.settings;
  const schedulerInterval = settings?.scheduler_interval ?? snapshot?.status?.interval;
  const entries = useMemo(() => (snapshot?.results || []).flatMap((entry) => {
    const domain = domains.get(entry.domain);
    if (!domain) return [];
    const interval = observationInterval(
      domain.effective_monitoring?.interval_seconds ?? domain.scan_interval_override, schedulerInterval,
    );
    return [{
      ...entry,
      monitoring_paused: entry.monitoring_paused || domain.in_use === false,
      interval,
      observationState: observationState(entry, interval, schedulerInterval, observationNow),
      refreshFailed: Boolean(loadError),
      ageLabel: observationAge(entry.checked_at, observationNow),
      _checking: jobs.some((job) => !terminal(job.status) && job.domains.includes(entry.domain)),
      is_active: domain.is_active,
      in_use: domain.in_use,
      domain_id: domain.domain_id,
      favorite: domain.favorite === true,
      environment: domain.environment,
      service_type: domain.service_type,
      tags: domain.tags,
    }];
  }), [snapshot?.results, domains, jobs, loadError, schedulerInterval, observationNow]);
  const activeEntries = useMemo(() => entries.filter((entry) => entry.in_use && entry.is_active), [entries]);
  const current = entries.find((entry) => entry.domain === page);
  const warnDays = settings?.ssl_warn_days ?? 30;
  const criticalDays = settings?.ssl_critical_days ?? 7;
  const fleet = useMemo(() => dashboardSummary(entries.filter(entry => entry.is_active),
    warnDays, criticalDays), [entries, warnDays, criticalDays]);
  const domainScope = useMemo(() => domainId
    ? summarizeDomains(fleet.entries.filter(entry => entry.domain_id === domainId), warnDays, criticalDays)
    : fleet, [fleet, domainId, warnDays, criticalDays]);
  const { filtered: tagged } = useTagFilter(domainScope.entries, activeTag);
  const summary = useMemo(() => tagged === domainScope.entries ? domainScope
    : summarizeDomains(tagged, warnDays, criticalDays), [domainScope, tagged, warnDays, criticalDays]);

  const saveFavorite = useCallback(async (domain, favorite) => {
    const saved = await api.setDomainFavorite(domain, favorite);
    if (saved?.domain !== domain || saved.favorite !== favorite) throw new Error("Respons favorit tidak sesuai.");
    favoriteRevision.current++;
    setSnapshot(previous => previous && ({
      ...previous,
      domains: previous.domains.map(item => item.domain === domain ? { ...item, favorite } : item),
    }));
  }, []);

  function updateDomainMetadata(updated) {
    setSnapshot((previous) => previous && ({
      ...previous,
      domains: (previous.domains ?? []).map((domain) => domain.domain === updated.domain ? { ...updated, favorite: domain.favorite } : domain),
    }));
  }

  function navigate(next) { setNotificationRequest(0); setAnalyticsDomain(null); setAddRequest(0); setPage(next); setMobileNav(false); }
  function openIncident(id) {
    setLinkedIncident(id);
    navigate("incidents");
  }
  function openTag(tag) {
    preferences.change({ status: "all", tag, domain_id: null });
    navigate("dashboard");
  }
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
  // Failed refreshes invalidate live classifications. Keep the chosen filter for recovery.
  const requiresLiveData = !["all", "maintenance", "unknown", "stale"].includes(filter);
  const displayFilter = loadError && requiresLiveData && summary.total ? "all" : filter;
  const noc = page === "help" || page === "webshield" || page === "security" || page === "backups" || page === "reports" || page === "analytics" || page === "incidents" || page === "dashboard" || page === "domain-management" || (Boolean(current) && !analyticsDomain);
  const navigation = <Sidebar noc={noc} page={page} filter={displayFilter} stats={summary.counts} isAdmin={isAdmin} auth={auth}
    loadError={loadError} connected={Boolean(snapshot)} systemHealth={systemHealth}
    worker={loadError ? null : snapshot?.status?.worker}
    onNavigate={navigate} onFilter={(key) => { setFilter(key); navigate("dashboard"); }} />;

  return <div data-noc={noc || undefined} className="flex h-dvh overflow-hidden bg-nw-bg text-nw-text font-sans">
    {!wall.active && <aside className="hidden lg:flex w-[var(--nw-shell-sidebar-width)] shrink-0 flex-col nw-sidebar">{navigation}</aside>}
    <Dialog.Root open={mobileNav} onOpenChange={setMobileNav}><Dialog.Portal><Dialog.Overlay className="fixed inset-0 z-50 bg-black/60 lg:hidden" /><Dialog.Content className="fixed left-0 top-0 bottom-0 w-[min(280px,90vw)] z-50 nw-sidebar flex flex-col lg:hidden"><Dialog.Title className="sr-only">{text("Navigation", "Navigasi")}</Dialog.Title><Dialog.Description className="sr-only">{text("Choose a monitoring page", "Pilih halaman monitoring")}</Dialog.Description><Dialog.Close className="absolute right-2 top-2 shell-control shell-drawer-close" aria-label={text("Close navigation", "Tutup navigasi")}>×</Dialog.Close>{navigation}</Dialog.Content></Dialog.Portal></Dialog.Root>
    <div className="flex flex-col min-w-0 flex-1">
      {wall.active ? <WallboardHeader reference={serverClock} now={observationNow}
        updatedAt={snapshot?.resultsUpdatedAt} live={live} error={loadError} leave={wall.leave} />
        : <Topbar unread={unread} onNotifications={openNotifications} onTag={openTag} onIncident={openIncident} onOpenAdd={() => { setPage("domain-management"); setMobileNav(false); setAddRequest(value => value + 1); }} onOpenNavigation={() => setMobileNav(true)} entries={entries} onNavigate={navigate} onOpenConfig={() => setShowConfig(true)} onOpenUsers={() => setShowUsers(true)} isAdmin={isAdmin} onOpenSessions={() => setShowSessions(true)} onLogout={signOut} />}
      {authNotice && <p role="status" className="p-3 text-sm border-b border-nw-border">{authNotice}</p>}
      {loadError && snapshot && page !== "dashboard" && <div role="alert" className="p-3 border-b border-nw-danger/30 bg-nw-danger/10 text-sm flex flex-wrap gap-3 items-center"><span>Pembaruan dashboard gagal. {loadError} {snapshot && "Menampilkan data terakhir yang berhasil dimuat."}</span><button className="underline" onClick={() => refresh()}>{text("Retry", "Coba lagi")}</button></div>}
      {actionError && <div role="alert" className="p-3 text-sm bg-nw-danger/10 border-b border-nw-danger/30 flex gap-3"><span>{actionError}</span><button className="ml-auto" onClick={() => setActionError("")} aria-label={text("Dismiss error", "Tutup pesan error")}>×</button></div>}
      {jobs.length > 0 && <div className="border-b border-nw-border px-4 py-2 space-y-1 max-h-36 overflow-auto" aria-live="polite">{jobs.map((job) => <div key={job.id} className="text-xs flex flex-wrap gap-2 items-center"><RefreshCw size={12} className={!terminal(job.status) ? "animate-spin" : ""} /><span className="break-all">{job.domains.join(", ")}: {job.status}{job.progress ? ` ${job.progress.completed}/${job.progress.total}` : ""}{job.error ? ` · ${job.error}` : ""}</span><span className="text-nw-text-secondary">{job.id}</span>{terminal(job.status) && <button className="underline" onClick={() => setJobs((items) => items.filter((item) => item.id !== job.id))}>{text("Dismiss", "Tutup")}</button>}</div>)}</div>}
      <main className="flex-1 overflow-hidden relative min-h-0" aria-busy={loading || submitting}>
        <ModuleBoundary key={page}>
        {loading && !snapshot ? <div role="status" className="p-8 text-sm">{text("Loading monitoring data…", "Memuat data monitoring…")}</div> : !snapshot ? (
          <div className="p-4 sm:p-6">
            <MonitoringFreshness entries={[]} now={observationNow}
              error={loadError || "Data monitoring belum dapat dimuat."} onRetry={() => refresh()} />
          </div>
        ) :
          page === "domain-management" ? <DomainManagementPage key={addRequest} onMetadataSaved={updateDomainMetadata} initialAddOpen={addRequest > 0} entries={entries} onAdd={isAdmin ? addDomains : null} onRemove={isAdmin ? removeDomain : null} onRecheck={isAdmin ? check : null} /> :
          page === "incidents" ? <IncidentsPage unread={unread} notificationRequest={notificationRequest} onSelect={navigate} linkedIncident={linkedIncident} onDismissIncident={dismissIncidentLink} /> :
          page === "security" ? <SecurityPage domains={snapshot.domains} username={auth.username} /> :
          page === "webshield" ? <WebShieldPage domains={snapshot.domains} username={auth.username} /> :
          page === "analytics" ? <AnalyticsPage domains={snapshot.domains} observations={entries} /> :
          page === "reports" ? <ReportsPage domains={snapshot.domains} /> :
          page === "backups" && isAdmin ? <BackupPage username={auth.username} /> :
          page === "help" ? <HelpPage /> :
          page === "dashboard" ? <DashboardPage wallActive={wall.active} onFullscreen={wall.enter} preferences={preferences} domainScope={domainScope} onFavorite={saveFavorite} systemHealth={systemHealth} updatedAt={snapshot.resultsUpdatedAt} now={observationNow}
            refreshError={loadError} onRetry={() => refresh()} suspendedFilter={filter !== displayFilter ? filter : null}
            isAdmin={isAdmin} metadata={domains} onMetadataSaved={updateDomainMetadata}
            onIncident={openIncident} fleet={fleet} scope={summary}
            activeTag={activeTag} setActiveTag={setActiveTag} onFilter={setFilter} onSelect={navigate} onRecheck={isAdmin && !submitting ? check : null} onRemove={isAdmin ? (domain)=>removeDomain(domain).catch(()=>{}) : null} recheckAll={isAdmin && activeEntries.length && !submitting ? checkAll : null} onAddDomain={isAdmin ? () => navigate("domain-management") : null} filter={displayFilter} schedStatus={loadError ? null : snapshot.status} config={settings} /> :
          current && analyticsDomain === current.domain ? <DomainAnalyticsPage key={current.domain} domain={current.domain} entry={current} onBack={() => setAnalyticsDomain(null)} /> :
          current ? <DetailPage key={current.domain} entry={current} metadata={domains.get(current.domain)}
            isAdmin={isAdmin} onMetadataSaved={updateDomainMetadata} onIncident={openIncident}
            serviceTypes={serviceTypes}
            canDiagnose={isAdmin && current.is_active && current.in_use} onOpenAnalytics={() => setAnalyticsDomain(current.domain)} onBack={() => navigate("dashboard")} onRecheck={isAdmin && !submitting ? () => check(current.domain) : null} onRemove={isAdmin ? () => removeDomain(current.domain) : null} config={settings} /> : <div className="p-8"><p>{text("Domain no longer available.", "Domain tidak lagi tersedia.")}</p><button className="nw-btn-secondary mt-4" onClick={() => navigate("dashboard")}>{text("Dashboard", "Dashboard")}</button></div>}
        </ModuleBoundary>
      </main>
    </div>
    {showConfig && isAdmin && snapshot && <ModuleBoundary overlay><ConfigModal onClose={() => setShowConfig(false)} config={snapshot.config} schedStatus={snapshot.status} onSave={saveConfig} intervalOptions={snapshot.intervals?.options || []} /></ModuleBoundary>}
    {showSessions && <ModuleBoundary overlay><SessionsDialog onClose={() => setShowSessions(false)} /></ModuleBoundary>}
    {showUsers && isAdmin && <ModuleBoundary overlay><UserManageModal onClose={() => setShowUsers(false)} /></ModuleBoundary>}
  </div>;
}
function AuthGate() {
  const { auth, isAuth } = useAuth();
  const [DashboardPage, setDashboardPage] = useState(() => LazyDashboard);

  function prepareDashboard() {
    if (DashboardPage !== LazyDashboard || incidentIdFromPath(window.location.pathname)) return;
    // Resolve static code on password focus. Keep lazy loading for direct links and slow networks.
    loadDashboard().then(module => setDashboardPage(() => module.DashboardPage))
      .catch(() => {}); // ModuleBoundary handles failures on navigation.
  }

  return isAuth
    ? <AppInner key={auth.sessionId} DashboardPage={DashboardPage} />
    : <LoginPage onLoginIntent={prepareDashboard} />;
}
export default function App() { return <AuthProvider><AuthGate /></AuthProvider>; }
