import { Bell, LogOut, Menu, Settings, ShieldCheck, Users } from "lucide-react";
import { CommandPalette } from "../CommandPalette";

export function Topbar({ unread, onNotifications, onTag, onIncident, onOpenAdd, onOpenNavigation, entries, onNavigate, onOpenConfig, onOpenUsers, onOpenSessions, isAdmin, onLogout }) {
  return <header className="shell-topbar">
    <button type="button" onClick={onOpenNavigation} className="shell-control shell-menu" aria-label="Buka navigasi"><Menu size={20} /></button>
    <CommandPalette onTag={onTag} onIncident={onIncident} entries={entries} onNavigate={onNavigate} onOpenAdd={onOpenAdd} onOpenConfig={onOpenConfig} />
    <div className="shell-utilities">
      <button type="button" className="shell-control shell-bell" onClick={onNotifications}
        aria-label={`Pusat notifikasi · ${unread.label}`} data-stale={unread.stale}>
        <Bell size={18} aria-hidden="true" />
        <span aria-hidden="true" data-empty={unread.count === 0}>
          {unread.count == null ? (unread.stale ? "—" : "…") : unread.count > 99 ? "99+" : unread.count}
        </span>
      </button>
      {isAdmin && <><button type="button" onClick={onOpenConfig} className="shell-control" aria-label="Konfigurasi global" data-noc-tip="Konfigurasi global"><Settings size={18} /></button><button type="button" onClick={onOpenUsers} className="shell-control" aria-label="Manajemen pengguna" data-noc-tip="Manajemen pengguna"><Users size={18} /></button></>}
      <button type="button" onClick={onOpenSessions} className="shell-control" aria-label="Sesi saya" data-noc-tip="Sesi saya · MFA dan riwayat login"><ShieldCheck size={18} /></button>
      <button type="button" onClick={onLogout} className="shell-control" aria-label="Keluar" data-noc-tip="Keluar"><LogOut size={18} /></button>
    </div>
  </header>;
}
