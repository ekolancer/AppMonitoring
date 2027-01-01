import { PageScope } from "../components/PageScope";
import { ShieldAlert as HeaderIcon } from "lucide-react";
import { RoleBadge, StatusBadge } from "@/components/StatusBadge";
import { ContentState } from "@/components/ContentState";
import { useToast } from "../components/useToast";
import { ShieldAlert as OverlayAlert } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import { wsApi } from "../lib/webshield_api";
import { api } from "../lib/api";
import { saveDownload } from "../lib/download";
import { useRole } from "../context/AuthContext";
import {
  Activity,
  Archive,
  ChevronRight,
  Clock3,
  Download,
  FileText,
  Globe,
  LayoutGrid,
  List,
  RefreshCw,
  Server,
  ShieldAlert,
  TriangleAlert,
} from "lucide-react";
import { DataSelect, DataCheck } from "../components/data-tools/Controls";
import "./noc-dashboard.css";
import "./noc-webshield.css";

const tabs = [
  ["Ringkasan", LayoutGrid],
  ["Agent", Server],
  ["Temuan", ShieldAlert],
  ["Rules", List],
  ["Blackbox", Globe],
  ["Laporan", FileText],
];
const risks = [
  { value: "all", label: "Semua risiko" },
  ...["critical", "high", "medium", "low"].map((value) => ({
    value,
    label: value[0].toUpperCase() + value.slice(1),
  })),
];
const decisions = [
  { value: "acknowledge", label: "Acknowledged" },
  { value: "fp", label: "False positive" },
  { value: "whitelist", label: "Whitelist" },
];
const dateFormat = new Intl.DateTimeFormat("id-ID", {
  dateStyle: "medium",
  timeStyle: "medium",
  timeZone: "Asia/Jakarta",
});
function stamp(value, fallback = "Tidak diketahui") {
  if (!value) return fallback;
  const date = new Date(value);
  return Number.isFinite(date.getTime()) ? dateFormat.format(date) + " WIB" : value;
}
function count(value) {
  return value == null ? "—" : value.toLocaleString("id-ID");
}
const input = "nw-input block w-full mt-2 min-h-11";
const button = "ws-button";
function Evidence({ value }) {
  return (
    <pre className="text-xs whitespace-pre-wrap break-all leading-relaxed">
      {JSON.stringify(value, null, 2)}
    </pre>
  );
}
function useCollection(load) {
  const [snapshot, setSnapshot] = useState(null);
  const [failure, setFailure] = useState(null);
  const [revision, setRevision] = useState(0);
  useEffect(() => {
    const controller = new AbortController();
    load({ signal: controller.signal })
      .then((data) => {
        setSnapshot({ load, data });
        setFailure(null);
      })
      .catch((e) => {
        if (!controller.signal.aborted) setFailure({ load, message: e.message });
      });
    return () => controller.abort();
  }, [load, revision]);
  return {
    value: snapshot?.load === load ? snapshot.data : null,
    error: failure?.load === load ? failure.message : "",
    refresh: () => setRevision((n) => n + 1),
  };
}
function Confirm({ request, close, execute, pending }) {
  return (
    <Dialog.Root
      open={!!request}
      onOpenChange={(open) => {
        if (!open) close();
      }}
    >
      <Dialog.Portal>
        <Dialog.Overlay className="noc-scrim fixed inset-0 z-50 bg-black/60" />
        <Dialog.Content className="ws-dialog fixed z-50 top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 nw-card p-6 w-[calc(100%_-_2rem)] max-w-md space-y-4">
          <Dialog.Title className="font-semibold"><OverlayAlert size={20} aria-hidden="true" />{request?.title}</Dialog.Title>
          <Dialog.Description className="text-sm text-nw-text-secondary">
            {request?.description}
          </Dialog.Description>
          <div className="flex flex-wrap gap-3">
            <Dialog.Close className={button}>Batal</Dialog.Close>
            <button type="button" className={button} disabled={pending} aria-busy={pending} onClick={execute}>
              {pending ? "Memproses…" : "Konfirmasi"}
            </button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
function Agents({ isAdmin }) {
  const { value, error, refresh } = useCollection(wsApi.getAgents);
  const notify = useToast();
  const [message, setMessage] = useState("");
  const [secret, setSecret] = useState(null);
  const [pending, setPending] = useState(false);
  const [confirmation, setConfirmation] = useState(null);
  async function act(operation) {
    setPending(true);
    setMessage("");
    try {
      const data = await operation();
      if (data.api_key) setSecret(data);
      refresh();
      notify("Perubahan agent tersimpan", "WebShield");
    } catch (e) {
      setMessage(e.message);
    } finally {
      setPending(false);
      setConfirmation(null);
    }
  }
  return (
    <section className="space-y-5">
      <p className="text-sm text-nw-text-secondary">
        Status online berdasarkan heartbeat server. Pencabutan key menghentikan akses agent dan mempertahankan
        histori temuan.
      </p>
      {isAdmin && (
        <form
          className="nw-card p-5 ws-register"
          onSubmit={(e) => {
            e.preventDefault();
            const data = new FormData(e.currentTarget);
            act(() =>
              wsApi.registerAgent({
                name: data.get("name"),
                ...(data.get("hostname").trim() ? { server_hostname: data.get("hostname").trim() } : {}),
                ...(data.get("ip").trim() ? { server_ip: data.get("ip").trim() } : {}),
              }),
            );
          }}
        >
          <h2>
            <Server />
            Daftarkan agent
          </h2>
          <label className="text-sm">
            Nama agent · wajib · maks. 128
            <input name="name" required maxLength={128} className={input} />
          </label>
          <label className="text-sm">
            Hostname server · maks. 253
            <input name="hostname" maxLength={253} className={input} />
          </label>
          <label className="text-sm">
            IP server · maks. 64
            <input name="ip" maxLength={64} className={input} />
          </label>
          <button type="submit" className={button + " ws-primary"} disabled={pending}>
            Daftarkan agent
          </button>
        </form>
      )}
      {secret && (
        <div role="status" className="nw-card p-5 space-y-3">
          <p>Credential ditampilkan sekali. Simpan pada konfigurasi agent sebelum menutup pesan ini.</p>
          <p className="break-all text-sm">Agent: {secret.agent_id}</p>
          <code className="block break-all select-all">{secret.api_key}</code>
          <button className={button} onClick={() => setSecret(null)}>
            Tutup credential
          </button>
        </div>
      )}
      {(error || message) && (
        <p role="status" className="text-sm">
          {error || message}
        </p>
      )}
      {!value && !error && <ContentState compact kind="loading" title="Memuat agent…" />}
      {value?.length === 0 && <ContentState compact kind="empty" title="Belum ada agent terdaftar." />}
      {Array.isArray(value) && value.length > 0 && <h2>Agent terdaftar</h2>}
      {Array.isArray(value) &&
        value.map((agent) => (
          <article className="nw-card p-5 ws-row" key={agent.id}>
            <div>
              <h3 className="font-semibold break-all">
                {agent.name}{" "}
                <StatusBadge tone={({ online: "ok", offline: "bad", degraded: "warn" })[agent.status]}>
                  {agent.status}
                </StatusBadge>
              </h3>
              <p className="text-sm break-all">
                {agent.hostname || agent.server_hostname || "Hostname unknown"} ·{" "}
                {agent.ip || agent.server_ip || "IP unknown"}
              </p>
              <p className="text-sm">
                Heartbeat: {stamp(agent.last_heartbeat, "Belum pernah")} · versi {agent.version || "unknown"}
              </p>
              {agent.watch_dirs?.length > 0 && (
                <p className="text-sm break-all">Watch roots: {agent.watch_dirs.join(", ")}</p>
              )}
            </div>
            {isAdmin && agent.status !== "revoked" && (
              <div className="flex flex-wrap gap-3">
                <button
                  disabled={pending}
                  className={button}
                  onClick={() =>
                    setConfirmation({
                      title: "Rotasi credential agent?",
                      description:
                        "Key lama langsung tidak berlaku. Key baru ditampilkan sekali dan perlu dipasang pada agent.",
                      run: () => wsApi.rotateAgent(agent.id),
                    })
                  }
                >
                  Rotasi key
                </button>
                <button
                  disabled={pending}
                  className={button}
                  onClick={() =>
                    setConfirmation({
                      title: "Cabut akses agent?",
                      description:
                        "Agent tidak dapat mengirim heartbeat atau hasil dengan key ini. Histori tetap disimpan.",
                      run: () => wsApi.deleteAgent(agent.id),
                    })
                  }
                >
                  Cabut akses
                </button>
              </div>
            )}
          </article>
        ))}
      <Confirm
        pending={pending}
        request={confirmation}
        close={() => setConfirmation(null)}
        execute={() => act(confirmation.run)}
      />
    </section>
  );
}
function Results({ isAdmin, initialRisk }) {
  const [risk, setRisk] = useState(initialRisk);
  const load = useCallback((options) => wsApi.getResults({ risk_level: risk }, options), [risk]);
  const { value, error, refresh } = useCollection(load);
  const [detail, setDetail] = useState(null);
  const notify = useToast();
  const [message, setMessage] = useState("");
  const [pending, setPending] = useState(false);
  async function open(id) {
    setMessage("");
    setPending(true);
    try {
      setDetail(await wsApi.getResultDetail(id));
    } catch (e) {
      setMessage(e.message);
    } finally {
      setPending(false);
    }
  }
  async function triage(e) {
    e.preventDefault();
    const data = new FormData(e.currentTarget);
    setPending(true);
    setMessage("");
    try {
      await wsApi.updateResultAction(detail.id, data.get("action"), data.get("reason"));
      setDetail(await wsApi.getResultDetail(detail.id));
      refresh();
      notify("Keputusan operator tersimpan", "WebShield · Tanpa aksi filesystem");
    } catch (err) {
      setMessage(err.message);
    } finally {
      setPending(false);
    }
  }
  return (
    <section className="space-y-5">
      <p className="text-sm text-nw-text-secondary">
        Skor dan bukti deteksi belum memastikan adanya malware. Triage hanya mencatat keputusan. Karantina
        file tidak tersedia.
      </p>
      <header>
        <h2>Temuan</h2>
        <DataSelect
          label="Filter risiko"
          options={risks}
          value={risk || "all"}
          onValueChange={(v) => {
            setRisk(v === "all" ? "" : v);
            setDetail(null);
          }}
        />
      </header>
      {(error || message) && <p role="status">{error || message}</p>}
      {!detail && (
        <>
          {!value && !error && <ContentState compact kind="loading" title="Memuat temuan…" />}
          {value?.length === 0 && <ContentState compact kind="empty" title="Belum ada temuan yang cocok." />}
          {Array.isArray(value) &&
            value.map((item) => (
              <article key={item.id} className="nw-card p-5 ws-row">
                <div>
                  <h3 className="font-semibold break-all">{item.file_path || item.url || item.id}</h3>
                  <p className="text-sm">
                    <StatusBadge tone={({ critical: "bad", high: "warn", medium: "info" })[item.risk_level || item.severity]}>
                      {item.risk_level || item.severity || "unknown"}
                    </StatusBadge>{" "}
                    · skor {item.risk_score ?? item.score ?? "unknown"} · keputusan {item.status || "unknown"}
                  </p>
                  <p className="text-sm break-all">
                    Observasi {stamp(item.scanned_at || item.observed_at || item.created_at)}
                  </p>
                </div>
                <button className={button} disabled={pending} onClick={() => open(item.id)}>
                  <FileText />
                  Lihat evidence
                </button>
              </article>
            ))}
        </>
      )}
      {detail && (
        <>
          <button className={button} onClick={() => setDetail(null)} disabled={pending}>
            ← Daftar temuan
          </button>
          <section className="nw-card p-5 space-y-5" aria-label="Detail evidence">
            <h3 className="font-semibold">
              <FileText />
              Evidence temuan
            </h3>
            <Evidence value={detail} />
            {isAdmin && (
              <form onSubmit={triage} className="space-y-4">
                <DataSelect
                  name="action"
                  label="Keputusan operator"
                  defaultValue="acknowledge"
                  options={decisions}
                />
                <label className="text-sm block">
                  Alasan triage · wajib · 1–1.000 karakter
                  <textarea name="reason" required minLength={1} maxLength={1000} className={input} />
                </label>
                <button type="submit" disabled={pending} className="ws-button ws-primary">
                  Simpan triage
                </button>
              </form>
            )}
          </section>
        </>
      )}
    </section>
  );
}
function Rules({ isAdmin }) {
  const { value, error, refresh } = useCollection(wsApi.getRules);
  const [editing, setEditing] = useState(null);
  const notify = useToast();
  const [message, setMessage] = useState("");
  const [pending, setPending] = useState(false);
  const [confirmation, setConfirmation] = useState(null);
  async function execute(operation) {
    setPending(true);
    setMessage("");
    try {
      await operation();
      refresh();
      notify("Perubahan rule tersimpan", "Lihat status validasi dan publikasi pada daftar.");
      setEditing(null);
    } catch (e) {
      setMessage(e.message);
    } finally {
      setPending(false);
      setConfirmation(null);
    }
  }
  function submit(e) {
    e.preventDefault();
    const data = new FormData(e.currentTarget);
    const body = { content: data.get("content"), category: data.get("category") };
    execute(() =>
      editing
        ? wsApi.updateRule(editing.id, body)
        : wsApi.createRule({ ...body, name: data.get("name"), is_active: data.get("active") === "on" }),
    );
  }
  return (
    <section className="space-y-5">
      <p className="text-sm text-nw-text-secondary">
        Rule draft belum menjadi rule aktif. Aktivasi memerlukan validasi compiler; kegagalan tidak mengganti
        publikasi yang sudah valid.
      </p>
      {isAdmin && (
        <form key={editing?.id || "create"} className="nw-card p-5 space-y-4" onSubmit={submit}>
          <h3 className="font-semibold">{editing ? "Edit rule" : "Rule baru"}</h3>
          {!editing && (
            <label className="text-sm block">
              Nama rule · wajib · maks. 128
              <input name="name" required maxLength={128} className={input} />
            </label>
          )}
          <label className="text-sm block">
            Kategori · wajib · maks. 64
            <input
              name="category"
              required
              defaultValue={editing?.category || "custom"}
              maxLength={64}
              className={input}
            />
          </label>
          <label className="text-sm block">
            Konten YARA · wajib · maks. 65.536
            <textarea
              name="content"
              required
              defaultValue={editing?.content || ""}
              maxLength={65536}
              rows={8}
              className={input + " font-mono text-xs"}
            />
          </label>
          {!editing && <DataCheck name="active">Aktifkan setelah lolos validasi</DataCheck>}
          <div className="flex gap-3">
            <button type="submit" className="ws-button ws-primary" disabled={pending}>
              Simpan rule
            </button>
            {editing && (
              <button type="button" className={button} onClick={() => setEditing(null)}>
                Batal edit
              </button>
            )}
          </div>
        </form>
      )}
      {(error || message) && <p role="status">{error || message}</p>}
      {value?.length === 0 && <ContentState compact kind="empty" title="Belum ada rule." />}
      {Array.isArray(value) &&
        value.map((rule) => (
          <article className="nw-card p-5 space-y-3" key={rule.id}>
            <h3 className="font-semibold break-all">{rule.name}</h3>
            <p className="text-sm">
              {rule.category} · versi {rule.version ?? "unknown"} ·{" "}
              <StatusBadge tone={rule.is_active ? "ok" : "idle"}>
                {rule.is_active ? "aktif" : "draft/nonaktif"}
              </StatusBadge>{" "}
              · validasi {rule.validation_status || "unknown"}
            </p>
            <details>
              <summary className="py-3 cursor-pointer min-h-11">Konten rule</summary>
              <pre className="text-xs whitespace-pre-wrap break-all">{rule.content}</pre>
            </details>
            {isAdmin && (
              <div className="flex flex-wrap gap-3">
                <button disabled={pending} className={button} onClick={() => setEditing(rule)}>
                  Edit
                </button>
                <button
                  disabled={pending}
                  className={button}
                  onClick={() => execute(() => wsApi.updateRule(rule.id, { is_active: !rule.is_active }))}
                >
                  {rule.is_active ? "Nonaktifkan" : "Validasi & aktifkan"}
                </button>
                <button
                  disabled={pending}
                  className={button}
                  onClick={() =>
                    setConfirmation({
                      title: "Hapus rule?",
                      description: "Rule dihapus dari koleksi setelah validasi publikasi berhasil.",
                      run: () => wsApi.deleteRule(rule.id),
                    })
                  }
                >
                  Hapus
                </button>
              </div>
            )}
          </article>
        ))}
      <Confirm
        pending={pending}
        request={confirmation}
        close={() => setConfirmation(null)}
        execute={() => execute(confirmation.run)}
      />
    </section>
  );
}
function Blackbox({ isAdmin, domains, username }) {
  const [job, setJob] = useState(() => {
    try {
      return JSON.parse(sessionStorage.getItem(`appmon:blackbox:${username}`) || "null");
    } catch {
      return null;
    }
  });
  useEffect(() => {
    try {
      if (job)
        sessionStorage.setItem(
          `appmon:blackbox:${username}`,
          JSON.stringify({ id: job.id, status: job.status }),
        );
    } catch {
      /* Accepted job status remains available on the server. */
    }
  }, [job, username]);
  const [error, setError] = useState("");
  const [pending, setPending] = useState(false);
  const pendingId = job && !["completed", "failed", "cancelled"].includes(job.status) ? job.id : null;
  useEffect(() => {
    if (!pendingId) return;
    const controller = new AbortController();
    let active = false;
    async function poll() {
      if (active) return;
      active = true;
      try {
        const value = await api.getJob(pendingId, { signal: controller.signal });
        if (!controller.signal.aborted) setJob({ ...value, id: pendingId });
      } catch (e) {
        if (!controller.signal.aborted) setError(e.message);
      } finally {
        active = false;
      }
    }
    poll();
    const timer = setInterval(poll, 2000);
    return () => {
      controller.abort();
      clearInterval(timer);
    };
  }, [pendingId]);
  async function submit(e) {
    e.preventDefault();
    setError("");
    setPending(true);
    const data = new FormData(e.currentTarget);
    try {
      const accepted = await wsApi.triggerBlackboxScan(data.get("url"));
      setJob({ id: accepted.job_id, status: accepted.status });
    } catch (err) {
      setError(err.message);
    } finally {
      setPending(false);
    }
  }
  return (
    <section className="nw-card p-5 space-y-4">
      <h2 className="font-semibold">
        <Globe />
        Blackbox detection
      </h2>
      <p className="text-sm text-nw-text-secondary">
        Periksa target terdaftar yang diotorisasi admin. Keyword dan fingerprint dicatat sebagai evidence;
        hasil tidak otomatis membuktikan malware.
      </p>
      {isAdmin && (
        <form onSubmit={submit} className="space-y-4">
          <label className="text-sm block">
            URL target
            <input
              name="url"
              type="url"
              required
              list="webshield-targets"
              className={input}
              placeholder="https://domain-terdaftar"
            />
            <datalist id="webshield-targets">
              {domains.map((d) => (
                <option key={d.domain} value={`https://${d.domain}`} />
              ))}
            </datalist>
          </label>
          <button type="submit" disabled={pending || !!pendingId} className="ws-button ws-primary">
            Mulai blackbox scan
          </button>
        </form>
      )}
      {error && <ContentState compact kind="error" title={error} />}
      {job && (
        <div role="status">
          <p className="break-all">
            Job {job.id}: {job.status}
          </p>
          <p className="text-sm">
            Progress {job.progress?.completed ?? job.completed ?? 0}/
            {job.progress?.total ?? job.total ?? "unknown"} · gagal {job.progress?.failed ?? job.failed ?? 0}
          </p>
          {job.error_code && <p>{job.error_code}</p>}
          {job.results?.length > 0 && (
            <details>
              <summary className="py-3 cursor-pointer min-h-11">Hasil per target</summary>
              <Evidence value={job.results} />
            </details>
          )}
        </div>
      )}
      <p className="text-sm">Hasil selesai tersedia pada tab Temuan.</p>
    </section>
  );
}
function Reports() {
  const notify = useToast();
  const [message, setMessage] = useState("");
  const [pending, setPending] = useState(false);
  async function download() {
    setPending(true);
    setMessage("");
    try {
      saveDownload(await wsApi.generateReport(), "AppMon-WebShield.pdf");
      notify("Laporan WebShield siap diunduh", "WebShield · PDF", { pdf: true });
    } catch (e) {
      setMessage(e.message);
    } finally {
      setPending(false);
    }
  }
  return (
    <section className="nw-card p-5 space-y-4">
      <h2 className="font-semibold">
        <FileText />
        Laporan WebShield
      </h2>
      <p className="text-sm text-nw-text-secondary">
        Laporan mengambil temuan tersimpan dan keputusan operator. Laporan tidak memulai scan.
      </p>
      <button className="ws-button ws-primary" type="button" aria-busy={pending} disabled={pending} onClick={download}>
        <Download />
        {pending ? "Menyiapkan…" : "Unduh PDF WebShield"}
      </button>
      {message && <p role="status">{message}</p>}
    </section>
  );
}
function Overview({ navigate }) {
  const { value, error, refresh } = useCollection(wsApi.getDashboardStats);
  const agents = value?.agents;
  const scans = value?.scans;
  const fraction = agents?.total > 0 && agents.online != null ? agents.online / agents.total : 0;
  const map = value?.risk_map || [];
  const max = map.reduce((peak, item) => Math.max(peak, item.high_risks ?? 0), 1);
  const metrics = [
    ["Agent terdaftar", agents?.total, "Semua agent", Server, "low", "Agent"],
    ["Agent online", agents?.online, "Heartbeat server", Activity, "online", "Agent"],
    ["Hasil scan tersimpan", scans?.total, "Seluruh temuan", Archive, "neutral", "Temuan"],
    ["Alert kritis", scans?.critical_alerts, "Belum diakui", TriangleAlert, "critical", "Temuan"],
  ];
  return (
    <section className="ws-overview">
      <header>
        <h2>Ringkasan WebShield</h2>
        <button className={button} onClick={refresh}>
          <RefreshCw />
          Muat ringkasan
        </button>
      </header>
      {error && <ContentState compact kind="error" title={error} />}
      {value ? (
        <>
          <div className="ws-kpis">
            {metrics.map(([label, n, hint, Icon, tone, page]) => (
              <button
                type="button"
                className="nw-card"
                data-tone={tone}
                key={label}
                onClick={() => navigate(page, tone === "critical" ? "critical" : "")}
              >
                <span>
                  <Icon />
                  {label}
                </span>
                <strong>{count(n)}</strong>
                <small>
                  {hint}
                  <ChevronRight />
                </small>
              </button>
            ))}
          </div>
          <div className="ws-charts">
            <section className="nw-card">
              <h3>
                <ShieldAlert />
                Temuan berisiko tinggi per agent
              </h3>
              {map.length ? (
                <ul>
                  {map.map((item) => (
                    <li key={item.agent_id}>
                      <span>{item.agent_name}</span>
                      <strong>{count(item.high_risks)}</strong>
                      <div aria-hidden="true">
                        <div className="plot-risk-bar" style={{ width: ((item.high_risks ?? 0) / max) * 100 + "%" }} />
                      </div>
                    </li>
                  ))}
                </ul>
              ) : (
                <ContentState compact kind="empty" title="Belum ada data risiko per agent." />
              )}
            </section>
            <section className="nw-card ws-agents">
              <h3>
                <Activity />
                Status agent
              </h3>
              <div className="ws-gauge">
                <svg viewBox="0 0 176 176" aria-hidden="true">
                  {Array.from({ length: 72 }, (_, i) => (
                    <circle
                      key={i}
                      cx="88"
                      cy="9"
                      r="2.7"
                      transform={`rotate(${i * 5} 88 88)`}
                      fill={i < Math.round(fraction * 72) ? "var(--plot-mint)" : "var(--plot-track)"}
                    />
                  ))}
                </svg>
                <strong>
                  {count(agents?.online)} / {count(agents?.total)}
                </strong>
                Agent online
              </div>
              <footer>
                <span>
                  <Clock3 />
                  Scan terakhir
                </span>
                <strong data-tip-detail="" tabIndex={0} data-noc-tip={value.last_scan_time}>{stamp(value.last_scan_time, "Belum ada")}</strong>
              </footer>
            </section>
          </div>
        </>
      ) : (
        !error && <ContentState compact kind="loading" title="Memuat ringkasan…" />
      )}
      <p>WebShield hanya mencatat deteksi dan keputusan. Karantina file tidak tersedia.</p>
    </section>
  );
}
export function WebShieldPage({ domains = [], username }) {
  const { isAdmin } = useRole();
  const [tab, setTab] = useState("Ringkasan");
  const [initialRisk, setInitialRisk] = useState("");
  function navigate(name, risk = "") {
    setInitialRisk(risk);
    setTab(name);
  }
  return (
    <div className="ws-noc">
      <header>
        <PageScope icon={HeaderIcon}>Keamanan</PageScope>
        <h1>WebShield</h1>
        <RoleBadge admin={isAdmin}>
          {isAdmin ? "Admin" : "Operator"}
        </RoleBadge>
        <p>Agent, bukti deteksi, dan keputusan operator.</p>
      </header>
      <nav aria-label="Bagian WebShield" data-noc-tabs="">
        {tabs.map(([name, Icon]) => (
          <button key={name} aria-current={name === tab ? "page" : undefined} onClick={() => navigate(name)}>
            <Icon />
            {name}
          </button>
        ))}
      </nav>
      {tab === "Ringkasan" ? (
        <Overview navigate={navigate} />
      ) : tab === "Agent" ? (
        <Agents isAdmin={isAdmin} />
      ) : tab === "Temuan" ? (
        <Results isAdmin={isAdmin} initialRisk={initialRisk} />
      ) : tab === "Rules" ? (
        <Rules isAdmin={isAdmin} />
      ) : tab === "Blackbox" ? (
        <Blackbox isAdmin={isAdmin} domains={domains} username={username} />
      ) : (
        <Reports />
      )}
    </div>
  );
}
