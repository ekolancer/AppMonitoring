import { useEffect, useRef, useState } from "react";
import { ShieldCheck, Bell, KeyRound, Activity, Settings, Save, RefreshCw, Send, Eye, EyeOff } from "lucide-react";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { Input } from "@/components/ui/input";
import { api } from "../../lib/api";
import { ConfigRevisionHistory } from "../ConfigRevisionHistory";

import { Select, SelectTrigger, SelectContent, SelectItem, SelectValue } from "@/components/ui/select";
import "./noc-settings.css";

function Choice({ id, value, options, onChange }) {
  return <Select value={String(value ?? "")} onValueChange={onChange}>
    <SelectTrigger id={id}><SelectValue /></SelectTrigger>
    <SelectContent className="settings-menu">
      {options.map(([key, label]) => <SelectItem key={key} value={String(key)}>{label}</SelectItem>)}
    </SelectContent>
  </Select>;
}

const SECRET_FIELDS = [
  ["telegram_bot_token", "Bot token"],
  ["telegram_chat_id", "Chat ID tujuan"],
  ["telegram_webhook_secret", "Webhook secret"],
];
const LATENCY_FIELDS = [
  ["latency_baseline_window", "Sampel baseline", 1, 10000],
  ["latency_anomaly_consecutive", "Anomali berturut-turut", 1, 10000],
  ["latency_mad_k", "Ambang MAD", 0.1, 100000, 0.1],
  ["latency_spike_multiplier", "Pengali baseline", 0.1, 100000, 0.1],
  ["latency_min_floor_ms", "Batas bawah latency (ms)", 0, 100000, 1],
  ["latency_alert_cooldown_mins", "Jeda alert latensi (menit)", 0, 10000],
  ["latency_recovery_grace_mins", "Jeda setelah pulih (menit)", 0, 10000],
];
const FLAP_FIELDS = [
  ["alert_failure_threshold", "Kegagalan sebelum offline", 1, 10000],
  ["alert_offline_cooldown_mins", "Jeda alert gangguan (menit)", 0, 10000],
  ["incident_reminder_interval_mins", "Interval pengingat downtime (menit, 0 untuk nonaktif)", 0, 10000],
  ["alert_recovery_threshold", "Sukses beruntun sebelum pulih", 1, 10000],
  ["flap_threshold", "Perubahan status untuk flapping", 1, 10000],
  ["flap_window_mins", "Jendela flapping (menit)", 1, 10000],
  ["flap_cooldown_mins", "Jeda alert flapping (menit)", 1, 10000],
];
const GRADE_FIELDS = [
  ["grade_tls13_score", "Skor TLS 1.3"], ["grade_tls12_score", "Skor TLS 1.2"],
  ["grade_aes256_score", "Skor AES 256"], ["grade_aes128_score", "Skor AES 128"],
  ["grade_days60_score", "Skor masa berlaku >60 hari"], ["grade_days14_score", "Skor masa berlaku >14 hari"],
  ["grade_a_threshold", "Ambang grade A"], ["grade_b_threshold", "Ambang grade B"], ["grade_c_threshold", "Ambang grade C"],
];
const newSecrets = () => Object.fromEntries(SECRET_FIELDS.map(([key]) => [key, { op: "none", value: "" }]));
const pretty = (value) => JSON.stringify(value, null, 2);
const networkValue = (text) => { try { return JSON.parse(text); } catch { return null; } };
const terminal = (job) => ["completed", "failed", "cancelled"].includes(job?.status);
const inputFocus = "border-[#718096] focus-visible:border-[#a5b4fc] focus-visible:ring-[#a5b4fc]";
const control = `nw-input w-full min-h-10 text-sm ${inputFocus} focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[#a5b4fc]`;

