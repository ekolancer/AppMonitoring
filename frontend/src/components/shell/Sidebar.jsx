import { useId, useState } from "react";
import { Bell, BarChart3, ChevronDown, Database, FileDown, Globe, ShieldAlert } from "lucide-react";
import { SidebarFooter } from "./SidebarFooter";
import { cn } from "../../lib/utils";

export function Sidebar({ noc, page, filter, stats, isAdmin, auth, loadError, connected, systemHealth, worker, onNavigate, onFilter }) {
  const [expanded, setExpanded] = useState(true);
  const childrenId = useId();
  const text = (en, id) => id;
  const filters = [
    ["online", "Online"],
    ["offline", "Offline"],
    ["ssl-warn", text("SSL warning", "Peringatan SSL")],
  ];
  const collapsedFilter = !expanded && page === "dashboard"
    ? filters.find(([key]) => key === filter)?.[1] : null;
  const item = (key, Icon, label) => <button type="button" key={key} onClick={() => onNavigate(key)} className={cn("shell-nav-item", page === key && "active")} aria-current={page === key ? "page" : undefined}><Icon size={18} aria-hidden="true" /><span>{label}</span></button>;
  return <>
    <div className="shell-brand"><img src="/AppMonLogo.png" alt="" /><div><strong>AppMon</strong><p>Domain Monitoring</p></div></div>
    <nav className="shell-nav" aria-label={text("Main navigation", "Navigasi utama")}>
      {!noc && item("domain-management", Database, text("Domain Management", "Manajemen Domain"))}
      <p className="shell-section">Monitoring</p>
      <div className="shell-monitor-parent" data-filter-active={collapsedFilter ? "" : undefined}>
        <button type="button" onClick={() => onFilter("all")} className={cn("shell-nav-item", page === "dashboard" && filter === "all" && "active")} aria-current={page === "dashboard" && filter === "all" ? "page" : undefined}><Globe size={18} aria-hidden="true" /><span>{text("All domains", "Semua domain")}
          {collapsedFilter && <small className="shell-current-filter">Filter aktif · {collapsedFilter}</small>}
        </span><span className="shell-count">{stats.all}</span></button>
        <button type="button" className="shell-expand" data-noc-tip={expanded ? "Tutup filter monitoring" : "Buka filter monitoring"} aria-label={text(expanded ? "Collapse monitoring filters" : "Expand monitoring filters", expanded ? "Tutup filter monitoring" : "Buka filter monitoring")} aria-expanded={expanded} aria-controls={childrenId} onClick={() => setExpanded(value => !value)}><ChevronDown size={16} aria-hidden="true" /></button>
      </div>
      <div id={childrenId} className="shell-children" hidden={!expanded}>
        {filters.map(([key, label]) => <button type="button" key={key} onClick={() => onFilter(key)} className={cn("shell-nav-item shell-child", page === "dashboard" && filter === key && "active")} aria-current={page === "dashboard" && filter === key ? "page" : undefined}><span className={`shell-dot shell-dot-${key}`} aria-hidden="true" /><span>{label}</span><span className="shell-count">{stats[key]}</span></button>)}
      </div>
      {noc && item("domain-management", Database, text("Domain Management", "Manajemen Domain"))}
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
    <SidebarFooter auth={auth} loadError={loadError} connected={connected}
      systemHealth={systemHealth} worker={worker} helpActive={page === "help"}
      onHelp={() => onNavigate("help")} />
  </>;
}
