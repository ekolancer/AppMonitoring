import React, { useState, useEffect } from "react";
import { Server, Activity, ShieldAlert, AlertTriangle, Clock, Wifi, WifiOff } from "lucide-react";
import { wsApi } from "../../lib/webshield_api";
import { cn } from "@/lib/utils";

export function OverviewTab({ lang, onNavigate }) {
  const [stats, setStats] = useState(null);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    wsApi.getDashboardStats().then(setStats).catch(() => {}).finally(() => setLoading(false));
  }, []);

  if (loading) return (
    <div className="flex items-center justify-center py-20 text-nw-text-muted text-xs uppercase tracking-widest animate-pulse">
      Synchronizing Data Modules...
    </div>
  );
  if (!stats) return (
    <div className="flex items-center justify-center py-20 text-nw-danger text-xs uppercase tracking-widest">
      Metrics Sync Failure
    </div>
  );

  return (
    <div className="space-y-5">
      {/* Metric Cards */}
      <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-4 gap-4">
        {[
          { icon: Server,       label: "Total Nodes",        value: stats.agents.total,          color: "text-nw-primary",  bg: "bg-nw-primary/10",  border: "border-nw-primary/20",  action: () => onNavigate("agents") },
          { icon: Activity,     label: "Active Nodes",       value: stats.agents.online,          color: "text-nw-success",  bg: "bg-nw-success/10",  border: "border-nw-success/20",  action: () => onNavigate("agents") },
          { icon: ShieldAlert,  label: "Total Threat Events",value: stats.scans.total,            color: "text-nw-warning",  bg: "bg-nw-warning/10",  border: "border-nw-warning/20",  action: () => onNavigate("results") },
          { icon: AlertTriangle,label: "Unresolved Critical",value: stats.scans.critical_alerts,  color: "text-nw-danger",   bg: "bg-nw-danger/10",   border: "border-nw-danger/20",   action: () => onNavigate("results") },
        ].map((c, i) => {
          const Icon = c.icon;
          return (
            <button
              key={i}
              onClick={c.action}
              className="text-left nw-card p-5 hover:border-nw-border-strong transition-all group flex flex-col justify-between min-h-[130px] relative overflow-hidden"
            >
              <div className={cn("w-9 h-9 rounded-sm flex items-center justify-center mb-4 border", c.bg, c.border)}>
                <Icon size={16} className={c.color} />
              </div>
              <div>
                <p className="text-2xl font-bold text-nw-text tabular-nums">{c.value}</p>
                <p className="text-[10px] text-nw-text-muted uppercase tracking-wider mt-1">{c.label}</p>
              </div>
            </button>
          );
        })}
      </div>

      {/* Quick Stats Row */}
      <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
        {[
          { icon: Clock,      label: "Last Scan Activity",  value: stats.last_scan_time || "No scans recorded", color: "text-nw-primary",  bg: "bg-nw-primary/10" },
          { icon: ShieldAlert,label: "Quarantined Files",   value: stats.scans.quarantined ?? 0,                color: "text-nw-warning",  bg: "bg-nw-warning/10" },
          { icon: WifiOff,    label: "Offline Nodes",       value: stats.agents.total - stats.agents.online,    color: "text-nw-text-secondary", bg: "bg-nw-border-strong/30" },
        ].map((c, i) => {
          const Icon = c.icon;
          return (
            <div key={i} className="nw-card p-4 flex items-center gap-4">
              <div className={cn("w-9 h-9 rounded-sm flex items-center justify-center border border-nw-border", c.bg)}>
                <Icon size={15} className={c.color} />
              </div>
              <div>
                <p className="text-[10px] text-nw-text-muted uppercase tracking-wider">{c.label}</p>
                <p className="text-sm font-medium text-nw-text mt-0.5">{c.value}</p>
              </div>
            </div>
          );
        })}
      </div>

      {/* Risk Map */}
      <div className="nw-card p-5">
        <h3 className="text-sm font-semibold text-nw-text mb-4 flex items-center gap-2">
          <ShieldAlert size={15} className="text-nw-danger" />
          High-Risk Topology Map
        </h3>
        <div className="space-y-2">
          {stats.risk_map.length === 0 ? (
            <p className="text-xs text-nw-success py-4 text-center border border-nw-success/20 rounded-sm" style={{ background: "rgba(16,185,129,0.06)" }}>
              No structural vulnerabilities detected across nodes
            </p>
          ) : (
            stats.risk_map.map((rm) => (
              <div key={rm.agent_id} className="flex items-center justify-between p-3 border border-nw-border rounded-sm" style={{ background: "rgba(255,255,255,0.02)" }}>
                <div>
                  <p className="text-sm font-medium text-nw-text">{rm.agent_name}</p>
                  <p className="text-[10px] text-nw-text-muted mt-0.5">ID: {rm.agent_id.substring(0, 8)}</p>
                </div>
                <div className="flex items-center gap-3">
                  <span className="text-xs font-medium text-nw-danger">{rm.high_risks} Critical</span>
                  <button
                    onClick={() => onNavigate("results")}
                    className="px-3 py-1.5 rounded-sm text-xs text-nw-danger hover:bg-nw-danger/10 transition-colors border border-nw-danger/20"
                  >
                    Inspect
                  </button>
                </div>
              </div>
            ))
          )}
        </div>
      </div>
    </div>
  );
}
