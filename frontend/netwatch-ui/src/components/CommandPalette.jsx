import { useCallback, useEffect, useId, useMemo, useRef, useState } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import { Search } from "lucide-react";
import { useRole } from "../context/AuthContext";
import { cn } from "../lib/utils";

export function CommandPalette({ entries = [], onNavigate, onOpenAdd, onOpenConfig }) {
  const { isAdmin } = useRole();
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState(0);
  const input = useRef(null);
  const trigger = useRef(null);
  const returnFocus = useRef(null);
  const listId = useId();
  const changeOpen = useCallback(next => {
    if (next) { returnFocus.current = document.activeElement; setQuery(""); setSelected(0); }
    setOpen(next);
  }, []);
  useEffect(() => {
    const shortcut = event => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k" && !event.defaultPrevented) {
        if (event.target.closest?.('[role="dialog"]') && !open) return;
        event.preventDefault(); changeOpen(!open);
      }
    };
    window.addEventListener("keydown", shortcut);
    return () => window.removeEventListener("keydown", shortcut);
  }, [open, changeOpen]);
  const items = useMemo(() => {
    const pages = [
      ["dashboard", "Dashboard monitoring"],
      ["domain-management", "Manajemen domain"],
      ["incidents", "Insiden dan alert"],
      ["analytics", "SLA & time-series"], ["reports", "Laporan PDF"],
      ["security", "Security scan"], ["webshield", "WebShield"], ["help", "Bantuan"],
      ...(isAdmin ? [["backups", "Backup dan pemulihan"]] : []),
    ].map(([page, label]) => ({ key: page, label, kind: "Halaman", run: () => onNavigate(page) }));
    const actions = isAdmin ? [
      { key: "add", label: "Tambah domain", kind: "Perintah", run: onOpenAdd },
      { key: "config", label: "Konfigurasi global", kind: "Perintah", run: onOpenConfig },
    ] : [];
    const domains = entries.map(entry => ({ key: `domain:${entry.domain}`, label: entry.domain, kind: "Domain", run: () => onNavigate(entry.domain) }));
    const needle = query.trim().toLocaleLowerCase();
    return [...pages, ...actions, ...domains].filter(item => !needle || item.label.toLocaleLowerCase().includes(needle)).sort((a, b) => Number(b.label.toLocaleLowerCase() === needle) - Number(a.label.toLocaleLowerCase() === needle));
  }, [entries, isAdmin, onNavigate, onOpenAdd, onOpenConfig, query]);
  const visibleItems = items.slice(0, 50);
  const active = Math.min(selected, Math.max(0, visibleItems.length - 1));
  useEffect(() => { if (open) document.getElementById(`${listId}-${active}`)?.scrollIntoView({ block: "nearest" }); }, [active, listId, open]);
  const choose = item => { if (item) { changeOpen(false); item.run(); } };
  return <Dialog.Root open={open} onOpenChange={changeOpen}>
    <Dialog.Trigger ref={trigger} aria-controls={open ? `${listId}-dialog` : undefined} className="shell-search" aria-label="Cari domain, menu, atau perintah" title="Ctrl / ⌘ K"><Search size={18} aria-hidden="true" /><span className="shell-search-label">Cari domain, menu, atau perintah…</span><span className="shell-search-mobile">Pencarian</span><kbd className="shell-search-shortcut">Ctrl / ⌘ K</kbd></Dialog.Trigger>
    <Dialog.Portal><Dialog.Overlay className="fixed inset-0 z-[70] bg-black/60" />
      <Dialog.Content id={`${listId}-dialog`} className="fixed z-[71] left-1/2 top-[12dvh] -translate-x-1/2 w-[calc(100vw-24px)] max-w-xl max-h-[80dvh] flex flex-col bg-nw-surface border border-nw-border rounded-md shadow-xl p-4"
        onOpenAutoFocus={event => { event.preventDefault(); input.current?.focus(); }}
        onCloseAutoFocus={event => { event.preventDefault(); (returnFocus.current?.isConnected ? returnFocus.current : trigger.current)?.focus(); }}>
        <div className="flex items-center gap-3 mb-2"><Dialog.Title className="text-base font-semibold flex-1">{"Pencarian"}</Dialog.Title><Dialog.Close className="nw-btn-ghost min-h-10 min-w-10 p-2" aria-label={"Tutup pencarian"}>×</Dialog.Close></div>
        <Dialog.Description className="text-sm text-nw-text-secondary mb-3">{"Cari domain, halaman, atau perintah. Gunakan panah dan Enter untuk memilih; Escape untuk menutup."}</Dialog.Description>
        <label className="sr-only" htmlFor={`${listId}-query`}>{"Cari domain, menu, atau perintah"}</label>
        <input ref={input} id={`${listId}-query`} role="combobox" aria-expanded="true" aria-controls={listId} aria-autocomplete="list" aria-activedescendant={items.length ? `${listId}-${active}` : undefined} className="nw-input" value={query} onChange={event => { setQuery(event.target.value); setSelected(0); }} onKeyDown={event => {
          if (event.key === "ArrowDown" || event.key === "ArrowUp") { event.preventDefault(); setSelected(value => visibleItems.length ? (value + (event.key === "ArrowDown" ? 1 : -1) + visibleItems.length) % visibleItems.length : 0); }
          if (event.key === "Enter") { event.preventDefault(); choose(visibleItems[active]); }
        }} />
        <p role="status" className="mt-2 text-xs text-nw-text-secondary">{items.length > 50 ? `Menampilkan 50 dari ${items.length} hasil. Persempit pencarian.` : `${items.length} hasil`}</p>
        <div role="listbox" id={listId} aria-label={"Hasil pencarian"} className="mt-3 min-h-0 overflow-y-auto space-y-1">
          {visibleItems.map((item, index) => <div key={item.key}><div aria-hidden="true" className="text-xs text-nw-text-secondary px-3 pt-3 pb-1" hidden={index > 0 && visibleItems[index - 1].kind === item.kind}>{item.kind}</div><div id={`${listId}-${index}`} role="option" aria-selected={index === active} className={cn("px-3 py-3 rounded-sm cursor-pointer flex flex-wrap justify-between gap-2 text-sm", index === active ? "bg-nw-primary text-white" : "text-nw-text hover:bg-nw-bg")} onPointerMove={() => setSelected(index)} onClick={() => choose(item)}><span className="break-all">{item.label}</span><span className={index === active ? "text-white" : "text-nw-text-secondary"}>{item.kind}</span></div></div>)}
          {!items.length && <p role="status" className="p-3 text-sm text-nw-text-secondary">{"Tidak ada hasil yang cocok. Coba kata lain."}</p>}
        </div>
      </Dialog.Content>
    </Dialog.Portal>
  </Dialog.Root>;
}
