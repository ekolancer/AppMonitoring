import { useState, useEffect, useRef } from "react";
import { Search, Globe, BarChart3, TrendingUp, Settings, Plus, ArrowRight, Command, HelpCircle } from "lucide-react";
import { T } from "../lib/i18n";
import { Dialog, DialogPortal, DialogOverlay } from "@/components/ui/dialog";
import * as DialogPrimitive from "@radix-ui/react-dialog";
import { cn } from "@/lib/utils";
import { useRole } from "../context/AuthContext";


export function CommandPalette({ entries, open: openProp, onOpen, onClose, onNavigate, onOpenAdd, onOpenConfig, lang }) {
  const t = T[lang] || T.EN || {};
  const [openInternal, setOpenInternal] = useState(false);
  const open = openProp !== undefined ? openProp : openInternal;
  
  const setOpen = (val) => {
    const next = typeof val === "function" ? val(open) : val;
    setOpenInternal(next);
    if (next && onOpen) onOpen();
    if (!next && onClose) onClose();
  };
  
  const { isAdmin } = useRole();
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState(0);
  const inputRef = useRef(null);

  // Open on Ctrl+K / Cmd+K
  useEffect(() => {
    const handler = (e) => {
      if ((e.ctrlKey || e.metaKey) && e.key === "k") {
        e.preventDefault();
        setOpen((p) => !p);
        setQuery("");
        setSelected(0);
      }
      if (e.key === "Escape") setOpen(false);
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, []);

  useEffect(() => {
    if (open) setTimeout(() => inputRef.current?.focus(), 50);
  }, [open]);

  // Build items
  const domainItems = (entries || [])
    .filter((e) => !query || e.domain.toLowerCase().includes(query.toLowerCase()))
    .slice(0, 8)
    .map((e) => ({
      type: "domain",
      label: e.domain,
      sub: e.http?.online ? (t.online || "Online") : e.http ? (t.offline || "Offline") : "—",
      status: e.http?.online ? "online" : e.http ? "offline" : "unknown",
      icon: Globe,
      action: () => { onNavigate(e.domain); setOpen(false); },
    }));

  const navItems = [
    { type: "nav", label: t.dashboard || "Dashboard",     icon: Globe,      action: () => { onNavigate("dashboard"); setOpen(false); } },
    { type: "nav", label: t.reportHistory || "Reports",   icon: BarChart3,   action: () => { onNavigate("reports");   setOpen(false); } },
    { type: "nav", label: t.slaPage       || "SLA",       icon: TrendingUp,  action: () => { onNavigate("sla");       setOpen(false); } },
    { type: "nav", label: t.helpCenter    || "Help Center",icon: HelpCircle,  action: () => { onNavigate("help");      setOpen(false); } },
  ].filter((i) => !query || i.label.toLowerCase().includes(query.toLowerCase()));

  const actionItems = [
    isAdmin && { type: "action", label: t.addDomain || "Add",       icon: Plus,     action: () => { onOpenAdd(); setOpen(false); } },
    isAdmin && { type: "action", label: t.settings  || "Settings",  icon: Settings, action: () => { onOpenConfig(); setOpen(false); } },
  ].filter((i) => i && (!query || i.label.toLowerCase().includes(query.toLowerCase())));

  const allItems = [...domainItems, ...navItems, ...actionItems];

  // Keyboard navigation
  useEffect(() => {
    if (!open) return;
    const handler = (e) => {
      if (e.key === "ArrowDown") { e.preventDefault(); setSelected((p) => Math.min(p + 1, allItems.length - 1)); }
      if (e.key === "ArrowUp")   { e.preventDefault(); setSelected((p) => Math.max(p - 1, 0)); }
      if (e.key === "Enter" && allItems[selected]) { allItems[selected].action(); }
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, [open, allItems, selected]);

  useEffect(() => { setSelected(0); }, [query]);

  const statusColor = (s) => s === "online" ? "var(--nw-success)" : s === "offline" ? "var(--nw-danger)" : "var(--nw-text-muted)";

  const SectionHeader = ({ label }) => (
    <div className="px-3 py-1.5 mt-2 text-[9px] font-bold uppercase tracking-widest text-nw-text-muted/80">
      {label}
    </div>
  );

  let globalIdx = 0;

  return (
    <Dialog open={open} onOpenChange={(val) => { if (!val) onClose(); }}>
      <DialogPortal>
        <DialogOverlay className="bg-black/70 backdrop-blur-sm" />
        <DialogPrimitive.Content
          className="fixed z-50 left-1/2 top-[15vh] -translate-x-1/2 w-full max-w-xl outline-none duration-200 data-[state=open]:animate-in data-[state=closed]:animate-out data-[state=closed]:fade-out-0 data-[state=open]:fade-in-0 data-[state=closed]:zoom-out-95 data-[state=open]:zoom-in-95"
          style={{ padding: "0 16px" }}
        >
          <div className="rounded-sm overflow-hidden shadow-2xl bg-nw-surface border border-nw-border shadow-black/60 flex flex-col">
            {/* Search Input */}
            <div className="flex items-center gap-3 px-4 py-3.5 border-b border-nw-border bg-nw-surface-2">
              <Search size={16} className="text-nw-primary flex-shrink-0" />
              <input
                ref={inputRef}
                className="flex-1 bg-transparent outline-none text-sm font-semibold text-nw-text placeholder-nw-text-muted/50"
                placeholder={t.cpPlaceholder || "Search command..."}
                value={query}
                onChange={(e) => setQuery(e.target.value)}
              />
              <kbd className="text-[9px] px-1.5 py-0.5 flex items-center justify-center rounded-sm font-mono font-bold bg-nw-surface text-nw-text-muted border border-nw-border shadow-nw-sm">
                ESC
              </kbd>
            </div>

            {/* Results */}
            <div className="max-h-[340px] overflow-y-auto py-2 custom-scrollbar px-2 bg-nw-surface">
              {allItems.length === 0 && (
                <div className="flex flex-col items-center justify-center py-12 text-nw-text-muted gap-2">
                  <Command size={22} className="opacity-30" />
                  <p className="text-[10px] font-bold uppercase tracking-widest text-nw-text-muted/70">{t.cpNoResults || "No results found"}</p>
                </div>
              )}

              {domainItems.length > 0 && (
                <>
                  <SectionHeader label={t.domains || "Nodes"} />
                  {domainItems.map((item) => {
                     const idx = globalIdx++;
                     const isSelected = selected === idx;
                     return (
                       <button
                         key={item.label}
                         onClick={item.action}
                         className={cn(
                           "w-full flex items-center gap-3 px-3 py-2 rounded-sm transition-all text-left border border-transparent select-none",
                           isSelected 
                             ? "bg-nw-primary/10 border-nw-primary/30 text-white" 
                             : "text-nw-text-secondary hover:bg-white/5 hover:text-nw-text"
                         )}
                         onMouseEnter={() => setSelected(idx)}
                       >
                         <div className={cn(
                           "w-8 h-8 rounded-sm flex items-center justify-center flex-shrink-0 bg-nw-surface-2 border transition-colors",
                           isSelected ? "border-nw-primary/30" : "border-nw-border"
                         )}>
                           <item.icon size={14} style={{ color: statusColor(item.status) }} />
                         </div>
                         <span className="flex-1 text-sm font-semibold truncate">
                           {item.label}
                         </span>
                         {item.sub && (
                           <span className="text-xs font-semibold uppercase tracking-wider shrink-0" style={{ color: statusColor(item.status) }}>
                             {item.sub}
                           </span>
                         )}
                         <ArrowRight size={13} className={cn(
                           "text-nw-text-muted transition-all duration-200 shrink-0",
                           isSelected ? "translate-x-0.5 opacity-100 text-nw-primary" : "opacity-30"
                         )} />
                       </button>
                     );
                  })}
                </>
              )}

              {navItems.length > 0 && (
                <>
                  <SectionHeader label={t.cpNavigate || "Navigate"} />
                  {navItems.map((item) => {
                    const idx = globalIdx++;
                    const isSelected = selected === idx;
                    return (
                      <button
                        key={item.label}
                        onClick={item.action}
                        className={cn(
                          "w-full flex items-center gap-3 px-3 py-2 rounded-sm transition-all text-left border border-transparent select-none",
                          isSelected 
                            ? "bg-nw-primary/10 border-nw-primary/30 text-white" 
                            : "text-nw-text-secondary hover:bg-white/5 hover:text-nw-text"
                        )}
                        onMouseEnter={() => setSelected(idx)}
                      >
                        <div className={cn(
                          "w-8 h-8 rounded-sm flex items-center justify-center flex-shrink-0 bg-nw-surface-2 border transition-colors",
                          isSelected ? "border-nw-primary/30" : "border-nw-border"
                        )}>
                          <item.icon size={14} className="text-nw-primary" />
                        </div>
                        <span className="flex-1 text-sm font-semibold">{item.label}</span>
                        <ArrowRight size={13} className={cn(
                          "text-nw-text-muted transition-all duration-200 shrink-0",
                          isSelected ? "translate-x-0.5 opacity-100 text-nw-primary" : "opacity-30"
                        )} />
                      </button>
                    );
                  })}
                </>
              )}

              {actionItems.length > 0 && (
                <>
                  <SectionHeader label={t.cpActions || "Actions"} />
                  {actionItems.map((item) => {
                    const idx = globalIdx++;
                    const isSelected = selected === idx;
                    return (
                      <button
                        key={item.label}
                        onClick={item.action}
                        className={cn(
                          "w-full flex items-center gap-3 px-3 py-2 rounded-sm transition-all text-left border border-transparent select-none",
                          isSelected 
                            ? "bg-nw-primary/10 border-nw-primary/30 text-white" 
                            : "text-nw-text-secondary hover:bg-white/5 hover:text-nw-text"
                        )}
                        onMouseEnter={() => setSelected(idx)}
                      >
                        <div className={cn(
                          "w-8 h-8 rounded-sm flex items-center justify-center flex-shrink-0 bg-nw-surface-2 border transition-colors",
                          isSelected ? "border-nw-primary/30" : "border-nw-border"
                        )}>
                          <item.icon size={14} className="text-amber-400" />
                        </div>
                        <span className="flex-1 text-sm font-semibold">{item.label}</span>
                        <ArrowRight size={13} className={cn(
                          "text-nw-text-muted transition-all duration-200 shrink-0",
                          isSelected ? "translate-x-0.5 opacity-100 text-nw-primary" : "opacity-30"
                        )} />
                      </button>
                    );
                  })}
                </>
              )}
            </div>

            {/* Footer */}
            <div className="flex items-center gap-4 px-4 py-2.5 text-[10px] font-semibold border-t border-nw-border bg-nw-surface-2 text-nw-text-muted">
              <span className="flex items-center gap-1">
                <kbd className="px-1 py-0.5 rounded-sm bg-nw-surface border border-nw-border text-nw-text">↑↓</kbd> navigate
              </span>
              <span className="flex items-center gap-1">
                <kbd className="px-1 py-0.5 rounded-sm bg-nw-surface border border-nw-border text-nw-text">↵</kbd> select
              </span>
              <span className="ml-auto flex items-center gap-1">
                <kbd className="px-1.5 py-0.5 rounded-sm bg-nw-surface border border-nw-border text-nw-text">⌘ K</kbd> to toggle
              </span>
            </div>
          </div>
        </DialogPrimitive.Content>
      </DialogPortal>
    </Dialog>
  );
}