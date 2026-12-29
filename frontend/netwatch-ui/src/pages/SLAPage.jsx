import { useState, useEffect } from "react";
import {
  Globe,
  BarChart3,
  FileDown,
  AlertTriangle,
  ChevronUp,
  ChevronDown,
  Activity,
  History,
  CalendarDays,
  Target,
} from "lucide-react";
import { ScrollArea } from "@/components/ui/scroll-area";
import { cn } from "@/lib/utils";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";

import { T } from "../lib/i18n";
import { api } from "../lib/api";
import { fmtShort, fmtSecs } from "../lib/helpers";
import { Pill } from "../components/ui/Pill";
import { Spinner } from "../components/ui/Spinner";
import { PBar } from "../components/ui/PBar";
import {
  Tooltip,
  TooltipTrigger,
  TooltipContent,
  TooltipProvider,
} from "@/components/ui/tooltip";

export function SLAPage() {
  const t = T.ID;
  const now = new Date();
  const [year, setYear] = useState(now.getFullYear());
  const [month, setMonth] = useState(now.getMonth() + 1);
  const [report, setReport] = useState(null);
  const [expanded, setExpanded] = useState(null);
  const loading = report?.year !== year || report?.month !== month;
  const slaData = loading ? null : report.data;

  useEffect(() => {
    const controller = new AbortController();
    const { signal } = controller;
    api.getAllSLA(year, month, { signal })
      .then((data) => { if (!signal.aborted) setReport({ year, month, data }); })
      .catch(() => { if (!signal.aborted) setReport({ year, month, data: null }); });
    return () => controller.abort();
  }, [year, month]);

  const monthLabel = new Date(year, month - 1, 1).toLocaleString("en-US", {
    month: "long",
    year: "numeric",
  });
  const months = Array.from({ length: 12 }, (_, i) => ({
    value: i + 1,
    label: new Date(2024, i, 1)
      .toLocaleString("en-US", { month: "short" })
      .toUpperCase(),
  }));
  const years = [now.getFullYear() - 1, now.getFullYear()];

  return (
    <TooltipProvider>
      <ScrollArea className="h-full custom-scrollbar">
        <div className="p-4 sm:p-8 space-y-6">
          {/* ── Page Header ── */}
          <div className="flex flex-col lg:flex-row lg:items-center justify-between gap-4">
            <div className="flex items-center gap-3">
              <div
                className="w-10 h-10 rounded-sm flex items-center justify-center"
                style={{
                  background: "rgba(60,80,224,0.12)",
                  border: "1px solid rgba(60,80,224,0.25)",
                }}
              >
                <Activity size={18} className="text-nw-primary" />
              </div>
              <div>
                <h1 className="text-xl font-semibold text-nw-text">
                  {t.slaTitle}
                </h1>
                <div className="flex items-center gap-2 mt-0.5">
                  <p className="text-sm text-nw-text-secondary">{monthLabel}</p>
                  <div className="w-1 h-1 rounded-full bg-nw-primary animate-pulse" />
                </div>
              </div>
            </div>

            <div className="flex flex-wrap items-center gap-3">
              {/* Month/Year Selector */}
              <div
                className="flex items-center gap-0 rounded-sm border border-nw-border overflow-hidden"
                style={{ background: "#1C2434" }}
              >
                <div className="px-3 py-2 flex items-center text-nw-text-muted">
                  <CalendarDays size={14} />
                </div>
                <div className="h-8 w-px bg-nw-border" />
                <select
                  className="bg-transparent text-xs font-medium text-nw-text px-3 py-2 outline-none cursor-pointer appearance-none"
                  value={month}
                  onChange={(e) => setMonth(Number(e.target.value))}
                >
                  {months.map((m) => (
                    <option
                      key={m.value}
                      value={m.value}
                      style={{ background: "#24303F", color: "#DEE4EE" }}
                    >
                      {m.label}
                    </option>
                  ))}
                </select>
                <div className="h-8 w-px bg-nw-border" />
                <select
                  className="bg-transparent text-xs font-medium text-nw-text px-3 py-2 outline-none cursor-pointer appearance-none"
                  value={year}
                  onChange={(e) => setYear(Number(e.target.value))}
                >
                  {years.map((y) => (
                    <option
                      key={y}
                      value={y}
                      style={{ background: "#24303F", color: "#DEE4EE" }}
                    >
                      {y}
                    </option>
                  ))}
                </select>
              </div>

              <button
                onClick={() => api.exportSlaPdf(null, year, month)}
                className="flex items-center gap-2 px-4 py-2.5 rounded-sm text-sm font-medium text-white transition-all active:scale-[0.98]"
                style={{
                  background: "#10b981",
                  boxShadow: "0 2px 12px rgba(16,185,129,0.3)",
                }}
              >
                <FileDown size={15} />
                {t.slaExportPdf}
              </button>
              <button
                onClick={() => api.exportIncidentsPdf(null, year, month)}
                className="flex items-center gap-2 px-4 py-2.5 rounded-sm text-sm font-medium text-white transition-all active:scale-[0.98]"
                style={{
                  background: "#e05c3c",
                  boxShadow: "0 2px 12px rgba(224,92,60,0.3)",
                }}
              >
                <FileDown size={15} />
                Incidents PDF
              </button>
            </div>
          </div>

          {/* ── Loading ── */}
          {loading && (
            <div className="flex flex-col items-center justify-center py-24 gap-4 opacity-40">
              <div className="w-12 h-12 rounded-full border-2 border-dashed border-nw-primary animate-spin" />
              <p className="text-xs text-nw-text-muted tracking-wider animate-pulse">
                Aggregating Infrastructure Stats...
              </p>
            </div>
          )}

          {/* ── SLA Domain Cards ── */}
          <div className="space-y-4">
            {!loading &&
              (slaData?.domains || []).map((r, idx) => (
                <div
                  key={r.domain}
                  className="nw-card overflow-hidden transition-all duration-200 hover:border-nw-border-strong animate-in fade-in slide-in-from-bottom-3"
                  style={{ animationDelay: `${idx * 80}ms` }}
                >
                  {/* Card Header */}
                  <div
                    className="p-5 border-b border-nw-border"
                    style={{ background: "rgba(255,255,255,0.02)" }}
                  >
                    <div className="flex flex-col lg:flex-row lg:items-center justify-between gap-4">
                      <div className="flex items-center gap-4 min-w-0">
                        <div
                          className={cn(
                            "w-10 h-10 rounded-sm flex items-center justify-center flex-shrink-0",
                            r.uptime_pct >= 99
                              ? "bg-nw-success/15 text-nw-success"
                              : "bg-nw-primary/15 text-nw-primary",
                          )}
                        >
                          <Globe size={18} />
                        </div>
                        <div className="min-w-0">
                          <div className="flex items-center gap-2 flex-wrap mb-1">
                            <span className="text-base font-semibold text-nw-text truncate">
                              {r.domain}
                            </span>
                            {/* <Pill v={r.uptime_pct >= 99 ? "green" : r.uptime_pct >= 95 ? "teal" : r.uptime_pct >= 90 ? "amber" : "red"}>
                          {r.uptime_pct.toFixed(2)}% Uptime
                        </Pill> */}
                            {r.open_incidents > 0 && (
                              <Pill v="red" className="animate-pulse">
                                {r.open_incidents} Critical
                              </Pill>
                            )}
                          </div>
                          <p className="text-[10px] text-nw-text-muted">
                            {r.total_checks} samples · Node feed
                          </p>
                        </div>
                      </div>

                      <div className="flex items-center gap-2">
                        <button
                          onClick={() =>
                            setExpanded(expanded === r.domain ? null : r.domain)
                          }
                          className={cn(
                            "flex items-center gap-2 px-3 py-2 rounded-sm text-xs font-medium border transition-all",
                            expanded === r.domain
                              ? "bg-nw-primary/15 border-nw-primary/30 text-nw-primary"
                              : "border-nw-border text-nw-text-secondary hover:border-nw-border-strong hover:text-nw-text",
                          )}
                          style={{
                            background:
                              expanded === r.domain
                                ? undefined
                                : "rgba(255,255,255,0.03)",
                          }}
                        >
                          {expanded === r.domain ? (
                            <ChevronUp size={13} />
                          ) : (
                            <History size={13} />
                          )}
                          {expanded === r.domain ? "Close" : "Incidents"}
                        </button>

                        <Tooltip>
                          <TooltipTrigger asChild>
                            <button
                              onClick={() =>
                                api.exportSlaPdf(r.domain, year, month)
                              }
                              className="w-8 h-8 flex items-center justify-center rounded-sm border border-nw-border text-nw-text-secondary hover:text-nw-success hover:border-nw-success/30 transition-all"
                              style={{ background: "rgba(255,255,255,0.03)" }}
                            >
                              <FileDown size={14} />
                            </button>
                          </TooltipTrigger>
                          <TooltipContent className="bg-nw-surface border border-nw-border text-nw-text shadow-xl">
                            Download SLA PDF
                          </TooltipContent>
                        </Tooltip>

                        <Tooltip>
                          <TooltipTrigger asChild>
                            <button
                              onClick={() =>
                                api.exportIncidentsPdf(r.domain, year, month)
                              }
                              className="w-8 h-8 flex items-center justify-center rounded-sm border border-nw-border text-nw-text-secondary hover:text-orange-400 hover:border-orange-400/30 transition-all"
                              style={{ background: "rgba(255,255,255,0.03)" }}
                            >
                              <AlertTriangle size={14} />
                            </button>
                          </TooltipTrigger>
                          <TooltipContent className="bg-nw-surface border border-nw-border text-nw-text shadow-xl">
                            Download Incidents PDF
                          </TooltipContent>
                        </Tooltip>
                      </div>
                    </div>

                    {/* Metric Tiles */}
                    <div className="grid grid-cols-2 lg:grid-cols-4 gap-3 mt-5">
                      {[
                        {
                          lbl: "Availability",
                          val: `${r.uptime_pct.toFixed(2)}%`,
                          sub: `${r.online_checks} OK / ${r.total_checks}`,
                          col: "text-nw-success",
                          icon: Target,
                          bg: "bg-nw-success/10",
                        },
                        {
                          lbl: "Total Downtime",
                          val: fmtSecs(r.downtime_secs),
                          sub: `${r.incident_count} disruptions`,
                          col: "text-nw-danger",
                          icon: Activity,
                          bg: "bg-nw-danger/10",
                        },
                        {
                          lbl: "MTTR",
                          val: fmtSecs(r.mttr_secs),
                          sub: "Recovery agility",
                          col: "text-nw-warning",
                          icon: History,
                          bg: "bg-nw-warning/10",
                        },
                        {
                          lbl: "MTBF",
                          val: fmtSecs(r.mtbf_secs),
                          sub: "Reliability index",
                          col: "text-nw-primary",
                          icon: Globe,
                          bg: "bg-nw-primary/10",
                        },
                      ].map(({ lbl, val, sub, col, icon: Icon, bg }) => (
                        <div
                          key={lbl}
                          className="p-4 rounded-sm border border-nw-border relative overflow-hidden"
                          style={{ background: "rgba(255,255,255,0.02)" }}
                        >
                          <div
                            className={cn(
                              "absolute top-3 right-3 w-7 h-7 rounded-sm flex items-center justify-center opacity-50",
                              bg,
                            )}
                          >
                            <Icon size={14} className={col} />
                          </div>
                          <p className="text-[10px] text-nw-text-muted mb-2 uppercase tracking-wider">
                            {lbl}
                          </p>
                          <p
                            className={cn(
                              "text-xl font-bold tabular-nums",
                              col,
                            )}
                          >
                            {val.toUpperCase()}
                          </p>
                          <p className="text-[10px] text-nw-text-muted mt-1">
                            {sub}
                          </p>
                        </div>
                      ))}
                    </div>

                    {/* Latency footer */}
                    {r.avg_latency_ms != null && (
                      <div className="flex items-center gap-6 mt-4 pt-4 border-t border-nw-border opacity-60">
                        <div className="flex items-center gap-2">
                          <span className="text-[10px] text-nw-text-muted">
                            Avg Latency
                          </span>
                          <span className="text-xs font-medium text-nw-text-secondary font-mono">
                            {r.avg_latency_ms.toFixed(1)}ms
                          </span>
                        </div>
                        {r.p95_latency_ms != null && (
                          <div className="flex items-center gap-2 border-l border-nw-border pl-6">
                            <span className="text-[10px] text-nw-text-muted">
                              P95
                            </span>
                            <span className="text-xs font-medium text-nw-primary font-mono">
                              {r.p95_latency_ms.toFixed(1)}ms
                            </span>
                          </div>
                        )}
                      </div>
                    )}
                  </div>

                  {/* Incident Drawer */}
                  <div
                    className={cn(
                      "transition-all duration-300 overflow-hidden",
                      expanded === r.domain
                        ? "max-h-[2000px] opacity-100"
                        : "max-h-0 opacity-0",
                    )}
                  >
                    <div className="p-5">
                      <div className="flex items-center gap-3 mb-4">
                        <div className="w-8 h-8 rounded-sm bg-nw-danger/10 border border-nw-danger/20 flex items-center justify-center">
                          <AlertTriangle size={14} className="text-nw-danger" />
                        </div>
                        <div>
                          <h4 className="text-sm font-semibold text-nw-text">
                            {t.incidents} Analytics
                          </h4>
                          <p className="text-[10px] text-nw-text-muted">
                            Service disruption breakdown
                          </p>
                        </div>
                      </div>

                      {r.incidents.length === 0 ? (
                        <div className="py-10 border border-dashed border-nw-border rounded-sm flex flex-col items-center justify-center opacity-40">
                          <p className="text-xs text-nw-text-muted uppercase tracking-wider">
                            {t.noIncidents}
                          </p>
                        </div>
                      ) : (
                        <div className="overflow-x-auto custom-scrollbar rounded-sm border border-nw-border">
                          <div className="min-w-0 md:min-w-[700px]">
                            <Table>
                              <TableHeader>
                                <TableRow
                                  className="border-none hover:bg-transparent"
                                  style={{
                                    background: "rgba(255,255,255,0.03)",
                                  }}
                                >
                                  <TableHead className="text-[10px] font-medium text-nw-text-muted uppercase tracking-wider py-3 pl-4">
                                    #
                                  </TableHead>
                                  <TableHead className="text-[10px] font-medium text-nw-text-muted uppercase tracking-wider py-3">
                                    Commencement
                                  </TableHead>
                                  <TableHead className="text-[10px] font-medium text-nw-text-muted uppercase tracking-wider py-3">
                                    Resolution
                                  </TableHead>
                                  <TableHead className="text-[10px] font-medium text-nw-text-muted uppercase tracking-wider py-3">
                                    Duration
                                  </TableHead>
                                  <TableHead className="hidden md:table-cell text-[10px] font-medium text-nw-text-muted uppercase tracking-wider py-3 pr-4">
                                    Trigger
                                  </TableHead>
                                </TableRow>
                              </TableHeader>
                              <TableBody className="divide-y divide-nw-border">
                                {r.incidents.map((inc, i) => (
                                  <TableRow
                                    key={inc.id}
                                    className="border-none transition-colors hover:bg-white/[0.02]"
                                  >
                                    <TableCell className="text-nw-text-muted text-xs pl-4">
                                      {i + 1}
                                    </TableCell>
                                    <TableCell className="text-xs text-nw-text-secondary font-mono">
                                      {fmtShort(inc.started_at)}
                                    </TableCell>
                                    <TableCell>
                                      {inc.resolved ? (
                                        <span className="text-xs text-nw-success font-mono">
                                          {fmtShort(inc.resolved_at)}
                                        </span>
                                      ) : (
                                        <Pill
                                          v="red"
                                          className="text-[10px] py-0 animate-pulse"
                                        >
                                          Ongoing
                                        </Pill>
                                      )}
                                    </TableCell>
                                    <TableCell className="text-xs font-medium text-nw-text tabular-nums">
                                      {fmtSecs(inc.duration_secs).toUpperCase()}
                                    </TableCell>
                                    <TableCell className="hidden md:table-cell text-xs text-nw-text-secondary max-w-[280px] truncate pr-4">
                                      {inc.trigger_reason ||
                                        "System anomaly detected"}
                                    </TableCell>
                                  </TableRow>
                                ))}
                              </TableBody>
                            </Table>
                          </div>
                        </div>
                      )}
                    </div>
                  </div>
                </div>
              ))}

            {/* Empty state */}
            {!loading && (!slaData || (slaData.domains || []).length === 0) && (
              <div className="flex flex-col items-center justify-center p-20 nw-card opacity-40">
                <BarChart3 size={48} className="text-nw-border-strong mb-4" />
                <p className="text-sm text-nw-text-muted">
                  No data for selected period
                </p>
              </div>
            )}
          </div>

          {/* Footer */}
          <div className="py-8 border-t border-nw-border flex flex-col items-center gap-3">
            <div className="flex gap-2">
              {["bg-nw-primary/30", "bg-nw-success/30", "bg-purple-500/30"].map(
                (c, i) => (
                  <div key={i} className={`w-1 h-3 rounded-full ${c}`} />
                ),
              )}
            </div>
            <div className="text-center space-y-1">
              <p className="text-[10px] text-nw-text-muted uppercase tracking-widest">
                Badan Nasional Penanggulangan Bencana
              </p>
              <div className="flex items-center justify-center gap-2 mt-1">
              <span
                className="text-[10px] px-2 py-0.5 rounded-sm"
                style={{ background: "rgba(16,185,129,0.1)", color: "#10b981" }}
              >
                NetWatch v2.4.0
              </span>
            </div>
            </div>
          </div>
        </div>
      </ScrollArea>
    </TooltipProvider>
  );
}