function NumberField({ name, title, value, onChange, min = 0, max = 1000, step = 1 }) {
  return <label className="flex min-w-0 flex-col gap-2 text-xs text-nw-text-secondary" htmlFor={`config-${name}`}>
    {title}
    <span className="settings-number">
    <Input className={inputFocus} id={`config-${name}`} type="number" value={value ?? ""} min={min} max={max} step={step}
      required onChange={(event) => onChange(name, event.target.value === "" ? "" : Number(event.target.value))} />
    <small>{min.toLocaleString("id-ID")} – {max.toLocaleString("id-ID")}{step < 1 && " · langkah 0,1"}</small>
    </span>
  </label>;
}
function Checkbox({ name, title, checked, onChange }) {
  return <label className="settings-switch flex items-center gap-3 py-2 text-sm text-nw-text" htmlFor={`config-${name}`}>
    <input id={`config-${name}`} type="checkbox" className="h-4 w-4 accent-nw-primary" checked={!!checked}
      onChange={(event) => onChange(name, event.target.checked)} />{title}
  </label>;
}

export function ConfigModal({ onClose, config, schedStatus, onSave, intervalOptions }) {
  const [tab, setTab] = useState("monitoring");
  const [section, setSection] = useState("telegram");
  const [historyOpen, setHistoryOpen] = useState(false);
  const [baseline, setBaseline] = useState(config);
  const [draft, setDraft] = useState({ ...config?.settings });
  const [secrets, setSecrets] = useState(newSecrets);
  const [networkText, setNetworkText] = useState(pretty(config?.settings?.network_policy ?? { private_target_allowlist: [] }));
  const [commandText, setCommandText] = useState(pretty(config?.settings?.telegram_command_allowlist ?? []));
  const [visible, setVisible] = useState({});
  const [saving, setSaving] = useState(false);
  const [reloading, setReloading] = useState(false);
  const [conflict, setConflict] = useState(false);
  const [message, setMessage] = useState(null);
  const [job, setJob] = useState(null);
  const [polling, setPolling] = useState(false);
  const [testMessage, setTestMessage] = useState("");
  const pollController = useRef(null);
  const configWhenLoaded = useRef(config);
  useEffect(() => () => pollController.current?.abort(), []);
  const available = Number.isInteger(baseline?.revision) && !!baseline?.settings;
  const stale = conflict || (available && config && config !== configWhenLoaded.current
    && (config.instance_epoch !== baseline.instance_epoch || config.revision > baseline.revision));
  const choices = intervalOptions?.length ? intervalOptions : [60, 300, 600, 900, 1800, 3600, 7200, 21600, 43200, 86400].map((seconds) => ({ seconds, label: seconds < 3600 ? `${seconds / 60}m` : `${seconds / 3600}h` }));
  const set = (name, value) => setDraft((previous) => ({ ...previous, [name]: value }));
  const dirty = available && (
    JSON.stringify(draft) !== JSON.stringify(baseline.settings)
    || SECRET_FIELDS.some(([key]) => secrets[key].op !== "none")
    || networkText !== pretty(baseline.settings.network_policy ?? { private_target_allowlist: [] })
    || commandText !== pretty(baseline.settings.telegram_command_allowlist ?? [])
  );
  const apply = (next) => {
    if (!Number.isInteger(next?.revision) || !next.settings) throw new Error("Respons konfigurasi tidak valid.");
    configWhenLoaded.current = config;
    setBaseline(next); setDraft({ ...next.settings }); setSecrets(newSecrets()); setVisible({});
    setNetworkText(pretty(next.settings.network_policy ?? { private_target_allowlist: [] }));
    setCommandText(pretty(next.settings.telegram_command_allowlist ?? [])); setConflict(false);
  };
  const save = async (event) => {
    event.preventDefault();
    if (!available || saving || stale || !dirty) return;
    const invalid = event.currentTarget.querySelector("input:invalid");
    if (invalid) {
      setTab(invalid.closest("[data-panel]").dataset.panel);
      const group = invalid.closest("[data-section]");
      if (group) setSection(group.dataset.section);
      const details = invalid.closest("details");
      if (details) details.open = true;
      requestAnimationFrame(() => invalid.reportValidity());
      return;
    }
    setSaving(true); setMessage(null);
    try {
      let network, commands;
      try { network = JSON.parse(networkText); commands = JSON.parse(commandText); }
      catch { throw new Error("Allowlist harus berupa JSON yang valid."); }
      const next = { ...draft, network_policy: network, telegram_command_allowlist: commands };
      const settings = Object.fromEntries(Object.entries(next).filter(([key, value]) => JSON.stringify(value) !== JSON.stringify(baseline.settings[key])));
      for (const [key, value] of Object.entries(settings)) {
        if (typeof baseline.settings[key] === "number" && (typeof value !== "number" || !Number.isFinite(value))) {
          throw new Error("Lengkapi nilai angka sebelum menyimpan.");
        }
      }
      const operations = {};
      for (const [key] of SECRET_FIELDS) {
        const operation = secrets[key];
        if (operation.op === "set") {
          if (!operation.value.trim()) throw new Error("Isi nilai baru untuk secret yang akan diganti.");
          operations[key] = { op: "set", value: operation.value };
        } else if (operation.op === "clear") operations[key] = { op: "clear" };
      }
      const saved = await onSave({ revision: baseline.revision, settings, secrets: operations });
      apply(saved); setMessage({ type: "success", text: "Konfigurasi tersimpan. Nilai secret tetap tidak ditampilkan." });
    } catch (error) {
      if (error.status === 409) {
        setConflict(true);
        setMessage({ type: "error", text: "Konfigurasi telah berubah di sesi lain. Muat versi terbaru, lalu terapkan kembali perubahan Anda." });
      } else setMessage({ type: "error", text: error.message || "Konfigurasi gagal disimpan." });
    } finally { setSaving(false); }
  };
  const reload = async () => {
    setReloading(true); setMessage(null);
    try { apply(await api.getConfig()); setMessage({ type: "success", text: "Versi terbaru dimuat. Perubahan yang belum disimpan dibuang." }); }
    catch (error) { setMessage({ type: "error", text: error.message || "Gagal memuat konfigurasi." }); }
    finally { setReloading(false); }
  };
  const poll = async (accepted, controller) => {
    const deadline = Date.now() + 60000;
    while (!controller.signal.aborted && Date.now() < deadline) {
      const next = await api.getJob(accepted.job_id, { signal: controller.signal });
      if (controller.signal.aborted) return;
      setJob(next);
      if (terminal(next)) {
        setTestMessage(next.status === "completed" ? "Pesan uji selesai dikirim." : `Job ${next.status}: ${next.error_code || "periksa status pengiriman"}.`);
        return;
      }
      setTestMessage(`Job diterima dan masih ${next.status || "pending"}.`);
      await new Promise((resolve) => {
        const finish = () => { window.clearTimeout(timer); controller.signal.removeEventListener("abort", finish); resolve(); };
        const timer = window.setTimeout(finish, 1500);
        controller.signal.addEventListener("abort", finish, { once: true });
      });
    }
    if (!controller.signal.aborted) setTestMessage("Job masih diproses. Anda dapat memeriksa statusnya kembali tanpa mengirim job baru.");
  };
  const testTelegram = async (existing = null) => {
    if (polling || (!existing && dirty)) return;
    pollController.current?.abort();
    const controller = new AbortController(); pollController.current = controller;
    setPolling(true); setTestMessage("");
    try {
      const accepted = existing || await api.testTelegram({}, { signal: controller.signal });
      if (controller.signal.aborted) return;
      setJob(accepted); setTestMessage("Job uji diterima; menunggu pengiriman.");
      await poll(accepted, controller);
    } catch (error) {
      if (!controller.signal.aborted) setTestMessage(`Pemeriksaan belum selesai: ${error.message || "server tidak tersedia"}. Job yang sudah diterima tetap dapat dilacak.`);
    } finally { if (!controller.signal.aborted) setPolling(false); }
  };
  const buttonDisabled = saving || reloading || polling;
  const configured = (key) => !!baseline?.secret_status?.[`${key}_configured`];
  const suffixRules = networkValue(networkText)?.domain_suffix_allowlist;
  const bnpbEnabled = Array.isArray(suffixRules) && suffixRules.some((rule) => rule?.root === "bnpb.go.id");
  const setBnpb = (_name, enabled) => {
    const policy = networkValue(networkText);
    if (!policy || typeof policy !== "object" || Array.isArray(policy)) {
      setMessage({ type: "error", text: "Perbaiki JSON pada pengaturan lanjutan sebelum mengubah izin BNPB." });
      return;
    }
    const rules = (Array.isArray(policy.domain_suffix_allowlist) ? policy.domain_suffix_allowlist : []).filter((rule) => rule?.root !== "bnpb.go.id");
    setNetworkText(pretty({ ...policy, domain_suffix_allowlist: enabled ? [...rules, { root: "bnpb.go.id" }] : rules }));
  };

  return <Dialog open onOpenChange={(open) => { if (!open && !saving) onClose(); }}>
    <DialogContent className="settings-noc flex flex-col gap-0 p-0 overflow-hidden w-[calc(100vw-24px)] max-w-[944px] max-h-[92dvh]">
      <DialogHeader className="settings-header shrink-0">
        <DialogTitle className="flex items-center gap-3"><Settings size={22} aria-hidden="true" />Pengaturan <span>Admin</span></DialogTitle>
        <DialogDescription>Atur monitoring, TLS, dan alert. Perubahan berlaku setelah disimpan.</DialogDescription>
        <ConfigRevisionHistory revision={baseline?.revision} onToggle={setHistoryOpen} />
      </DialogHeader>
      <div hidden={historyOpen} className="settings-body">
      {!available ? <div className="p-6 space-y-4"><p role="alert">Konfigurasi belum tersedia.</p><button className="nw-btn-secondary" type="button" onClick={reload} disabled={reloading}>Muat ulang</button></div>
      : <form noValidate onSubmit={save} className="flex min-h-0 flex-col" aria-busy={saving}>
        <fieldset disabled={saving || reloading} className="flex min-h-0 flex-col border-0 p-0 m-0">
        <Tabs value={tab} onValueChange={setTab} className="flex min-h-0 flex-col">
          <div className="px-5 sm:px-6 pt-3 shrink-0"><TabsList className="grid w-full grid-cols-3 h-11" aria-label="Bagian konfigurasi">
            <TabsTrigger value="monitoring" className="min-h-9">Monitoring</TabsTrigger>
            <TabsTrigger value="tls" className="min-h-9">TLS</TabsTrigger>
            <TabsTrigger value="alerts" className="min-h-9">Alert</TabsTrigger>
          </TabsList></div>
          <div className="settings-scroll min-h-0 overflow-y-auto px-5 sm:px-6 pb-5">
            <TabsContent forceMount data-panel="monitoring" value="monitoring" className="space-y-5 pt-3">
              <div className="settings-summary">
                <div>Domain monitoring aktif<strong>{schedStatus?.active_domains ?? "Belum tersedia"}</strong></div>
                <label htmlFor="config-interval">Interval monitoring default
                  <Choice id="config-interval" value={draft.scheduler_interval}
                    options={[
                      ...(!choices.some(item => item.seconds === draft.scheduler_interval) && draft.scheduler_interval != null
                        ? [[draft.scheduler_interval, draft.scheduler_interval + " detik"]] : []),
                      ...choices.map(item => [item.seconds, item.label])
                    ]}
                    onChange={value => {
                      const seconds = Number(value);
                      const option = choices.find(item => item.seconds === seconds);
                      setDraft(previous => ({ ...previous, scheduler_interval: seconds, scheduler_interval_label: option?.label || `${seconds}s` }));
                    }} />
                </label>
                <p>Batas pilot · 8 pemeriksaan aktif, maksimal 2 manual</p>
              </div>
              <p className="text-xs text-nw-text-secondary">Interval per domain tetap berlaku jika diatur.</p>
              <section aria-labelledby="bnpb-policy-heading" className="space-y-2">
                <h3 id="bnpb-policy-heading" className="text-sm font-semibold"><ShieldCheck />Izin monitoring BNPB</h3>
                <Checkbox name="bnpb-domains" title="Izinkan bnpb.go.id dan seluruh subdomainnya" checked={bnpbEnabled} onChange={setBnpb} />
                <p className={bnpbEnabled ? "settings-ok" : "settings-warning"}>{bnpbEnabled ? "Domain BNPB diizinkan, termasuk IP internal" : "Izin otomatis domain BNPB belum aktif"}</p>
                <p className="text-xs text-nw-text-secondary leading-relaxed">Cukup tambahkan domain melalui menu Domain. HTTP 80 dan HTTPS 443 diizinkan; alamat khusus tetap ditolak. Izin ini tidak mendaftarkan subdomain secara otomatis. Perubahan berlaku setelah disimpan.</p>
              </section>
              <details className="rounded-md border border-nw-border p-4"><summary className="cursor-pointer text-sm font-semibold">Pengaturan jaringan lanjutan</summary>
                <p id="network-help" className="mt-3 mb-3 text-xs text-nw-text-secondary leading-relaxed">Untuk target lain, batasi host, CIDR, port, dan scheme sesuai kebutuhan. Domain BNPB tidak memerlukan entri host/CIDR saat izin di atas aktif.</p>
                <label htmlFor="config-network" className="sr-only">Kebijakan jaringan target internal</label>
                <textarea id="config-network" rows={9} className={`${control} font-mono text-xs resize-y`} value={networkText} onChange={(event) => setNetworkText(event.target.value)} aria-describedby="network-help" spellCheck={false} />
              </details>
              <p className="text-xs text-nw-text-secondary">Security scan dan WebShield tersedia di navigasi. Jadwal dan file backup ada di Backup &amp; pemulihan.</p>
            </TabsContent>
            <TabsContent forceMount data-panel="tls" value="tls" className="space-y-5 pt-3">
              <h3><ShieldCheck />Masa berlaku sertifikat</h3>
              <p className="text-xs text-nw-text-secondary leading-relaxed">Sertifikat yang perlu perhatian masuk digest harian pukul 07.00 WIB. Gunakan batas kritis yang tidak melebihi batas peringatan.</p>
              <div className="grid gap-4 sm:grid-cols-2">
                <NumberField name="ssl_warn_days" title="Peringatan sebelum kedaluwarsa (hari)" value={draft.ssl_warn_days} onChange={set} max={10000} />
                <NumberField name="ssl_critical_days" title="Kritis sebelum kedaluwarsa (hari)" value={draft.ssl_critical_days} onChange={set} max={10000} />
              </div>
              <details className="rounded-md border border-nw-border p-4"><summary className="cursor-pointer text-sm font-semibold">Bobot penilaian TLS</summary>
                <p className="text-xs text-nw-text-secondary mt-3">Ambang grade harus berurutan: A ≥ B ≥ C.</p>
                <div className="grid gap-4 mt-4 sm:grid-cols-2 lg:grid-cols-3">{GRADE_FIELDS.map(([name, title]) => <NumberField key={name} name={name} title={title} value={draft[name]} onChange={set} />)}</div>
              </details>
            </TabsContent>
            <TabsContent forceMount data-panel="alerts" value="alerts" className="space-y-5 pt-3">
              <div className="settings-groups" data-noc-segments="" role="group" aria-label="Kategori alert">
                {Object.entries({telegram: "Telegram", credentials: "Kredensial & bot", offline: "Offline & flapping", latency: "Latensi"}).map(([key, label]) =>
                  <button type="button" key={key} aria-pressed={section === key} onClick={() => setSection(key)}>{label}</button>)}
              </div>
              <section hidden={section !== "telegram"} data-section="telegram" className="space-y-3" aria-labelledby="telegram-heading">
                <h3 id="telegram-heading" className="text-sm font-semibold"><Bell />Pengiriman Telegram</h3>
                <Checkbox name="telegram_alerts_enabled" title="Aktifkan pengiriman alert Telegram" checked={draft.telegram_alerts_enabled} onChange={set} />
                <Checkbox name="telegram_daily_summary_enabled" title="Jadwalkan ringkasan harian pukul 07.00 WIB" checked={draft.telegram_daily_summary_enabled} onChange={set} />
                <Checkbox name="telegram_weekly_summary_enabled" title="Jadwalkan ringkasan mingguan setiap Senin pukul 07.00 WIB" checked={draft.telegram_weekly_summary_enabled} onChange={set} />
                <Checkbox name="telegram_monthly_summary_enabled" title="Jadwalkan ringkasan bulanan setiap tanggal 1 pukul 07.00 WIB" checked={draft.telegram_monthly_summary_enabled} onChange={set} />
                <Checkbox name="telegram_monthly_sla_pdf_enabled" title="Kirim ringkasan SLA bulan sebelumnya sebagai PDF setiap tanggal 1 pukul 07.00 WIB" checked={draft.telegram_monthly_sla_pdf_enabled} onChange={set} />
                <label className="block text-sm" htmlFor="incident-link-origin">Alamat AppMon untuk tautan insiden</label>
                <Input id="incident-link-origin" className={inputFocus} type="url" placeholder="https://monitor.example"
                  value={draft.incident_link_base_url ?? ""} maxLength={255}
                  onChange={event => set("incident_link_base_url", event.target.value.trim())} />
                <small className="text-nw-text-secondary">Isi alamat dasar AppMon untuk mengaktifkan pengelompokan alert gangguan.</small>
                <button type="button" className="nw-btn-secondary gap-2" disabled={buttonDisabled || dirty || !draft.telegram_alerts_enabled || !configured("telegram_bot_token") || !configured("telegram_chat_id")} onClick={() => testTelegram()}><Send size={14} />Kirim pesan uji</button>
                {dirty && <p className="text-xs text-nw-text-secondary">Simpan perubahan terlebih dahulu untuk menguji konfigurasi terbaru.</p>}
                {(testMessage || job) && <div className="rounded-md bg-nw-surface-2 border border-nw-border p-3 space-y-2"><p role="status" className="text-xs text-nw-text">{testMessage}</p>{job?.job_id && <p className="text-xs text-nw-text-secondary break-all">Job: {job.job_id}</p>}{job?.job_id && !terminal(job) && !polling && <button type="button" className="nw-btn-secondary text-xs" onClick={() => testTelegram(job)}>Periksa status job</button>}</div>}
              </section>
              <section hidden={section !== "credentials"} data-section="credentials" className="space-y-3">
                <h3><KeyRound />Kredensial Telegram</h3>
                <p className="text-xs text-nw-text-secondary leading-relaxed">Secret hanya dapat diganti atau dihapus. Nilai tersimpan tidak pernah ditampilkan. Simpan perubahan sebelum mengirim pesan uji.</p>
                {SECRET_FIELDS.map(([key, title]) => <div key={key} className="rounded-md border border-nw-border p-3 space-y-3">
                  <div className="flex flex-wrap justify-between gap-2"><label htmlFor={`secret-action-${key}`} className="text-sm font-semibold">{title}</label><span className="text-xs text-nw-text-secondary">{configured(key) ? "Sudah dikonfigurasi" : "Belum dikonfigurasi"}</span></div>
                  <Choice id={`secret-action-${key}`} value={secrets[key].op}
                    options={[["none", "Jangan ubah nilai tersimpan"], ["set", "Ganti dengan nilai baru"], ["clear", "Hapus nilai tersimpan saat disimpan"]]}
                    onChange={op => setSecrets(previous => ({ ...previous, [key]: { op, value: "" } }))} />
                  {secrets[key].op === "set" && <div className="flex items-center gap-2"><label className="sr-only" htmlFor={`secret-value-${key}`}>Nilai baru {title}</label><Input className={inputFocus} id={`secret-value-${key}`} type={visible[key] ? "text" : "password"} value={secrets[key].value} autoComplete="new-password" spellCheck={false} required onChange={(event) => setSecrets((previous) => ({ ...previous, [key]: { ...previous[key], value: event.target.value } }))} /><button type="button" className="nw-btn-secondary min-h-10 px-3" aria-label={`${visible[key] ? "Sembunyikan" : "Tampilkan"} nilai baru ${title}`} aria-pressed={!!visible[key]} onClick={() => setVisible((previous) => ({ ...previous, [key]: !previous[key] }))}>{visible[key] ? <EyeOff size={16} /> : <Eye size={16} />}</button></div>}
                  {secrets[key].op === "clear" && <p className="text-xs text-[#fcd34d]">Nilai ini akan dihapus setelah Anda menyimpan konfigurasi.</p>}
                </div>)}
                <details className="rounded-md border border-nw-border p-4"><summary className="cursor-pointer text-sm font-semibold">Izin perintah bot Telegram</summary><p id="command-help" className="text-xs text-nw-text-secondary my-3">Daftarkan pasangan chat_id dan user_id serta role user atau admin. User dapat membaca status; admin dapat menjalankan check, pause, dan resume.</p><label htmlFor="config-command-allowlist" className="sr-only">Allowlist perintah Telegram</label><textarea id="config-command-allowlist" className={`${control} font-mono text-xs resize-y`} rows={5} value={commandText} onChange={(event) => setCommandText(event.target.value)} spellCheck={false} aria-describedby="command-help" /></details>
              </section>
              <section hidden={section !== "offline"} data-section="offline" className="space-y-4" aria-labelledby="availability-heading"><h3 id="availability-heading" className="text-sm font-semibold"><Activity />Offline dan flapping</h3><Checkbox name="flap_alert_enabled" title="Ringkas perubahan status berulang sebagai alert flapping" checked={draft.flap_alert_enabled} onChange={set} /><div className="grid gap-4 sm:grid-cols-2">{FLAP_FIELDS.map(([name, title, min, max]) => <NumberField key={name} name={name} title={title} min={min} max={max} value={draft[name]} onChange={set} />)}</div></section>
              <section hidden={section !== "latency"} data-section="latency" className="space-y-4" aria-labelledby="latency-heading"><h3 id="latency-heading" className="text-sm font-semibold"><Activity />Anomali latency</h3><label htmlFor="config-latency-method" className="flex flex-col gap-2 text-xs text-nw-text-secondary">Metode<Choice id="config-latency-method" value={draft.latency_anomaly_method} onChange={method => set("latency_anomaly_method", method)} options={[["mad", "MAD (median absolute deviation)"], ["multiplier", "Pengali median"]]} /></label><div className="grid gap-4 sm:grid-cols-2">{LATENCY_FIELDS.map(([name, title, min, max, step]) => <NumberField key={name} name={name} title={title} min={min} max={max} step={step} value={draft[name]} onChange={set} />)}</div></section>
            </TabsContent>
          </div>
        </Tabs>
        </fieldset>
        <footer className="border-t border-nw-border px-5 sm:px-6 py-4 shrink-0 space-y-3">
          {stale && !conflict && <p role="alert" className="text-sm text-[#fcd34d]">Versi konfigurasi terbaru sudah tersedia. Perubahan Anda dipertahankan; muat versi terbaru sebelum menyimpan.</p>}
          {message && <p role={message.type === "error" ? "alert" : "status"} className={`text-sm leading-relaxed ${message.type === "error" ? "text-[#fca5a5]" : "text-[#6ee7b7]"}`}>{message.text}</p>}
          <div className="flex flex-wrap items-center justify-between gap-3"><span className="text-xs text-nw-text-secondary">Revisi {baseline.revision}{dirty ? " · Perubahan belum disimpan" : " · Tersimpan"}</span><div className="flex flex-wrap gap-2"><button type="button" className="nw-btn-secondary gap-2" onClick={reload} disabled={buttonDisabled}><RefreshCw size={14} />{stale || dirty ? "Muat terbaru, buang perubahan" : "Muat terbaru"}</button><button type="submit" className="nw-btn-primary gap-2" aria-busy={saving} disabled={buttonDisabled || !dirty || stale}>{saving ? <RefreshCw size={14} className="animate-spin" /> : <Save size={14} />}{saving ? "Menyimpan..." : "Simpan"}</button></div></div>
        </footer>
      </form>}
      </div>
    </DialogContent>
  </Dialog>;
}
