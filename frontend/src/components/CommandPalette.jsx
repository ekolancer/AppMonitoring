import { useCallback, useEffect, useId, useMemo, useRef, useState } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import { ArrowUpRight, Globe, Search, Tag, TriangleAlert, Layers, Settings, X } from "lucide-react";
import { useRole } from "../context/AuthContext";
import { api } from "../lib/api";
import { tagKey } from "../lib/domain-tags";
import { incidentMatches, searchInventory } from "../lib/global-search";
import "./command-palette.css";

const icons = { Domain: Globe, Tag, Insiden: TriangleAlert, Halaman: Layers, Perintah: Settings };

function useIncidentSearch(term) {
  const [result, setResult] = useState(null);
  if (result && result.term !== term) setResult(null);
  useEffect(() => {
    if (!term) return;
    const controller = new AbortController();
    const { signal } = controller;
    const timer = setTimeout(async () => {
      try {
        const page = await api.getIncidents(null, { q: term, limit: 8, signal });
        if (!signal.aborted) setResult({ term, matches: incidentMatches(page), total: page.total });
      } catch (error) {
        if (!signal.aborted) setResult({ term, error: error.status === 403
          ? "Akses insiden ditolak." : "Insiden gagal dimuat. Ulangi pencarian." });
      }
    }, 300);
    return () => { clearTimeout(timer); controller.abort(); };
  }, [term]);
  return term && result?.term === term ? result : null;
}

export function CommandPalette({ entries = [], onTag, onIncident, onNavigate, onOpenAdd, onOpenConfig }) {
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
  const needle = tagKey(query.trim());
  const term = open && Array.from(needle).length >= 2 ? needle : "";
  const incidents = useIncidentSearch(term);
  const inventory = useMemo(() => open ? searchInventory(entries, needle) : null, [entries, needle, open]);
  const items = useMemo(() => {
    if (!inventory) return [];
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
    const menu = [...pages, ...actions].filter(item => tagKey(item.label).includes(needle));
    const domains = inventory.domains.slice(0, 50).map(entry => ({
      key: `domain:${entry.domain}`, label: entry.domain, kind: "Domain", run: () => onNavigate(entry.domain),
    }));
    const tags = inventory.tags.slice(0, 10).map(tag => ({
      key: `tag:${tag.value}`, label: tag.label, kind: "Tag", detail: `${tag.count} domain aktif`, run: () => onTag(tag.value),
    }));
    const records = (incidents?.matches ?? []).map(item => ({
      ...item, key: `incident:${item.id}`, kind: "Insiden", run: () => onIncident(item.id),
    }));
    const local = needle ? [...tags, ...domains, ...menu] : [...menu, ...domains];
    local.sort((a, b) => Number(tagKey(b.label) === needle) - Number(tagKey(a.label) === needle));
    return [...local, ...records];
  }, [inventory, isAdmin, onNavigate, onOpenAdd, onOpenConfig, needle, incidents, onTag, onIncident]);
  const truncated = inventory && (inventory.domains.length > 50 || inventory.tags.length > 10 || incidents?.total > 8);
  const active = Math.min(selected, Math.max(0, items.length - 1));
  useEffect(() => { if (open) document.getElementById(`${listId}-${active}`)?.scrollIntoView({ block: "nearest" }); }, [active, listId, open]);
  const choose = item => { if (item) { changeOpen(false); item.run(); } };
  return <Dialog.Root open={open} onOpenChange={changeOpen}>
    <Dialog.Trigger ref={trigger} aria-controls={open ? `${listId}-dialog` : undefined} className="shell-search" aria-label="Cari domain, tag, atau insiden" data-noc-tip="Ctrl / ⌘ K"><Search size={18} aria-hidden="true" /><span className="shell-search-label">Cari domain, tag, atau insiden…</span><span className="shell-search-mobile">Pencarian</span><kbd className="shell-search-shortcut">Ctrl / ⌘ K</kbd></Dialog.Trigger>
    <Dialog.Portal><Dialog.Overlay className="noc-scrim fixed inset-0 z-[70] bg-black/60" />
      <Dialog.Content id={`${listId}-dialog`} className="noc-search"
        onOpenAutoFocus={event => { event.preventDefault(); input.current?.focus(); }}
        onCloseAutoFocus={event => { event.preventDefault(); (returnFocus.current?.isConnected ? returnFocus.current : trigger.current)?.focus(); }}>
        <Dialog.Title className="sr-only">Pencarian global</Dialog.Title>
        <Dialog.Description className="sr-only">Cari domain, tag, insiden, halaman atau perintah. Gunakan panah dan Enter untuk memilih, Escape untuk menutup.</Dialog.Description>
        <header className="overlay-heading"><Search size={19} aria-hidden="true" />
          <span>Cari di AppMon</span><kbd>Ctrl K</kbd>
          <Dialog.Close aria-label="Tutup pencarian"><X size={18} /></Dialog.Close>
        </header>
        <div className="noc-query">
        <Search size={20} aria-hidden="true" />
        <label className="sr-only" htmlFor={`${listId}-query`}>{"Cari domain, tag, atau insiden"}</label>
        <input ref={input} id={`${listId}-query`} role="combobox" aria-expanded="true" aria-controls={listId} aria-autocomplete="list" aria-activedescendant={items.length ? `${listId}-${active}` : undefined} maxLength={255} autoComplete="off" spellCheck={false} placeholder="Domain, tag, ID insiden…" value={query} onChange={event => { setQuery(event.target.value); setSelected(0); }} onKeyDown={event => {
          if (event.nativeEvent.isComposing) return;
          if (event.key === "ArrowDown" || event.key === "ArrowUp") { event.preventDefault(); setSelected(value => items.length ? (value + (event.key === "ArrowDown" ? 1 : -1) + items.length) % items.length : 0); }
          if (event.key === "Enter") { event.preventDefault(); choose(items[active]); }
        }} />
        </div>
        <div className="noc-results" role="listbox" id={listId} aria-label="Hasil pencarian">
          {items.map((item, index) => {
            const Icon = icons[item.kind];
            return <div key={item.key} id={`${listId}-${index}`} role="option" aria-selected={index === active}
              onPointerMove={() => setSelected(index)} onClick={() => choose(item)}>
              <Icon size={17} aria-hidden="true" />
              <div><strong>{item.label}</strong>{item.detail && <small>{item.detail}</small>}</div>
              <span>{item.kind}{item.status && ` · ${item.status}`}</span>
              <ArrowUpRight size={15} aria-hidden="true" />
            </div>;
          })}
        </div>
        <div className="noc-shortcuts" aria-hidden="true"><span>↑ ↓ Pilih</span><span>Enter Buka</span><span>Esc Tutup</span></div>
        <footer role="status">
          <span>{items.length ? `${items.length} hasil` : term && !incidents ? "Mencari…" : "Tidak ada hasil"}</span>
          <span>{incidents?.error || (term && !incidents ? "Mencari insiden…"
            : !term ? "Ketik minimal 2 karakter untuk insiden"
            : truncated ? "Hasil dibatasi. Persempit pencarian." : `${incidents.total} insiden`)}</span>
        </footer>
      </Dialog.Content>
    </Dialog.Portal>
  </Dialog.Root>;
}
