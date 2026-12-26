import { LogOut, Menu, Settings, ShieldCheck, Users } from "lucide-react";
import { CommandPalette } from "../CommandPalette";

export function Topbar({ onTag, onIncident, onOpenAdd, onOpenNavigation, entries, onNavigate, onOpenConfig, onOpenUsers, onOpenSessions, isAdmin, onLogout }) {
  return <header className="shell-topbar">
    <button type="button" onClick={onOpenNavigation} className="shell-control shell-menu" aria-label="Buka navigasi"><Menu size={20} /></button>
    <CommandPalette onTag={onTag} onIncident={onIncident} entries={entries} onNavigate={onNavigate} onOpenAdd={onOpenAdd} onOpenConfig={onOpenConfig} />
    <div className="shell-utilities">
      {isAdmin && <><button type="button" onClick={onOpenConfig} className="shell-control" aria-label="Konfigurasi global" title="Konfigurasi global"><Settings size={18} /></button><button type="button" onClick={onOpenUsers} className="shell-control" aria-label="Manajemen pengguna" title="Manajemen pengguna"><Users size={18} /></button></>}
      <button type="button" onClick={onOpenSessions} className="shell-control" aria-label="Sesi dan riwayat login" title="Sesi dan riwayat login"><ShieldCheck size={18} /></button>
      <button type="button" onClick={onLogout} className="shell-control" aria-label="Keluar" title="Keluar"><LogOut size={18} /></button>
    </div>
  </header>;
}
