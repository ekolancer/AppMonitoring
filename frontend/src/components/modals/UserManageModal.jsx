import { RoleBadge, StatusBadge } from "@/components/StatusBadge";
import { ContentState } from "@/components/ContentState";
import { useEffect, useState, useRef } from "react";
import { Users, UserPlus, Trash2, LockKeyhole } from "lucide-react";
import {
  Dialog,
  DialogContent,
  DialogTitle,
  DialogDescription,
} from "../ui/dialog";
import { useAuth } from "../../context/AuthContext";
import { accountRoleLabel, accountRoles } from "../../lib/account-roles";
import { api } from "../../lib/api";

import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "../ui/select";
import "./noc-users.css";

export function UserManageModal({ onClose }) {
  const titleRef = useRef(null);
  const { withRecentAuth } = useAuth();
  const [users, setUsers] = useState([]);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [draft, setDraft] = useState({
    username: "",
    password: "",
    role: "user",
  });
  const [confirmDelete, setConfirmDelete] = useState(null);
  const initialLoad = useRef(null);
  const mutation = useRef(false);
  useEffect(() => {
    const controller = new AbortController();
    initialLoad.current = controller;
    api
      .listUsers({ signal: controller.signal })
      .then((result) => {
        if (!controller.signal.aborted) setUsers(result);
      })
      .catch((issue) => {
        if (issue.name !== "AbortError") setError(issue.message);
      })
      .finally(() => {
        if (!controller.signal.aborted) setLoading(false);
      });
    return () => controller.abort();
  }, []);
  async function mutate(action) {
    if (mutation.current) return;
    mutation.current = true;
    initialLoad.current?.abort();
    setLoading(false);
    setBusy(true);
    setError("");
    try {
      const result = await withRecentAuth(action);
      if (result?.username)
        setUsers((previous) => [
          ...previous.filter((user) => user.username !== result.username),
          result,
        ]);
      if (typeof result?.deleted === "string")
        setUsers((previous) =>
          previous.filter((user) => user.username !== result.deleted),
        );
      try {
        setUsers(await api.listUsers());
      } catch (issue) {
        setError(
          `Perubahan tersimpan; daftar pengguna belum dapat dimuat ulang: ${issue.message}`,
        );
      }
    } catch (issue) {
      setError(issue.message);
    } finally {
      mutation.current = false;
      setBusy(false);
    }
  }
  async function create(event) {
    event.preventDefault();
    await mutate(async (options) => {
      const result = await api.createUser(draft, options);
      setDraft({ username: "", password: "", role: "user" });
      return result;
    });
  }
  const active = users.filter((user) => user.is_active).length;
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && !busy) onClose();
      }}
    >
      <DialogContent
        onOpenAutoFocus={(event) => {
          event.preventDefault();
          titleRef.current?.focus();
        }}
        className="users-noc flex flex-col gap-0 p-0 max-w-[944px] w-[calc(100vw-24px)] max-h-[92dvh] overflow-hidden"
      >
        <header>
          <DialogTitle ref={titleRef} tabIndex={-1}>
            <Users aria-hidden size={22} />
            Manajemen pengguna<span>Admin</span>
          </DialogTitle>
          <DialogDescription>
            Operator dapat melihat monitoring, insiden, dan laporan.
            Administrator juga dapat menjalankan pemeriksaan dan mengelola
            sistem.
          </DialogDescription>
        </header>
        {error && (
          <ContentState compact kind="error" title={error} />
        )}
        <div className="users-scroll">
          <section aria-labelledby="users-list-title">
            <div className="users-count">
              <h3 id="users-list-title">Daftar pengguna</h3>
              {!loading && (!error || users.length > 0) && (
                <span>
                  {active} aktif · {users.length - active} ditangguhkan
                </span>
              )}
            </div>
            <div className="users-table">
              {loading ? (
                <ContentState kind="loading" title="Memuat pengguna…" />
              ) : !users.length ? (
                error ? <p>Data belum tersedia</p> : <ContentState compact kind="empty" title="Belum ada pengguna" />
              ) : (
                <>
                  <div className="users-row users-labels" aria-hidden="true">
                    <span>Pengguna</span>
                    <span>Peran</span>
                    <span>Status</span>
                    <span>Tindakan</span>
                  </div>
                  <ul>
                    {users.map(({ username, role, is_active: enabled }) => (
                      <li key={username} className="users-row">
                        <span
                          className="users-avatar"
                          data-admin={role === "admin"}
                          aria-hidden="true"
                        >
                          {Array.from(username)
                            .slice(0, 2)
                            .join("")
                            .toUpperCase()}
                        </span>
                        <strong>{username}</strong>
                        <RoleBadge admin={role === "admin"}>
                          {accountRoleLabel(role)}
                        </RoleBadge>
                        <StatusBadge className="users-account-status" tone={enabled ? "ok" : "pause"}>
                          {enabled ? "Aktif" : "Ditangguhkan"}
                        </StatusBadge>
                        <div className="users-actions">
                          <button
                            type="button"
                            disabled={busy}
                            aria-label={`${enabled ? "Tangguhkan" : "Pulihkan"} ${username}`}
                            onClick={() =>
                              mutate((options) =>
                                api.updateUser(
                                  username,
                                  { is_active: !enabled },
                                  options,
                                ),
                              )
                            }
                          >
                            {enabled ? "Tangguhkan" : "Pulihkan"}
                          </button>
                          <button
                            type="button"
                            className="users-trash"
                            disabled={busy}
                            aria-label={`Hapus pengguna ${username}`}
                            onClick={() => setConfirmDelete(username)}
                          >
                            <Trash2 size={18} />
                          </button>
                        </div>
                      </li>
                    ))}
                  </ul>
                </>
              )}
            </div>
          </section>
          <form id="users-create" onSubmit={create}>
            <h3>
              <UserPlus size={19} aria-hidden />
              Tambah pengguna
            </h3>
            <fieldset disabled={busy}>
              <label>
                Nama pengguna
                <input
                  autoComplete="off"
                  required
                  maxLength={100}
                  placeholder="Misalnya sari.noc"
                  value={draft.username}
                  onChange={(event) =>
                    setDraft({ ...draft, username: event.target.value })
                  }
                />
                <small>Wajib diisi · Maksimal 100 karakter</small>
              </label>
              <label>
                Kata sandi
                <input
                  type="password"
                  autoComplete="new-password"
                  required
                  minLength={12}
                  maxLength={128}
                  placeholder="Masukkan kata sandi"
                  value={draft.password}
                  onChange={(event) =>
                    setDraft({ ...draft, password: event.target.value })
                  }
                />
                <small>Wajib diisi · 12–128 karakter</small>
              </label>
              <div>
                <label htmlFor="users-role">Peran</label>
                <Select
                  disabled={busy}
                  value={draft.role}
                  onValueChange={(role) =>
                    setDraft((previous) => ({ ...previous, role }))
                  }
                >
                  <SelectTrigger id="users-role">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent className="users-menu">
                    {accountRoles.map(({ value, label }) => (
                      <SelectItem key={value} value={value}>
                        {label}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              </div>
            </fieldset>
          </form>
        </div>
        <footer>
          <span>
            <LockKeyhole size={16} aria-hidden />
            Verifikasi identitas dapat diminta saat menyimpan perubahan.
          </span>
          <button
            className="users-primary"
            form="users-create"
            type="submit"
            disabled={busy}
          >
            {busy ? "Menyimpan…" : "Buat pengguna"}
          </button>
        </footer>
        {confirmDelete && (
          <Dialog
            open
            onOpenChange={(open) => {
              if (!open) setConfirmDelete(null);
            }}
          >
            <DialogContent className="users-delete">
              <DialogTitle>
                <Trash2 size={20} aria-hidden />
                Hapus pengguna?
              </DialogTitle>
              <DialogDescription>
                <strong>{confirmDelete}</strong>Akun ini akan dihapus dari
                sistem.
              </DialogDescription>
              <div>
                <button type="button" onClick={() => setConfirmDelete(null)}>
                  Batal
                </button>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => {
                    const name = confirmDelete;
                    setConfirmDelete(null);
                    mutate((options) => api.deleteUser(name, options));
                  }}
                >
                  Hapus akun
                </button>
              </div>
            </DialogContent>
          </Dialog>
        )}
      </DialogContent>
    </Dialog>
  );
}
