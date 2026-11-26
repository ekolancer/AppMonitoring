import { useState, useEffect, useRef, useMemo, useCallback } from "react";
import { AuthProvider, useAuth, useRole } from "./context/AuthContext";
import { setApiToken } from "./lib/api";
import { setWsApiToken } from "./lib/webshield_api";
import { LoginPage } from "./pages/LoginPage";
import {
  Globe,
  CheckCircle2,
  ShieldAlert,
  WifiOff,
  BarChart3,
  Settings,
  Search,
  Menu,
  Radio,  
  FileDown,
  Command,
  ArrowLeft,
  Satellite,
  Users,
  LogOut,
  Shield,
  UserPlus,
  Trash2,
  ShieldCheck,
  Activity,
  ChevronDown,
  ChevronRight,
  PanelLeftClose,
  PanelLeftOpen,
  Clock,
  Radar,
  Network,
  HardDrive,
  HelpCircle,
  Database,
} from "lucide-react";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ScrollArea } from "@/components/ui/scroll-area";

import { api } from "./lib/api";
import { T } from "./lib/i18n";
import { clean } from "./lib/helpers";
import { SectionLabel } from "./components/ui/SectionLabel";
import { Spinner } from "./components/ui/Spinner";
import { DashboardPage } from "./pages/DashboardPage";
import { DetailPage } from "./pages/DetailPage";
import { SLAPage } from "./pages/SLAPage";
import { ReportPage } from "./pages/ReportPage";
import { ConfigModal } from "./components/modals/ConfigModal";
import { CommandPalette } from "./components/CommandPalette";
import { SecurityPage } from "./pages/SecurityPage";
import { WebShieldPage } from "./pages/WebShieldPage";
import { HelpPage } from "./pages/HelpPage"; // Help Page Component
import { DomainManagementPage } from "./pages/DomainManagementPage";
import { cn } from "@/lib/utils";

const API_BASE = "/api";

const DEFAULT_CONFIG = {
  scheduler_interval: 300,
  scheduler_interval_label: "5m",
  timeout: 10,
  ssl_warn_days: 30,
  ssl_critical_days: 7,
  telegram_alerts_enabled: false,
  telegram_bot_token: "",
  telegram_chat_id: "",
  telegram_alert_cooldown: 300,
  latency_spike_multiplier: 3.0,
  latency_baseline_window: 10,
  grade_tls13_score: 50,
  grade_tls12_score: 35,
  grade_aes256_score: 30,
  grade_aes128_score: 20,
  grade_days60_score: 20,
  grade_days14_score: 10,
  grade_a_threshold: 90,
  grade_b_threshold: 75,
  grade_c_threshold: 60,
  security_scan_severity: "normal",
  security_scan_ports: [
    {port:21, name:"FTP", severity:"high"},
    {port:22, name:"SSH", severity:"high"},
    {port:23, name:"Telnet", severity:"high"},
    {port:25, name:"SMTP", severity:"high"},
    {port:80, name:"HTTP", severity:"low"},
    {port:443, name:"HTTPS", severity:"low"},
    {port:445, name:"SMB", severity:"high"},
    {port:3306, name:"MySQL", severity:"high"},
    {port:3389, name:"RDP", severity:"high"},
    {port:5432, name:"PostgreSQL", severity:"high"},
    {port:6379, name:"Redis", severity:"high"},
    {port:8080, name:"HTTP-Proxy", severity:"high"},
    {port:8443, name:"HTTPS-Alt", severity:"low"},
    {port:9200, name:"Elasticsearch", severity:"high"},
    {port:27017, name:"MongoDB", severity:"high"},
  ],
};

function fmtBytes(bytes) {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes;
  let idx = 0;
  while (value >= 1000 && idx < units.length - 1) {
    value /= 1000;
    idx += 1;
  }
  const digits = idx >= 3 ? 2 : (value >= 10 || idx === 0 ? 0 : 1);
  let lang = "EN";
  try {
    lang = localStorage.getItem("nw-lang") || "EN";
  } catch (e) {}
  const locale = lang === "ID" ? "id-ID" : "en-US";
  const formattedVal = value.toLocaleString(locale, {
    minimumFractionDigits: digits,
    maximumFractionDigits: digits
  });
  return `${formattedVal} ${units[idx]}`;
}

function ClockTicker() {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const it = setInterval(() => setNow(new Date()), 1000);
    return () => clearInterval(it);
  }, []);

  return <span>{now.toLocaleTimeString("id-ID", { hour: '2-digit', minute: '2-digit' })}</span>;
}

