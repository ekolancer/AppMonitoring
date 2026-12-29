import { useState, useEffect } from "react";
import { FileDown, Database, BarChart3, Search, LayoutGrid, ShieldAlert } from "lucide-react";
import { ScrollArea } from "@/components/ui/scroll-area";
import { cn } from "@/lib/utils";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";

import { T } from "../lib/i18n";
import { api } from "../lib/api";
import { gradeV, fmtShort } from "../lib/helpers";
import { Pill } from "../components/ui/Pill";
import { Spinner } from "../components/ui/Spinner";

export function ReportPage({ entries}) {
  const t = T.ID;
  const [history, setHistory] = useState(null);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    const controller = new AbortController();
    const { signal } = controller;
    api.getHistory(null, 200, { signal })
      .then((d) => { if (!signal.aborted) setHistory(d.results || []); })
      .catch(() => { if (!signal.aborted) setHistory(null); })
      .finally(() => { if (!signal.aborted) setLoading(false); });
    return () => controller.abort();
  }, []);

  const latColor = (ms) =>
    ms == null ? "text-nw-text-muted"
    : ms < 200  ? "text-nw-success"
    : ms < 600  ? "text-nw-warning"
    : "text-nw-danger";

  return (
    <ScrollArea className="h-full custom-scrollbar">
      <div className="p-4 sm:p-8 space-y-6">

        {/* ── Page Header ── */}
        <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4">
          <div className="flex items-center gap-3">
            <div className="w-10 h-10 rounded-sm flex items-center justify-center" style={{ background: "rgba(16,185,129,0.12)", border: "1px solid rgba(16,185,129,0.2)" }}>
              <BarChart3 size={18} className="text-nw-success" />
            </div>
            <div>
              <h1 className="text-xl font-semibold text-nw-text">{t.reportTitle}</h1>
              <p className="text-sm text-nw-text-secondary mt-0.5">{t.reportSub}</p>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2 self-start sm:self-auto">
            <button
              onClick={() => api.exportSslCriticalPdf()}
              className="flex items-center gap-2 px-4 py-2.5 rounded-sm text-sm font-medium text-white transition-all active:scale-[0.98]"
              style={{ background: "#ef4444", boxShadow: "0 2px 12px rgba(239,68,68,0.3)" }}
            >
              <ShieldAlert size={15} />
              SSL Kritis PDF
            </button>
            <button
              onClick={() => api.exportPdf(null)}
              className="flex items-center gap-2 px-4 py-2.5 rounded-sm text-sm font-medium text-white transition-all active:scale-[0.98]"
              style={{ background: "#10b981", boxShadow: "0 2px 12px rgba(16,185,129,0.3)" }}
            >
              <FileDown size={15} />
              {t.exportAllPdf}
            </button>
          </div>
        </div>

        {/* ── Per-Domain Export ── */}
        {entries.length > 0 && (
          <div className="nw-card p-5">
            <div className="flex items-center gap-3 mb-4">
              <div className="w-8 h-8 rounded-sm flex items-center justify-center border border-nw-border" style={{ background: "rgba(255,255,255,0.04)" }}>
                <LayoutGrid size={14} className="text-nw-text-secondary" />
              </div>
              <div>
                <h3 className="text-sm font-semibold text-nw-text">{t.exportPerDomain}</h3>
                <p className="text-[10px] text-nw-text-muted mt-0.5">Select node for individual audit report</p>
              </div>
            </div>

            <div className="flex flex-wrap gap-2">
              {entries.map((e) => (
                <button
                  key={e.domain}
                  onClick={() => api.exportPdf(e.domain)}
                  className="flex items-center gap-2 px-3 py-2 rounded-sm border border-nw-border text-xs font-medium text-nw-text-secondary hover:text-nw-primary hover:border-nw-primary transition-all"
                  style={{ background: "rgba(255,255,255,0.03)" }}
                >
                  <FileDown size={12} />
                  {e.domain}
                </button>
              ))}
            </div>
          </div>
        )}

        {/* ── History Table ── */}
        <div className="nw-card overflow-hidden">
          <div className="p-5 border-b border-nw-border flex items-center justify-between" style={{ background: "rgba(255,255,255,0.02)" }}>
            <div className="flex items-center gap-3">
              <div className="w-9 h-9 rounded-sm flex items-center justify-center border border-nw-border" style={{ background: "rgba(255,255,255,0.04)" }}>
                <Database size={15} className="text-nw-primary" />
              </div>
              <div>
                <h3 className="text-sm font-semibold text-nw-text">{t.allDomainHistory}</h3>
                <p className="text-[10px] text-nw-text-muted mt-0.5">
                  {history ? `${history.length} audit log records` : "Connecting to archive..."}
                </p>
              </div>
            </div>
            <div className="hidden sm:flex items-center gap-2 px-3 py-1.5 rounded-sm border border-nw-border" style={{ background: "rgba(255,255,255,0.03)" }}>
              <Search size={13} className="text-nw-text-muted" />
              <span className="text-xs text-nw-text-muted">Global Filter</span>
            </div>
          </div>

          <div className="relative min-h-[400px]">
            {loading ? (
              <div className="absolute inset-0 flex flex-col items-center justify-center gap-3 opacity-40">
                <div className="w-10 h-10 rounded-full border-2 border-dashed border-nw-primary animate-spin" />
                <p className="text-xs text-nw-text-muted tracking-wider animate-pulse">Loading telemetry...</p>
              </div>
            ) : !history?.length ? (
              <div className="flex items-center justify-center py-20">
                <div className="text-center space-y-3">
                  <Database size={40} className="text-nw-border-strong mx-auto" />
                  <p className="text-sm text-nw-text-secondary">{t.noHistory}</p>
                </div>
              </div>
            ) : (
              <div className="overflow-x-auto custom-scrollbar">
                <div className="min-w-0 lg:min-w-[960px]">
                  <Table>
                    <TableHeader>
                      <TableRow className="border-none hover:bg-transparent" style={{ background: "rgba(255,255,255,0.02)" }}>
                        <TableHead className="text-[10px] font-medium text-nw-text-muted uppercase tracking-wider py-4 pl-5">#</TableHead>
                        <TableHead className="text-[10px] font-medium text-nw-text-muted uppercase tracking-wider py-4">{t.time}</TableHead>
                        <TableHead className="text-[10px] font-medium text-nw-text-muted uppercase tracking-wider py-4">Domain</TableHead>
                        <TableHead className="hidden lg:table-cell text-[10px] font-medium text-nw-text-muted uppercase tracking-wider py-4">Protocol</TableHead>
                        <TableHead className="text-[10px] font-medium text-nw-text-muted uppercase tracking-wider py-4">{t.latency}</TableHead>
                        <TableHead className="hidden lg:table-cell text-[10px] font-medium text-nw-text-muted uppercase tracking-wider py-4">Security</TableHead>
                        <TableHead className="hidden lg:table-cell text-[10px] font-medium text-nw-text-muted uppercase tracking-wider py-4">{t.grade}</TableHead>
                        <TableHead className="hidden lg:table-cell text-[10px] font-medium text-nw-text-muted uppercase tracking-wider py-4">Exp.</TableHead>
                        <TableHead className="hidden lg:table-cell text-[10px] font-medium text-nw-text-muted uppercase tracking-wider py-4 pr-5">Issuer</TableHead>
                      </TableRow>
                    </TableHeader>
                    <TableBody className="divide-y divide-nw-border">
                      {history.slice(0, 100).map((h, i) => (
                        <TableRow key={h.id || i} className="border-none transition-colors hover:bg-white/[0.02]">
                          <TableCell className="text-nw-text-muted text-xs pl-5">{i + 1}</TableCell>
                          <TableCell className="text-xs text-nw-text-secondary font-mono whitespace-nowrap">
                            {fmtShort(h.checked_at)}
                          </TableCell>
                          <TableCell className="text-xs font-medium text-nw-text">
                            {h.domain}
                          </TableCell>
                          <TableCell className="hidden lg:table-cell">
                            <Pill v={h.http?.online ? "green" : "red"} className="text-[10px] py-0">
                              {h.http?.online ? "ONLINE" : "OFFLINE"}
                            </Pill>
                          </TableCell>
                          <TableCell className={cn("text-xs font-medium tabular-nums", latColor(h.http?.latency_ms))}>
                            {h.http?.latency_ms ? `${h.http.latency_ms}ms` : "—"}
                          </TableCell>
                          <TableCell className="hidden lg:table-cell">
                            <Pill v={h.ssl?.valid ? "green" : "red"} className="text-[10px] py-0">
                              {h.ssl?.valid ? "VALID" : "WARN"}
                            </Pill>
                          </TableCell>
                          <TableCell className="hidden lg:table-cell">
                            <Pill v={gradeV(h.ssl?.grade)} className="text-[10px] py-0 font-mono">
                              {h.ssl?.grade || "—"}
                            </Pill>
                          </TableCell>
                          <TableCell className={cn("hidden lg:table-cell text-xs tabular-nums", h.ssl?.days_remaining != null && h.ssl.days_remaining < 30 ? "text-nw-danger" : "text-nw-text-secondary")}>
                            {h.ssl?.days_remaining ?? "—"}d
                          </TableCell>
                          <TableCell className="hidden lg:table-cell text-xs text-nw-text-muted truncate max-w-[140px] pr-5">
                            {h.ssl?.issuer || "—"}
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

        {/* Footer */}
        <div className="py-8 border-t border-nw-border flex flex-col items-center gap-3">
          <div className="flex gap-2">
            {["bg-nw-primary/30", "bg-nw-success/30", "bg-purple-500/30"].map((c, i) => (
              <div key={i} className={`w-1 h-3 rounded-full ${c}`} />
            ))}
          </div>
          <div className="text-center space-y-1">
            <p className="text-[10px] text-nw-text-muted uppercase tracking-widest">Badan Nasional Penanggulangan Bencana</p>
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
  );
}
