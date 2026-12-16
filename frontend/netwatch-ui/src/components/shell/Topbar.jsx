import { Check, ChevronDown, Globe, LogOut, Menu, Search, Settings, Users } from "lucide-react";
import * as DropdownMenu from "@radix-ui/react-dropdown-menu";
import { CommandPalette } from "../CommandPalette";
import { ThemeToggle } from "../ThemeToggle";

export function Topbar({ lang, onLanguageChange, search, onSearchChange, onOpenNavigation, entries, onNavigate, onOpenConfig, onOpenUsers, isAdmin, onLogout }) {
  const text = (en, id) => lang === "ID" ? id : en;
  return <header className="shell-topbar">
    <button type="button" onClick={onOpenNavigation} className="shell-control shell-menu" aria-label={text("Open navigation", "Buka navigasi")}><Menu size={20} /></button>
    <label className="shell-search"><Search size={16} aria-hidden="true" /><span className="sr-only">{text("Search domains", "Cari domain")}</span><input value={search} onChange={event => onSearchChange(event.target.value)} placeholder={text("Search domains…", "Cari domain…")} /></label>
    <div className="shell-utilities">
      <DropdownMenu.Root><DropdownMenu.Trigger className="shell-control shell-language" aria-label={text("Language", "Bahasa")}><Globe size={16} aria-hidden="true" /><span>{lang}</span><ChevronDown size={12} className="shell-language-chevron" aria-hidden="true" /></DropdownMenu.Trigger>
        <DropdownMenu.Portal><DropdownMenu.Content className="shell-language-menu" sideOffset={8} align="end" aria-label={text("Choose language", "Pilih bahasa")}>
          <DropdownMenu.RadioGroup value={lang} onValueChange={onLanguageChange}>{[["EN", "English"], ["ID", "Bahasa Indonesia"]].map(([value, label]) => <DropdownMenu.RadioItem key={value} value={value} className="shell-language-option"><span>{label}</span><span className="shell-language-code">{value}</span><DropdownMenu.ItemIndicator><Check size={16} /></DropdownMenu.ItemIndicator></DropdownMenu.RadioItem>)}</DropdownMenu.RadioGroup>
        </DropdownMenu.Content></DropdownMenu.Portal>
      </DropdownMenu.Root>
      <CommandPalette triggerClassName="shell-control shell-commands" entries={entries} onNavigate={onNavigate} onOpenAdd={() => onNavigate("domain-management")} onOpenConfig={onOpenConfig} lang={lang} />
      <ThemeToggle lang={lang} segmented />
      {isAdmin && <><button type="button" onClick={onOpenConfig} className="shell-control" aria-label={text("Global configuration", "Konfigurasi global")} title={text("Global configuration", "Konfigurasi global")}><Settings size={18} /></button><button type="button" onClick={onOpenUsers} className="shell-control" aria-label={text("User management", "Manajemen pengguna")} title={text("User management", "Manajemen pengguna")}><Users size={18} /></button></>}
      <button type="button" onClick={onLogout} className="shell-control" aria-label={text("Sign out", "Keluar")} title={text("Sign out", "Keluar")}><LogOut size={18} /></button>
    </div>
  </header>;
}
