import { useEffect, useState, useRef } from "react";
import { Users, UserPlus, Trash2 } from "lucide-react";
import { Dialog, DialogContent, DialogTitle, DialogDescription } from "../ui/dialog";
import { useAuth } from "../../context/AuthContext";
import { accountRoleLabel, accountRoles } from "../../lib/account-roles";
import { api } from "../../lib/api";

export function UserManageModal({ onClose }) {
  const { withRecentAuth } = useAuth();
  const [users, setUsers] = useState([]);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [draft, setDraft] = useState({ username: "", password: "", role: "user" });
  const [confirmDelete, setConfirmDelete] = useState(null);
  const initialLoad=useRef(null);
  const mutation=useRef(false);
  useEffect(() => {
    const controller = new AbortController();
    initialLoad.current=controller;
    api.listUsers({ signal: controller.signal }).then((result)=>{if(!controller.signal.aborted)setUsers(result);}).catch((issue) => { if (issue.name !== "AbortError") setError(issue.message); }).finally(() => { if (!controller.signal.aborted) setLoading(false); });
    return () => controller.abort();
  }, []);
  async function mutate(action) {
    if(mutation.current)return;
    mutation.current=true;
    initialLoad.current?.abort();
    setLoading(false);setBusy(true);setError("");
    try {
      const result=await withRecentAuth(action);
      if(result?.username)setUsers((previous)=>[...previous.filter((user)=>user.username!==result.username),result]);
      if(typeof result?.deleted==="string")setUsers((previous)=>previous.filter((user)=>user.username!==result.deleted));
      try {setUsers(await api.listUsers());}
      catch(issue){setError(`Perubahan tersimpan; daftar pengguna belum dapat dimuat ulang: ${issue.message}`);}
    } catch(issue){setError(issue.message);}
    finally{mutation.current=false;setBusy(false);}
  }
  async function create(event) {
    event.preventDefault();
    await mutate(async (options) => { const result=await api.createUser(draft, options); setDraft({ username: "", password: "", role: "user" }); return result; });
  }
  return <Dialog open onOpenChange={(open) => { if (!open && !busy) onClose(); }}><DialogContent className="bg-nw-surface border-nw-border text-nw-text max-h-[90dvh] overflow-auto w-[calc(100%-2rem)]">
    <DialogTitle className="flex items-center gap-2"><Users size={18} />User Management</DialogTitle>
    <DialogDescription className="text-nw-text-secondary">Operator dapat melihat monitoring, insiden, dan laporan. Administrator juga dapat menjalankan pemeriksaan dan mengelola sistem.</DialogDescription>
    {error && <p role="alert" className="text-sm text-[#fca5a5] break-words">{error}</p>}
    {loading ? <p role="status">Loading users…</p> : <ul className="space-y-2">{users.map((user) => <li key={user.username} className="flex flex-wrap items-center gap-2 border border-nw-border rounded-sm p-3"><div className="flex-1 min-w-0"><p className="break-all text-sm">{user.username}</p><p className="text-xs text-nw-text-secondary">{accountRoleLabel(user.role)} · {user.is_active ? "Active" : "Suspended"}</p></div><button disabled={busy} className="nw-btn-secondary text-xs" onClick={() => mutate((options) => api.updateUser(user.username, { is_active: !user.is_active }, options))}>{user.is_active ? "Suspend" : "Restore"}</button><button disabled={busy} aria-label={`Delete user ${user.username}`} className="nw-btn-ghost p-2" onClick={() => setConfirmDelete(user.username)}><Trash2 size={15} /></button></li>)}</ul>}
    {confirmDelete && <div role="alert" className="border border-nw-danger/40 p-3 space-y-2 text-sm"><p>Delete user {confirmDelete}?</p><button disabled={busy} className="nw-btn-secondary" onClick={() => { const name = confirmDelete; setConfirmDelete(null); mutate((options) => api.deleteUser(name, options)); }}>Confirm delete</button><button className="nw-btn-ghost ml-2" onClick={() => setConfirmDelete(null)}>Cancel</button></div>}
    <form onSubmit={create} className="border-t border-nw-border pt-4 space-y-3"><fieldset disabled={busy} className="space-y-3"><h2 className="flex items-center gap-2 text-sm"><UserPlus size={16} />Add user</h2><label className="block text-xs">Username<input className="nw-input mt-1 w-full" autoComplete="off" required maxLength={100} value={draft.username} onChange={(event) => setDraft({ ...draft, username: event.target.value })} /></label><label className="block text-xs">Password<input className="nw-input mt-1 w-full" type="password" autoComplete="new-password" required minLength={12} maxLength={128} value={draft.password} onChange={(event) => setDraft({ ...draft, password: event.target.value })} /></label><label className="block text-xs">Role<select className="nw-input mt-1 w-full" value={draft.role} onChange={(event) => setDraft({ ...draft, role: event.target.value })}>{accountRoles.map(({ value, label }) => <option key={value} value={value}>{label}</option>)}</select></label><button className="nw-btn-primary" disabled={busy}>{busy ? "Saving…" : "Create user"}</button></fieldset></form>
  </DialogContent></Dialog>;
}