function AppInner() {
  const [lang, setLang] = useState(() => localStorage.getItem("nw-lang") || "EN");
  const [page, setPage] = useState("dashboard");
  const [search, setSearch] = useState("");
  const [filter, setFilter] = useState("all");
  const [sidebarCollapsed, setSidebarCollapsed] = useState(false);
  const [openSections, setOpenSections] = useState({ monitor: true, reports: true, security: true, webshield: true });

  const toggleSection = (s) => setOpenSections(prev => ({ ...prev, [s]: !prev[s] }));
  const [showCfg, setShowCfg] = useState(false);
  const [sidebar, setSidebar] = useState(false);
  const [loading, setLoading] = useState(true);
  const [entries, setEntries] = useState([]);
  const [domainsMeta, setDomainsMeta] = useState({}); // domain -> {in_use, is_active}
  const [config, setConfig] = useState(DEFAULT_CONFIG);
  const [schedStatus, setSchedStatus] = useState(null);
  const [backendOk, setBackendOk] = useState(null);
  const [intervalOptions, setIntervalOptions] = useState([]);
  const [showUsers, setShowUsers] = useState(false);
  const [showUserMenu, setShowUserMenu] = useState(false);
  const [showCmd, setShowCmd] = useState(false);
  const [sysHealth, setSysHealth] = useState(null);

  const pollRef = useRef(null);
  const statusRef = useRef(null);
  // OPT-010: overlap guards so a slow request never stacks with the next tick
  const inflightResults = useRef(false);
  const inflightStatus = useRef(false);
  const inflightHealth = useRef(false);
  const t = T[lang] || T.EN || {}; // Robust fallback
  const { auth, logout } = useAuth();
  const { isAdmin } = useRole();

  useEffect(() => { 
    const tokenVal = auth?.token ?? null;
    setApiToken(tokenVal); 
    setWsApiToken(tokenVal);
  }, [auth?.token]);
  useEffect(() => {
    const handler = () => logout();
    window.addEventListener("netwatch:unauthorized", handler);
    return () => window.removeEventListener("netwatch:unauthorized", handler);
  }, [logout]);

  useEffect(() => {
    document.documentElement.classList.add("dark");
    document.documentElement.style.background = "#1C2434";
  }, []);

  useEffect(() => {
    localStorage.setItem("nw-lang", lang);
  }, [lang]);

  useEffect(() => {
    let dead = false;
    (async () => {
      try {
        await api.health();
        if (dead) return;
        setBackendOk(true);
      } catch {
        if (dead) return;
        setBackendOk(false);
        setLoading(false);
        return;
      }
      try {
        const [cfg, iv, res, st, h, domainsData] = await Promise.all([
          api.getConfig(),
          api.getIntervals(),
          api.getResults(),
          api.getStatus(),
          api.health(),
          api.getDomains().catch(() => []),
        ]);
        if (!dead) {
          setConfig(cfg);
          if (iv.options) setIntervalOptions(iv.options);
          if (res.results) setEntries(res.results.map((r) => ({ ...r, _checking: false })));
          setSchedStatus(st);
          setSysHealth(h);
          if (Array.isArray(domainsData)) {
            const meta = {};
            for (const d of domainsData) meta[d.domain] = { in_use: d.in_use ?? true, is_active: d.is_active ?? true };
            setDomainsMeta(meta);
          }
          setLoading(false);
        }
      } catch {
        if (!dead) setLoading(false);
      }
    })();
    return () => { dead = true; };
  }, []);

  const pollResults = useCallback(async () => {
    if (backendOk === false) return;
    if (document.visibilityState === "hidden") return;
    if (inflightResults.current) return;
    inflightResults.current = true;
    try {
      const res = await api.getResults();
      if (res.results)
        setEntries((prev) => {
          const checkingByDomain = new Map(prev.filter((e) => e._checking).map((e) => [e.domain, e]));
          const next = res.results.map((r) => {
            const ex = checkingByDomain.get(r.domain);
            return ex?._checking ? ex : { ...r, _checking: false };
          });
          if (
            prev.length === next.length &&
            prev.every((a, i) => {
              const b = next[i];
              return (
                a.domain === b.domain &&
                a.checked_at === b.checked_at &&
                a._checking === b._checking &&
                a.monitoring_paused === b.monitoring_paused &&
                a.http?.online === b.http?.online &&
                a.http?.status_code === b.http?.status_code &&
                a.http?.latency_ms === b.http?.latency_ms &&
                a.ssl?.valid === b.ssl?.valid &&
                a.ssl?.grade === b.ssl?.grade &&
                a.ssl?.days_remaining === b.ssl?.days_remaining
              );
            })
          ) {
            return prev;
          }
          return next;
        });
    } catch {} finally { inflightResults.current = false; }
  }, [backendOk]);

  const pollStatus = useCallback(async () => {
    if (document.visibilityState === "hidden") return;
    if (inflightStatus.current) return;
    inflightStatus.current = true;
    try {
      const st = await api.getStatus();
      setSchedStatus(st);
    } catch {} finally { inflightStatus.current = false; }
  }, []);

  const pollHealth = useCallback(async () => {
    if (document.visibilityState === "hidden") return;
    if (inflightHealth.current) return;
    inflightHealth.current = true;
    try {
      const h = await api.health();
      setSysHealth(h);
    } catch {} finally { inflightHealth.current = false; }
  }, []);

  useEffect(() => {
    if (loading || backendOk === false) return;
    pollRef.current = setInterval(pollResults, 15000);
    statusRef.current = setInterval(pollStatus, 10000);
    const hRef = setInterval(pollHealth, 30000);
    // OPT-010: refresh immediately when the tab becomes visible again
    const onVisible = () => {
      if (document.visibilityState !== "visible") return;
      pollResults();
      pollStatus();
      pollHealth();
    };
    document.addEventListener("visibilitychange", onVisible);
    return () => {
      clearInterval(pollRef.current);
      clearInterval(statusRef.current);
      clearInterval(hRef);
      document.removeEventListener("visibilitychange", onVisible);
    };
  }, [loading, backendOk, pollResults, pollStatus]);

  const addDomains = useCallback(async (domains) => {
    const cleaned = domains.map(clean).filter((d) => d && !entries.find((e) => e.domain === d));
    if (!cleaned.length) return;
    setEntries((prev) => [...prev, ...cleaned.map((d) => ({ domain: d, checked_at: new Date().toISOString(), _checking: true }))]);
    try {
      await api.addDomains(cleaned);
      setTimeout(async () => {
        const res = await api.getResults();
        if (res.results) setEntries(res.results.map((r) => ({ ...r, _checking: false })));
        // Refresh domainsMeta for new domains (default in_use=true)
        setDomainsMeta((prev) => {
          const next = { ...prev };
          for (const d of cleaned) if (!next[d]) next[d] = { in_use: true, is_active: true };
          return next;
        });
      }, 3000);
    } catch {
      setEntries((prev) => prev.filter((e) => !cleaned.includes(e.domain)));
    }
  }, [entries]);

  const recheckOne = useCallback(async (domain) => {
    setEntries((prev) => prev.map((e) => (e.domain === domain ? { ...e, _checking: true } : e)));
    try {
      const r = await api.checkOne(domain);
      setEntries((prev) => prev.map((e) => (e.domain === domain ? { ...r, _checking: false } : e)));
    } catch {
      setEntries((prev) => prev.map((e) => (e.domain === domain ? { ...e, _checking: false } : e)));
    }
  }, []);

  const recheckAll = useCallback(async () => {
    if (!entries.length) return;
    setEntries((prev) => prev.map((e) => ({ ...e, _checking: true })));
    try {
      await api.triggerNow();
      setTimeout(async () => {
        const res = await api.getResults();
        if (res.results) setEntries(res.results.map((r) => ({ ...r, _checking: false })));
      }, entries.length * 500 + 2000);
    } catch {
      setEntries((prev) => prev.map((e) => ({ ...e, _checking: false })));
    }
  }, [entries]);

  const removeDomain = useCallback(async (domain, purgeData = false) => {
    setEntries((prev) => prev.filter((e) => e.domain !== domain));
    if (page === domain) setPage("dashboard");
    try { await api.removeDomain(domain, purgeData); } catch {}
  }, [page]);

  const selectDomain = useCallback((domain) => {
    setPage(domain);
  }, []);

  const handleSaveConfig = useCallback(async (cfg) => {
    setConfig(cfg);
    try {
      await api.saveConfig(cfg);
      const [st, iv] = await Promise.all([api.getStatus(), api.getIntervals()]);
      setSchedStatus(st);
      if (iv.options) setIntervalOptions(iv.options);
    } catch (e) { console.error("Config save failed:", e); }
  }, []);

  // Dashboard only shows domains where in_use=true (unused domains hidden from monitoring view)
  const dashboardEntries = useMemo(() => {
    return entries.filter((e) => {
      const meta = domainsMeta[e.domain];
      // If meta not loaded yet, show by default (fallback)
      if (!meta) return true;
      return meta.in_use !== false;
    });
  }, [entries, domainsMeta]);

  const searchFiltered = useMemo(() => {
    const base = dashboardEntries;
    if (!search.trim()) return base;
    const q = search.toLowerCase();
    return base.filter((e) => e.domain.includes(q) || (e.ssl?.issuer || "").toLowerCase().includes(q));
  }, [dashboardEntries, search]);

  const warnDays = config?.ssl_warn_days || 30;
  const stats = useMemo(() => {
    const next = { total: dashboardEntries.length, online: 0, offline: 0, sslWarn: 0 };
    for (const e of dashboardEntries) {
      if (e.http?.online) next.online += 1;
      else if (e.http) next.offline += 1;
      if (e.ssl?.days_remaining != null && e.ssl.days_remaining <= warnDays) next.sslWarn += 1;
    }
    return next;
  }, [dashboardEntries, warnDays]);

  const currentEntry = entries.find((e) => e.domain === page);

  const NAV = [
    { id: "all", icon: Globe, label: t.all || "All", badge: stats.total },
    { id: "online", icon: CheckCircle2, label: t.online || "Online", badge: stats.online },
    { id: "offline", icon: WifiOff, label: t.offline || "Offline", badge: stats.offline },
    { id: "ssl-warn", icon: ShieldAlert, label: t.sslCritical || "SSL Warning", badge: stats.sslWarn },
  ];

  function SidebarContent() {
    const storagePct = Math.min(100, Math.max(0, sysHealth?.system?.storage_pct || 0));
    const storageUsed = fmtBytes(sysHealth?.system?.storage_used);
    const storageTotal = fmtBytes(sysHealth?.system?.storage_total);
    const storageFree = fmtBytes(sysHealth?.system?.storage_free);
    const statusText = backendOk ? t.systemOnline : t.systemOffline;

    return (
      <div className={cn(
        "flex flex-col h-full nw-sidebar transition-all duration-300 ease-in-out relative",
        sidebarCollapsed ? "w-[72px]" : "w-[260px]"
      )}>
        {/* Branding & Collapse Toggle */}
        <div className={cn(
          "flex flex-col flex-shrink-0 border-b border-nw-border relative transition-all duration-200",
          sidebarCollapsed ? "h-[70px] py-3 px-2 items-center justify-center" : "h-[70px] px-5 items-center justify-between flex-row"
        )}>
          {!sidebarCollapsed ? (
            <div className="flex items-center gap-3">
              <div className="w-9 h-9 rounded-sm flex items-center justify-center overflow-hidden flex-shrink-0"
                style={{ background: "rgba(60,80,224,0.15)", border: "1px solid rgba(60,80,224,0.3)" }}>
                <img src="/NetwatchLogo.png" alt="Appmon" className="w-full h-full object-contain p-1.5" />
              </div>
              <div className="flex flex-col">
                <span className="text-sm font-bold text-nw-text tracking-tight">APPMON</span>
                <span className="text-[10px] font-medium text-nw-text-muted">Domain Monitoring</span>
              </div>
            </div>
          ) : (
            <div className="w-9 h-9 rounded-sm flex items-center justify-center overflow-hidden"
              style={{ background: "rgba(60,80,224,0.15)", border: "1px solid rgba(60,80,224,0.3)" }}>
              <img src="/NetwatchLogo.png" alt="Appmon" className="w-full h-full object-contain p-1.5" />
            </div>
          )}
          {!sidebarCollapsed && (
            <button
              onClick={() => setSidebarCollapsed(!sidebarCollapsed)}
              className="w-7 h-7 rounded-sm flex items-center justify-center text-nw-text-muted hover:text-nw-text hover:bg-white/5 transition-all invisible lg:visible"
            >
              <PanelLeftClose size={14} />
            </button>
          )}
          {sidebarCollapsed && (
            <button
              onClick={() => setSidebarCollapsed(!sidebarCollapsed)}
              className="absolute -right-3 top-1/2 -translate-y-1/2 w-6 h-6 rounded-full flex items-center justify-center text-nw-text-muted hover:text-nw-text bg-nw-surface border border-nw-border shadow-sm transition-all invisible lg:visible"
            >
              <PanelLeftOpen size={11} />
            </button>
          )}
        </div>

        {/* Global Action — Domain Management */}
        <div className="p-4 flex-shrink-0">
          <button
            onClick={() => { setPage("domain-management"); setSidebar(false); }}
            title={t.domainManagement || "Domain Management"}
            className={cn(
              "w-full flex items-center justify-center gap-2 py-2.5 rounded-sm text-white text-sm font-medium transition-all active:scale-[0.98] duration-150",
              sidebarCollapsed ? "px-0" : ""
            )}
            style={{ background: "#3C50E0", boxShadow: "0 2px 12px rgba(60,80,224,0.3)" }}
          >
            <Database size={15} className="flex-shrink-0" />
            {!sidebarCollapsed && <span className="truncate text-[13px]">{t.domainManagement || "Domain Management"}</span>}
          </button>
        </div>

        <ScrollArea className="flex-1 pb-4 custom-scrollbar">
          <div className="px-4 py-2">

            {/* ── MENU section ── */}
            {!sidebarCollapsed && <SectionLabel>Domain</SectionLabel>}
            {sidebarCollapsed && <div className="h-px mx-3 my-3 bg-nw-border" />}

            <div className="space-y-0.5">
              {NAV.map(({ id, icon: Icon, label, badge }) => {
                const active = filter === id && page === "dashboard";
                return (
                  <button
                    key={id}
                    title={sidebarCollapsed ? label : undefined}
                    onClick={() => { setFilter(id); setPage("dashboard"); setSearch(""); setSidebar(false); }}
                    className={cn(
                      "nw-nav-item w-full",
                      active && "active",
                      sidebarCollapsed && "justify-center px-0 py-3"
                    )}
                  >
                    <Icon size={17} className={cn("flex-shrink-0", active ? "text-white" : "text-nw-info")} />
                    {!sidebarCollapsed && (
                      <>
                        <span className="flex-1 text-left text-[13px]">{label}</span>
                        {badge > 0 && (
                          <span className={cn(
                            "text-[10px] font-semibold px-1.5 py-0.5 rounded-sm min-w-[18px] text-center",
                            active ? "bg-white/20 text-white" : "bg-nw-primary/15 text-nw-primary"
                          )}>
                            {badge}
                          </span>
                        )}
                      </>
                    )}
                  </button>
                );
              })}
            </div>

            {/* ── VULNERABILITY section ── */}
            {!sidebarCollapsed && <SectionLabel>Security</SectionLabel>}
            {sidebarCollapsed && <div className="h-px mx-3 my-3 bg-nw-border" />}

            <div className="space-y-0.5">
              {[
                { id: "security",  icon: Network,     label: t.webInspector,   color: "text-nw-success" },
                { id: "webshield", icon: Radar,        label: t.threatDetector,   color: "text-nw-danger"  },
              ].map(({ id, icon: Icon, label, color }) => (
                <button
                  key={id}
                  title={sidebarCollapsed ? label : undefined}
                  onClick={() => { setPage(id); setSidebar(false); }}
                  className={cn(
                    "nw-nav-item w-full",
                    page === id && "active",
                    sidebarCollapsed && "justify-center px-0 py-3"
                  )}
                >
                  <Icon size={17} className={cn("flex-shrink-0", page === id ? "text-white" : color)} />
                  {!sidebarCollapsed && <span className="flex-1 text-left text-[13px]">{label}</span>}
                </button>
              ))}
            </div>

            {/* ── REPORTS section ── */}
            {!sidebarCollapsed && <SectionLabel>{t.reports || "Reports"}</SectionLabel>}
            {sidebarCollapsed && <div className="h-px mx-3 my-3 bg-nw-border" />}

            <div className="space-y-0.5">
              {[
                { id: "sla",               icon: Activity,  label: t.slaPage || "Monitoring", color: "text-nw-warning" },
                { id: "reports",           icon: BarChart3, label: t.reportHistory || "Reports", color: "text-nw-warning" },
              ].map(({ id, icon: Icon, label, color }) => (
                <button
                  key={id}
                  title={sidebarCollapsed ? label : undefined}
                  onClick={() => { setPage(id); setSidebar(false); }}
                  className={cn(
                    "nw-nav-item w-full",
                    page === id && "active",
                    sidebarCollapsed && "justify-center px-0 py-3"
                  )}
                >
                  <Icon size={17} className={cn("flex-shrink-0", page === id ? "text-white" : color)} />
                  {!sidebarCollapsed && <span className="flex-1 text-left text-[13px]">{label}</span>}
                </button>
              ))}
            </div>

            {/* ── SUPPORT section ── */}
            {!sidebarCollapsed && <SectionLabel>{t.supportSection}</SectionLabel>}
            {sidebarCollapsed && <div className="h-px mx-3 my-3 bg-nw-border" />}

            <div className="space-y-0.5">
              {[
                { id: "help", icon: HelpCircle, label: t.helpCenter || "Help Center" },
              ].map(({ id, icon: Icon, label }) => (
                <button
                  key={id}
                  title={sidebarCollapsed ? label : undefined}
                  onClick={() => { setPage(id); setSidebar(false); }}
                  className={cn(
                    "nw-nav-item w-full",
                    page === id && "active",
                    sidebarCollapsed && "justify-center px-0 py-3"
                  )}
                >
                  <Icon size={17} className="flex-shrink-0" />
                  {!sidebarCollapsed && <span className="flex-1 text-left text-[13px]">{label}</span>}
                </button>
              ))}
            </div>

          </div>
        </ScrollArea>

        {/* System status bottom */}
        <div className="mt-auto p-4 border-t border-nw-border">
          {!sidebarCollapsed ? (
            <div
              className="group relative overflow-hidden rounded-sm border border-nw-border p-3 transition-all duration-300 hover:border-nw-primary/40 hover:shadow-[0_12px_30px_rgba(0,0,0,0.22)]"
              style={{
                background: "linear-gradient(145deg, rgba(255,255,255,0.065), rgba(255,255,255,0.025))",
              }}
            >
              <div className="pointer-events-none absolute inset-x-0 top-0 h-px bg-gradient-to-r from-transparent via-nw-primary/70 to-transparent opacity-50" />
              <div className="pointer-events-none absolute -right-10 -top-10 h-24 w-24 rounded-full bg-nw-primary/10 blur-2xl transition-opacity duration-300 group-hover:opacity-100 opacity-50" />

              <div className="relative flex items-center justify-between mb-3">
                <div className="flex items-center gap-2 min-w-0">
                  <div className={cn(
                    "h-7 w-7 rounded-sm border flex items-center justify-center transition-all duration-300",
                    backendOk
                      ? "border-nw-success/25 bg-nw-success/10 text-nw-success"
                      : "border-nw-danger/25 bg-nw-danger/10 text-nw-danger"
                  )}>
                    <Radio size={13} className={cn(backendOk && "animate-pulse")} />
                  </div>
                  <div className="min-w-0">
                    <p className={cn("text-xs font-semibold truncate", backendOk ? "text-nw-success" : "text-nw-danger")}>
                      {statusText}
                    </p>
                    {/* <p className="text-[9px] uppercase tracking-wider text-nw-text-muted">Backend runtime</p> */}
                  </div>
                </div>
                <div className="flex items-center gap-1.5 text-[10px] text-nw-text-muted tabular-nums">
                  <Clock size={10} />
                  <ClockTicker />
                </div>
              </div>

              <div className="relative">
                <div className="flex items-end justify-between gap-3 mb-2">
                  <div>
                    <p className="text-[11px] font-bold uppercase tracking-wider text-nw-text-muted">{t.storage}</p>
                    {/* <p className="text-[10px] font-semibold text-nw-text-secondary tabular-nums mt-0.5">
                      {storageUsed} / {storageTotal}
                    </p> */}
                  </div>
                  <div className="text-right">
                    <p className="text-[11px] font-bold leading-none text-nw-text tabular-nums">{storagePct}%</p>
                    <p className="text-[11px] text-nw-text-muted mt-0.5">{storageUsed} / {storageTotal}</p>
                  </div>
                </div>
                <div className="relative h-1.5 w-full overflow-hidden rounded-full" style={{ background: "rgba(255,255,255,0.08)" }}>
                  <div className="absolute inset-y-0 left-0 rounded-full bg-gradient-to-r from-nw-primary to-nw-success transition-all duration-700" style={{ width: `${storagePct}%` }} />
                  <div className="absolute inset-0 opacity-0 group-hover:opacity-100 transition-opacity duration-300 bg-gradient-to-r from-transparent via-white/20 to-transparent" />
                </div>
              </div>
            </div>
          ) : (
            <div className="flex flex-col items-center gap-3">
              <div
                className={cn(
                  "h-9 w-9 rounded-sm border flex items-center justify-center transition-all duration-300",
                  backendOk
                    ? "border-nw-success/25 bg-nw-success/10 text-nw-success"
                    : "border-nw-danger/25 bg-nw-danger/10 text-nw-danger"
                )}
                title={statusText}
              >
                <Radio size={14} className={cn(backendOk && "animate-pulse")} />
              </div>
              <div className="flex flex-col items-center gap-1" title={`Backend Disk ${storagePct}%`}>
                <HardDrive size={12} className="text-nw-text-muted" />
                <span className="text-[9px] font-bold text-nw-text-muted tabular-nums">{storagePct}%</span>
              </div>
            </div>
          )}
        </div>
      </div>
    );
  }

  if (loading) {
    return (
      <div className="h-screen w-full flex flex-col items-center justify-center relative overflow-hidden" style={{ background: "#1C2434" }}>
        <div className="absolute top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 w-[400px] h-[400px] rounded-full pointer-events-none" style={{ background: "rgba(60,80,224,0.08)", filter: "blur(80px)" }} />
        <div className="w-16 h-16 rounded-md flex items-center justify-center mb-6 relative overflow-hidden" style={{ background: "rgba(60,80,224,0.15)", border: "1px solid rgba(60,80,224,0.3)" }}>
          <img src="/NetwatchLogo.png" alt="Appmon" className="w-full h-full object-contain p-2.5" />
        </div>
        <Spinner size={28} />
        <p className="mt-5 text-xs font-medium text-nw-text-secondary tracking-widest">{t.initializing}</p>
        {backendOk === false && (
          <div className="mt-6 px-5 py-3 rounded-sm border" style={{ background: "rgba(239,68,68,0.08)", borderColor: "rgba(239,68,68,0.2)" }}>
            <p className="text-xs font-medium text-nw-danger">{t.backendError2 ? t.backendError2(API_BASE) : t.backendError}</p>
          </div>
        )}
      </div>
    );
  }

  return (
    <div className="flex h-screen overflow-hidden text-nw-text font-sans selection:bg-nw-primary/20" style={{ background: "#1C2434" }}>
      {/* Mobile overlay */}
      {sidebar && (
        <div
          className="fixed inset-0 z-[60] lg:hidden animate-in fade-in duration-200"
          style={{ background: "rgba(0,0,0,0.5)" }}
          onClick={() => setSidebar(false)}
        />
      )}

      {/* Desktop sidebar */}
      <aside className={cn(
        "hidden lg:flex flex-col flex-shrink-0 z-50 transition-all duration-200 ease-in-out",
        sidebarCollapsed ? "w-[72px]" : "w-[260px]"
      )}>
        {SidebarContent()}
      </aside>

      {/* Mobile sidebar */}
      <aside className={cn(
        "lg:hidden fixed left-0 top-0 h-full w-full sm:w-[260px] z-[70] flex flex-col transition-all duration-200 ease-out shadow-nw-lg",
        sidebar ? "translate-x-0" : "-translate-x-full"
      )}>
        {SidebarContent()}
      </aside>

      {/* Main content */}
      <div className="flex-1 flex flex-col min-w-0 relative">

        {/* ── Header ── */}
        <header className="h-[70px] flex items-center gap-4 px-5 flex-shrink-0 nw-header z-40">
          {/* Mobile menu toggle */}
          <button
            className="lg:hidden w-11 h-11 flex items-center justify-center rounded-sm text-nw-text-secondary hover:text-nw-text hover:bg-white/5 transition-all"
            onClick={() => setSidebar(true)}
          >
            <Menu size={19} />
          </button>

          {/* Search */}
          <div className="relative flex-1 max-w-xs group">
            <Search size={14} className="absolute left-3.5 top-1/2 -translate-y-1/2 text-nw-text-muted pointer-events-none" />
            <input
              className="w-full h-9 rounded-sm border border-nw-border pl-9 pr-10 text-sm text-nw-text placeholder:text-nw-text-muted outline-none focus:border-nw-primary transition-all cursor-pointer"
              style={{ background: "#1C2434" }}
              value={search}
              onChange={(e) => { setSearch(e.target.value); setPage("dashboard"); }}
              placeholder={t.searchPlaceholder || "Search domains..."}
              onClick={() => setShowCmd(true)}
              readOnly
            />
            <div className="absolute right-3 top-1/2 -translate-y-1/2 hidden sm:flex items-center gap-0.5 pointer-events-none">
              <Command size={10} className="text-nw-text-muted" />
              <span className="text-[10px] text-nw-text-muted">K</span>
            </div>
          </div>

          {/* Right actions */}
          <div className="ml-auto flex items-center gap-2">
            <div className="relative">
              <button
                onClick={() => setShowUserMenu(!showUserMenu)}
                className={cn(
                  "flex items-center gap-2.5 px-3 py-1.5 rounded-sm border transition-all duration-150",
                  showUserMenu
                    ? "border-nw-primary bg-nw-primary/10"
                    : "border-nw-border hover:border-nw-border-strong hover:bg-white/5"
                )}
              >
                <div className={cn(
                  "w-7 h-7 rounded-sm flex items-center justify-center",
                  auth?.role === "admin" ? "bg-nw-success/20 text-nw-success" : "bg-nw-primary/20 text-nw-primary"
                )}>
                  <Shield size={14} />
                </div>
                <div className="hidden sm:flex flex-col items-start">
                  <span className="text-[12px] font-semibold text-nw-text leading-none">{auth?.username}</span>
                  <span className={cn(
                    "text-[10px] font-medium leading-none mt-0.5",
                    auth?.role === "admin" ? "text-nw-success" : "text-nw-primary"
                  )}>{auth?.role}</span>
                </div>
                <ChevronDown size={13} className={cn("text-nw-text-muted transition-transform duration-150", showUserMenu && "rotate-180")} />
              </button>

              {showUserMenu && (
                <>
                  <div className="fixed inset-0 z-[80]" onClick={() => setShowUserMenu(false)} />
                  <div className="absolute right-0 top-full mt-2 w-56 z-[90] rounded-md border border-nw-border shadow-nw-lg py-1 animate-in fade-in zoom-in-95 duration-150" style={{ background: "#24303F" }}>
                    <div className="px-4 py-3 border-b border-nw-border">
                      <p className="text-sm font-semibold text-nw-text">{auth?.username}</p>
                      <p className="text-xs text-nw-text-secondary mt-0.5 capitalize">{auth?.role}</p>
                    </div>

                    <div className="py-1">
                      <div className="flex items-center justify-between px-4 py-2 hover:bg-white/5 transition-colors">
                        <div className="flex items-center gap-2.5">
                          <Globe size={14} className="text-nw-text-secondary" />
                          <span className="text-sm text-nw-text-secondary">{t.language}</span>
                        </div>
                        <div className="flex items-center gap-1">
                          {["EN", "ID"].map(l => (
                            <button key={l} onClick={() => setLang(l)}
                              className={cn(
                                "px-2 py-0.5 text-[10px] font-semibold rounded-sm transition-all",
                                lang === l ? "bg-nw-primary text-white" : "text-nw-text-secondary hover:text-nw-text"
                              )}
                            >{l}</button>
                          ))}
                        </div>
                      </div>

                      {isAdmin && (
                        <>
                          <button onClick={() => { setShowCfg(true); setShowUserMenu(false); setSidebar(false); }}
                            className="w-full flex items-center gap-2.5 px-4 py-2 hover:bg-white/5 transition-colors">
                            <Settings size={14} className="text-nw-text-secondary" />
                            <span className="text-sm text-nw-text-secondary">{t.globalConfig}</span>
                          </button>
                          <button onClick={() => { setShowUsers(true); setShowUserMenu(false); setSidebar(false); }}
                            className="w-full flex items-center gap-2.5 px-4 py-2 hover:bg-white/5 transition-colors">
                            <Users size={14} className="text-nw-text-secondary" />
                            <span className="text-sm text-nw-text-secondary">{t.userManagement}</span>
                          </button>
                        </>
                      )}

                      <div className="h-px my-1 mx-3 bg-nw-border" />

                      <button onClick={() => { logout(); setShowUserMenu(false); }}
                        className="w-full flex items-center gap-2.5 px-4 py-2 hover:bg-nw-danger/10 transition-colors group">
                        <LogOut size={14} className="text-nw-text-secondary group-hover:text-nw-danger" />
                        <span className="text-sm text-nw-text-secondary group-hover:text-nw-danger">{t.signOut}</span>
                      </button>
                    </div>
                  </div>
                </>
              )}
            </div>
          </div>
        </header>

        {/* ── Page Content ── */}
        <main className="flex-1 overflow-hidden relative">
          {page === "reports"          ? <ReportPage entries={entries} lang={lang} /> :
           page === "sla"              ? <SLAPage lang={lang} /> :
           page === "security"         ? <SecurityPage entries={entries} lang={lang} /> :
           page === "webshield"        ? <WebShieldPage lang={lang} /> :
           page === "help"             ? <HelpPage lang={lang} /> :
           page === "domain-management"? <DomainManagementPage lang={lang} entries={entries} onAdd={isAdmin ? addDomains : null} onRemove={isAdmin ? removeDomain : null} onRecheck={isAdmin ? recheckOne : null} /> :
           page === "dashboard" ? (
             <DashboardPage
               entries={search ? searchFiltered : dashboardEntries}
               onSelect={selectDomain}
               onRecheck={isAdmin ? recheckOne : null}
               onRemove={isAdmin ? removeDomain : null}
               recheckAll={isAdmin ? recheckAll : null}
               onAddDomain={isAdmin ? () => setPage("domain-management") : null}
               filter={filter}
               search={search}
               schedStatus={schedStatus}
               config={config}
               lang={lang}
             />
           ) : currentEntry ? (
             <DetailPage
               entry={currentEntry}
               onBack={() => setPage("dashboard")}
               onRecheck={isAdmin ? () => recheckOne(currentEntry.domain) : null}
               onRemove={isAdmin ? () => removeDomain(currentEntry.domain) : null}
               config={config}
               lang={lang}
             />
           ) : (
             <div className="p-12 flex flex-col items-center justify-center h-full text-center space-y-6">
               <div className="w-16 h-16 rounded-md flex items-center justify-center" style={{ background: "rgba(239,68,68,0.1)", border: "1px solid rgba(239,68,68,0.2)" }}>
                 <ShieldAlert size={32} className="text-nw-danger" />
               </div>
               <div className="space-y-2">
                 <h2 className="text-xl font-semibold text-nw-text">Page Not Found</h2>
                 <p className="text-sm text-nw-text-secondary">The requested section "{page}" does not exist.</p>
               </div>
               <button
                 onClick={() => setPage("dashboard")}
                 className="nw-btn-secondary flex items-center gap-2"
               >
                 <ArrowLeft size={14} /> Back to Dashboard
               </button>
             </div>
           )}
        </main>
      </div>

      {showCfg && <ConfigModal onClose={() => setShowCfg(false)} config={config} schedStatus={schedStatus} onSave={handleSaveConfig} intervalOptions={intervalOptions} lang={lang} />}
      <CommandPalette entries={entries} open={showCmd} onOpen={() => setShowCmd(true)} onClose={() => setShowCmd(false)} onNavigate={(target) => { setPage(target); setFilter("all"); }} onOpenAdd={() => setPage("domain-management")} onOpenConfig={() => setShowCfg(true)} lang={lang} />
      {showUsers && isAdmin && <UserManageModal onClose={() => setShowUsers(false)} />}
    </div>
  );
}

