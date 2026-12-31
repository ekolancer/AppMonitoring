import { StatusBadge } from "@/components/StatusBadge";
import { Radio as RadioIcon } from "lucide-react";
import { ContentState } from "@/components/ContentState";
import { useEffect, useState } from "react";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogTitle,
} from "../ui/dialog";
import { useAuth } from "../../context/AuthContext";
import { api } from "../../lib/api";

import { Monitor, Smartphone, Globe, ShieldCheck, LogOut } from "lucide-react";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "../ui/tabs";
import "./noc-sessions.css";
import { AccountMfa } from "./AccountMfa";

const date = new Intl.DateTimeFormat("id-ID", {
  dateStyle: "medium",
  timeStyle: "short",
});
const factors = {
  password: "Kata sandi",
  enrollment: "Pendaftaran MFA",
  totp: "Autentikator",
  recovery_code: "Kode pemulihan",
};
const formatDate = (value) => date.format(new Date(value));

function Client({ agent }) {
  if (!agent) return "Klien tanpa identitas browser";
  const browser = [
    /Edg(?:A|iOS)?\//,
    /OPR\//,
    /Firefox|FxiOS/,
    /Chrome|CriOS/,
    /Safari/,
  ].findIndex((pattern) => pattern.test(agent));
  const system = /iPhone|iPad|Android|Windows|Macintosh|CrOS|Linux/i.exec(
    agent,
  )?.[0];
  if (browser < 0 || !system) return agent;
  const platform =
    system === "Macintosh" ? "macOS" : system === "CrOS" ? "ChromeOS" : system;
  return (
    <details>
      <summary>
        {["Edge", "Opera", "Firefox", "Chrome", "Safari"][browser]} · {platform}
      </summary>
      <p>{agent}</p>
    </details>
  );
}

function SessionList({ rows, active = false }) {
  if (!rows.length) return <ContentState compact kind="empty" title="Belum ada data." />;
  return (
    <div className="session-table" data-history={!active}>
      <div className="session-row session-labels" aria-hidden="true">
        <span>Perangkat / klien</span>
        <span>Metode login</span>
        <span>Masuk</span>
        {active && <span>Berakhir</span>}
      </div>
      <ul>
        {rows.map((row) => {
          const Icon = !row.user_agent
            ? Globe
            : /Android|iPhone|iPad|Mobile/i.test(row.user_agent)
              ? Smartphone
              : Monitor;
          return (
            <li
              key={row.id}
              className="session-row"
              data-current={!!row.current}
            >
              <div className="session-client">
                <Icon aria-hidden size={20} />
                <div>
                  <Client agent={row.user_agent} />
                </div>
                {row.current && <StatusBadge tone="ok" icon={RadioIcon}>Sesi ini</StatusBadge>}
              </div>
              <span className="session-factor">
                {factors[row.factor] ?? row.factor}
              </span>
              <span className="session-date">
                <span>Masuk</span>
                {formatDate(row.signed_in_at)}
              </span>
              {active && (
                <span className="session-date">
                  <span>Berakhir</span>
                  {formatDate(row.expires_at)}
                </span>
              )}
            </li>
          );
        })}
      </ul>
    </div>
  );
}

export function SessionsDialog({ onClose }) {
  const { withRecentAuth, logout } = useAuth();
  const [data, setData] = useState(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    const controller = new AbortController();
    api
      .getSessions({ signal: controller.signal })
      .then(setData)
      .catch((issue) => {
        if (!controller.signal.aborted) setError(issue.message);
      });
    return () => controller.abort();
  }, [attempt]);

  async function revokeAll() {
    setBusy(true);
    setError("");
    try {
      await withRecentAuth(api.revokeAllSessions);
      logout("Seluruh sesi akun telah dicabut. Silakan masuk kembali.");
    } catch (issue) {
      setError(issue.message);
    } finally {
      setBusy(false);
      setConfirming(false);
    }
  }

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && !busy) onClose();
      }}
    >
      <DialogContent
        className="session-noc flex flex-col gap-0 overflow-hidden p-0 w-[calc(100vw-24px)] max-w-[944px] max-h-[92dvh]"
        onOpenAutoFocus={(event) => {
          event.preventDefault();
          event.target.querySelector("h2")?.focus();
        }}
      >
        <header>
          <DialogTitle tabIndex={-1}>
            <ShieldCheck size={22} aria-hidden />
            Sesi saya
          </DialogTitle>
          <DialogDescription>
            Kelola MFA, perangkat aktif, dan 50 login terakhir dalam 30 hari.
          </DialogDescription>
        </header>
        {error && (
          <ContentState compact kind="error" title={error} />
        )}
        {data ? (
          <>
            <div className="session-scroll">
              {data.current_tracked &&
                typeof data.mfa_enabled === "boolean" && (
                  <AccountMfa
                    enabled={data.mfa_enabled}
                    busy={busy}
                    setBusy={setBusy}
                  />
                )}
              {!data.current_tracked && (
                <p className="session-warning">
                  Masuk kembali agar sesi ini tercatat.
                </p>
              )}
              <Tabs defaultValue="active">
                <TabsList aria-label="Aktivitas akun">
                  <TabsTrigger value="active">Sesi aktif</TabsTrigger>
                  <TabsTrigger value="history">Riwayat login</TabsTrigger>
                </TabsList>
                <TabsContent value="active">
                  <SessionList rows={data.active} active />
                </TabsContent>
                <TabsContent value="history">
                  <SessionList rows={data.history} />
                </TabsContent>
              </Tabs>
            </div>
            <footer>
              <span>
                <LogOut size={17} aria-hidden />
                Perangkat ini juga akan keluar.
              </span>
              <button
                className="session-danger"
                disabled={busy}
                onClick={() => setConfirming(true)}
              >
                Keluar dari semua perangkat
              </button>
            </footer>
            {confirming && (
              <Dialog
                open
                onOpenChange={(open) => {
                  if (!open && !busy) setConfirming(false);
                }}
              >
                <DialogContent className="session-prompt">
                  <DialogTitle>
                    <LogOut size={20} aria-hidden />
                    Cabut semua sesi?
                  </DialogTitle>
                  <DialogDescription>
                    Semua perangkat, termasuk perangkat ini, akan keluar.
                  </DialogDescription>
                  <div className="session-actions">
                    <button
                      onClick={() => setConfirming(false)}
                      disabled={busy}
                    >
                      Batal
                    </button>
                    <button
                      className="session-danger"
                      type="button" aria-busy={busy} onClick={revokeAll}
                      disabled={busy}
                    >
                      {busy ? "Mencabut sesi…" : "Cabut semua sesi"}
                    </button>
                  </div>
                </DialogContent>
              </Dialog>
            )}
          </>
        ) : error ? (
          <button
            className="session-retry"
            onClick={() => {
              setError("");
              setAttempt(attempt + 1);
            }}
          >
            Muat ulang
          </button>
        ) : (
          <ContentState compact kind="loading" title="Memuat sesi…" />
        )}
      </DialogContent>
    </Dialog>
  );
}
