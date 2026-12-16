import { useId, useState } from "react";
import { Bell, BarChart3, ChevronDown, Database, FileDown, Globe, HelpCircle, ShieldAlert } from "lucide-react";
import { cn } from "../../lib/utils";

export function Sidebar({ page, filter, stats, lang, isAdmin, auth, loadError, connected, onNavigate, onFilter }) {
  const [expanded, setExpanded] = useState(true);
  const childrenId = useId();
  const text = (en, id) => lang === "ID" ? id : en;
  const item = (key, Icon, label) => <button type="button" key={key} onClick={() => onNavigate(key)} className={cn("shell-nav-item", page === key && "active")} aria-current={page === key ? "page" : undefined}><Icon size={18} aria-hidden="true" /><span>{label}</span></button>;
  return <>
    <div className="shell-brand"><img src="/NetwatchLogo.png" alt="" /><div><strong>APPMON</strong><p>Domain Monitoring</p></div></div>
    <nav className="shell-nav" aria-label={text("Main navigation", "Navigasi utama")}>
      {item("domain-management", Database, text("Domain Management", "Manajemen Domain"))}
      <p className="shell-section">Monitoring</p>
      <div className="shell-monitor-parent">
        <button type="button" onClick={() => onFilter("all")} className={cn("shell-nav-item", page === "dashboard" && filter === "all" && "active")} aria-current={page === "dashboard" && filter === "all" ? "page" : undefined}><Globe size={18} aria-hidden="true" /><span>{text("All domains", "Semua domain")}</span><span className="shell-count">{stats.all}</span></button>
        <button type="button" className="shell-expand" aria-label={text(expanded ? "Collapse monitoring filters" : "Expand monitoring filters", expanded ? "Tutup filter monitoring" : "Buka filter monitoring")} aria-expanded={expanded} aria-controls={childrenId} onClick={() => setExpanded(value => !value)}><ChevronDown size={16} aria-hidden="true" /></button>
      </div>
      <div id={childrenId} className="shell-children" hidden={!expanded}>
        {[["online", "Online"], ["offline", "Offline"], ["ssl-warn", text("SSL warning", "Peringatan SSL")]].map(([key, label]) => <button type="button" key={key} onClick={() => onFilter(key)} className={cn("shell-nav-item shell-child", page === "dashboard" && filter === key && "active")} aria-current={page === "dashboard" && filter === key ? "page" : undefined}><span className={`shell-dot shell-dot-${key}`} aria-hidden="true" /><span>{label}</span><span className="shell-count">{stats[key]}</span></button>)}
      </div>
      <p className="shell-section">{text("Operations", "Operasional")}</p>
      {item("incidents", Bell, text("Incidents & alerts", "Insiden & alert"))}
      {item("analytics", BarChart3, "SLA & time-series")}
      <p className="shell-section">{text("Data & recovery", "Data & pemulihan")}</p>
      {item("reports", FileDown, text("PDF reports", "Laporan PDF"))}
      {isAdmin && item("backups", Database, text("Backup & recovery", "Backup & pemulihan"))}
      <p className="shell-section">{text("Security", "Keamanan")}</p>
      {item("security", ShieldAlert, "Security scan")}
      {item("webshield", ShieldAlert, "WebShield")}
    </nav>
    <footer className="shell-sidebar-footer">
      {item("help", HelpCircle, text("Help & guides", "Bantuan & panduan"))}
      <p className="shell-connection">{loadError ? text("Backend unavailable; data may be stale", "Backend tidak tersedia; data mungkin lama") : connected ? text("Connected to Rust backend", "Terhubung ke backend Rust") : text("Connecting…", "Menghubungkan…")}</p>
      <p className="shell-account">{auth.username} · {auth.role}</p>
    </footer>
  </>;
}