function AuthGate() {
  const { isAuth } = useAuth();
  if (!isAuth) return <LoginPage />;
  return <AppInner />;
}

export default function App() {
  return (
    <AuthProvider>
      <AuthGate />
    </AuthProvider>
  );
}

function UserManageModal({ onClose }) {
  const [users, setUsers] = useState([]);
  const [loading, setLoading] = useState(true);
  const [showForm, setShowForm] = useState(false);
  const [newUser, setNewUser] = useState({ username: "", password: "", role: "user" });
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    api.listUsers().then(setUsers).catch(() => {}).finally(() => setLoading(false));
  }, []);

  async function handleCreate(e) {
    e.preventDefault();
    if (!newUser.username.trim() || !newUser.password) return;
    setSaving(true);
    setError("");
    try {
      const created = await api.createUser(newUser);
      setUsers((u) => [...u, created]);
      setNewUser({ username: "", password: "", role: "user" });
      setShowForm(false);
    } catch (err) { setError(err.message); } finally { setSaving(false); }
  }

  async function handleDelete(username) {
    if (!confirm(`Delete user "${username}"?`)) return;
    try {
      await api.deleteUser(username);
      setUsers((u) => u.filter((x) => x.username !== username));
    } catch (err) { alert(err.message); }
  }

  async function handleToggle(user) {
    try {
      const updated = await api.updateUser(user.username, { is_active: !user.is_active });
      setUsers((u) => u.map((x) => (x.username === user.username ? updated : x)));
    } catch (err) { alert(err.message); }
  }

  return (
    <div className="fixed inset-0 z-[100] flex items-center justify-center p-6 animate-in fade-in duration-200" style={{ background: "rgba(0,0,0,0.6)" }} onClick={onClose}>
      <div className="w-full max-w-lg rounded-md border border-nw-border p-8 overflow-auto max-h-[85vh] relative shadow-nw-lg" style={{ background: "#24303F" }} onClick={(e) => e.stopPropagation()}>
        <div className="flex items-center justify-between mb-6">
          <div className="flex items-center gap-3">
            <div className="w-10 h-10 rounded-sm flex items-center justify-center" style={{ background: "rgba(168,85,247,0.15)", border: "1px solid rgba(168,85,247,0.3)" }}>
              <Users size={18} className="text-purple-400" />
            </div>
            <div>
              <h3 className="text-base font-semibold text-nw-text">User Management</h3>
              <p className="text-xs text-nw-text-secondary">Identity & access control</p>
            </div>
          </div>
          <button onClick={onClose} className="w-8 h-8 flex items-center justify-center rounded-sm text-nw-text-muted hover:text-nw-text hover:bg-white/5 transition-all">✕</button>
        </div>

        {loading ? (
          <div className="flex justify-center py-12"><Spinner size={24} /></div>
        ) : (
          <div className="space-y-2 mb-6">
            {users.map((u) => (
              <div key={u.username} className={cn(
                "flex items-center justify-between p-3.5 rounded-sm border transition-all",
                u.is_active ? "border-nw-border hover:border-nw-border-strong" : "border-nw-border opacity-50"
              )} style={{ background: "rgba(255,255,255,0.03)" }}>
                <div className="flex items-center gap-3">
                  <div className={cn("w-2 h-2 rounded-full", u.role === "admin" ? "bg-purple-400" : "bg-nw-primary")} />
                  <div>
                    <p className="text-sm font-medium text-nw-text">{u.username}</p>
                    <p className={cn("text-xs capitalize", u.role === "admin" ? "text-purple-400" : "text-nw-primary")}>{u.role}</p>
                  </div>
                </div>
                <div className="flex items-center gap-2">
                  <button onClick={() => handleToggle(u)} className="nw-btn-ghost text-xs px-2 py-1">
                    {u.is_active ? "Suspend" : "Restore"}
                  </button>
                  <button onClick={() => handleDelete(u.username)} className="w-7 h-7 flex items-center justify-center rounded-sm text-nw-text-muted hover:text-nw-danger hover:bg-nw-danger/10 transition-all">
                    <Trash2 size={13} />
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}

        {showForm ? (
          <form onSubmit={handleCreate} className="space-y-4 pt-6 border-t border-nw-border">
            <h4 className="text-xs font-semibold text-nw-text-secondary">Add New User</h4>
            <div className="grid grid-cols-2 gap-3">
              <input className="nw-input text-sm" placeholder="Username" value={newUser.username} onChange={(e) => setNewUser({...newUser, username: e.target.value})} />
              <input className="nw-input text-sm" type="password" placeholder="Password" value={newUser.password} onChange={(e) => setNewUser({...newUser, password: e.target.value})} />
            </div>
            <select
              className="nw-input text-sm"
              value={newUser.role}
              onChange={(e) => setNewUser({...newUser, role: e.target.value})}
            >
              <option value="user" style={{ background: "#24303F" }}>Operator — Audit permissions</option>
              <option value="admin" style={{ background: "#24303F" }}>Administrator — Full control</option>
            </select>
            {error && <p className="text-xs text-nw-danger">{error}</p>}
            <div className="flex gap-3">
              <button type="submit" disabled={saving} className="flex-1 nw-btn-primary text-sm py-2.5">
                {saving ? "Creating..." : "Create User"}
              </button>
              <button type="button" onClick={() => setShowForm(false)} className="nw-btn-secondary text-sm px-5 py-2.5">Cancel</button>
            </div>
          </form>
        ) : (
          <button onClick={() => setShowForm(true)} className="w-full flex items-center justify-center gap-2 py-3.5 rounded-sm border-2 border-dashed border-nw-border text-sm text-nw-text-secondary hover:border-nw-primary hover:text-nw-primary transition-all duration-150">
            <UserPlus size={15} /> Add New User
          </button>
        )}
      </div>
    </div>
  );
}
