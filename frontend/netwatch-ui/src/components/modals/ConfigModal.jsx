import { useState } from "react";
import {
  Settings, Clock, Award, Shield, Send, Gauge,
  Database, Save, Eye, EyeOff, RotateCcw, Trash2, Upload, Plus,
  AlertCircle, Cpu, RefreshCw, Zap,
} from "lucide-react";
import {
  Dialog, DialogContent, DialogHeader, DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { ScrollArea } from "@/components/ui/scroll-area";
import { cn } from "@/lib/utils";

import { T } from "../../lib/i18n";
import { fmtShort } from "../../lib/helpers";
import { api } from "../../lib/api";
import { Pill } from "../ui/Pill";
import { Spinner } from "../ui/Spinner";

/* ── Reusable compact primitives ──────────────────────────────────────────── */

// Section intro banner with tinted tone
function Banner({ icon, title, desc, tone = "#3C50E0" }) {
  const Icon = icon;
  return (
    <div
      className="flex items-start gap-3 p-4 rounded-md border mb-5"
      style={{ background: `${tone}12`, borderColor: `${tone}30` }}
    >
      <Icon size={17} style={{ color: tone }} className="mt-0.5 shrink-0" />
      <div className="min-w-0">
        <h4 className="text-[13px] font-bold text-[#DEE4EE] leading-tight">{title}</h4>
        <p className="text-[11px] text-[#8A99AF] leading-relaxed mt-1">{desc}</p>
      </div>
    </div>
  );
}

// Compact label/desc + control row
function Row({ title, desc, children }) {
  return (
    <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-2 sm:gap-4 py-3.5">
      <div className="min-w-0">
        <p className="text-[12.5px] font-semibold text-[#DEE4EE] leading-tight">{title}</p>
        {desc && <p className="text-[10px] text-[#8A99AF] mt-1 leading-relaxed max-w-none sm:max-w-[280px]">{desc}</p>}
      </div>
      <div className="shrink-0 sm:mt-0 mt-2">{children}</div>
    </div>
  );
}

// Number field with optional unit suffix
function NumField({ value, onChange, min, max, step, suffix, fallback = 0, w = "w-[88px]" }) {
  return (
    <div className="flex items-center gap-2">
      <Input
        type="number"
        className={cn(
          w,
          "text-center h-9 text-[13px] font-bold text-[#DEE4EE] bg-[#1C2434] border border-[#2E3A47] rounded-md outline-none focus:border-[#3C50E0] focus:ring-1 focus:ring-[#3C50E0]/30 transition-all tabular-nums"
        )}
        value={value ?? fallback}
        onChange={(e) => onChange(Number(e.target.value))}
        min={min} max={max} step={step}
      />
      {suffix && (
        <span className="text-[10px] font-bold text-[#8A99AF] uppercase tracking-widest w-9">{suffix}</span>
      )}
    </div>
  );
}

// Reusable on/off switch (mirrors the Telegram tab toggle)
function Toggle({ checked, onChange, label = "" }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={!!checked}
      onClick={() => onChange(!checked)}
      className={cn(
        "relative inline-flex h-7 w-[52px] shrink-0 cursor-pointer items-center rounded-full border-2 border-transparent transition-all duration-300 ease-in-out focus:outline-none",
        checked ? "bg-[#3C50E0]" : "bg-[#1C2434] border-[#2E3A47]"
      )}
    >
      <span className="sr-only">{label}</span>
      <span
        aria-hidden="true"
        className={cn(
          "pointer-events-none inline-block h-6 w-6 transform rounded-full bg-white shadow-sm ring-0 transition-all",
          checked ? "translate-x-[24px]" : "translate-x-0"
        )}
      />
    </button>
  );
}

/* ── Modal ─────────────────────────────────────────────────────────────────── */

export function ConfigModal({ onClose, config, schedStatus, onSave, intervalOptions, lang }) {
  const t = T[lang];
  const [cfg, setCfg] = useState({ ...config });
  const [testMsg, setTestMsg] = useState(null);
  const [testLoading, setTestLoading] = useState(false);
  const [backups, setBackups] = useState(null);
  const [backupMsg, setBackupMsg] = useState(null);
  const [autoStatus, setAutoStatus] = useState(null);
  const [uploadLoading, setUploadLoading] = useState(false);
  const [pwVis, setPwVis] = useState(false);

  const set = (k, v) => setCfg((p) => ({ ...p, [k]: v }));
  const active = cfg.scheduler_interval_label || "5m";

  // Live concurrency preview: clamp(domains // divisor, min, max)
  const domainsCount = schedStatus?.domains_count ?? 0;
  const cMin = Math.max(1, cfg.scheduler_min_concurrent ?? 5);
  const cMax = Math.max(cMin, cfg.scheduler_max_concurrent ?? 50);
  const cDiv = Math.max(1, cfg.scheduler_concurrency_divisor ?? 3);
  const effectiveWorkers = Math.min(cMax, Math.max(cMin, Math.floor(domainsCount / cDiv)));

  const loadBkp = () => {
    api.listBackups()
      .then((d) => setBackups(d.backups ?? d ?? []))
      .catch(() => setBackups([]));
    api.backupStatus()
      .then((s) => setAutoStatus(s))
      .catch(() => setAutoStatus(null));
  };

  const testTg = async () => {
    setTestLoading(true);
    setTestMsg(null);
    try {
      const r = await api.testTelegram({
        telegram_bot_token: cfg.telegram_bot_token,
        telegram_chat_id: cfg.telegram_chat_id,
      });
      setTestMsg({ type: r.success ? "success" : "error", text: r.success ? (t.testSuccess || "Message Sent!") : (t.testFail || "Failed to send") });
    } catch (err) {
      setTestMsg({ type: "error", text: err.message || t.testFail || "Failed to connect" });
    }
    setTestLoading(false);
  };

  const doBkp = async () => {
    setBackupMsg(null);
    try {
      await api.createBackup();
      setBackupMsg(t.backupCreated);
      setBackups(null);
      setTimeout(loadBkp, 1500);
    } catch {
      setBackupMsg("Failed.");
    }
  };

  const doUpload = async (e) => {
    const file = e.target.files?.[0];
    if (!file) return;
    setUploadLoading(true);
    setBackupMsg(null);
    try {
      const formData = new FormData();
      formData.append("file", file);
      await api.uploadBackup(formData);
      setBackupMsg(`Uploaded: ${file.name}`);
      setBackups(null);
      setTimeout(loadBkp, 500);
    } catch {
      setBackupMsg("Upload failed.");
    } finally {
      setUploadLoading(false);
      e.target.value = "";
    }
  };

  const navItems = [
    { id: "jadwal",   icon: Clock,    lbl: t.scheduleTab },
    { id: "scoring",  icon: Award,    lbl: t.scoringTab },
    { id: "alert",    icon: Shield,   lbl: t.alertTab },
    { id: "telegram", icon: Send,     lbl: t.telegramTab },
    { id: "security", icon: Settings, lbl: "Port Scan" },
    { id: "backup",   icon: Database, lbl: t.backupTab },
  ];

  return (
    <Dialog open onOpenChange={onClose}>
      <DialogContent
        className="flex flex-col p-0 overflow-hidden bg-[#24303F] border border-[#2E3A47] rounded-none sm:rounded-lg shadow-2xl text-[#DEE4EE] w-full h-full sm:w-[90vw] sm:max-w-[900px] sm:h-[82vh]"
      >
        {/* Header */}
        <DialogHeader className="px-6 py-4 border-b border-[#2E3A47] bg-gradient-to-r from-[#1C2434] to-[#24303F] flex flex-row items-center justify-between shrink-0">
          <div className="flex items-center gap-4">
            <div className="w-10 h-10 rounded-md bg-[#3C50E0]/15 border border-[#3C50E0]/30 flex items-center justify-center">
              <Settings size={20} className="text-[#3C50E0]" />
            </div>
            <div>
              <DialogTitle className="text-base font-bold text-[#DEE4EE] tracking-tight uppercase leading-none">
                {t.configTitle}
              </DialogTitle>
              <div className="flex items-center gap-2 mt-1.5">
                <p className="text-[9px] font-bold text-[#8A99AF] uppercase tracking-[0.35em]">Infrastructure Registry Engine</p>
                <div className="w-1.5 h-1.5 rounded-full bg-[#3C50E0]/60 animate-pulse" />
              </div>
            </div>
          </div>
        </DialogHeader>

        <Tabs defaultValue="jadwal" className="flex-1 flex flex-col overflow-hidden min-h-0">
          <div className="flex-1 flex flex-col md:flex-row overflow-hidden min-h-0 bg-[#24303F]">
            {/* Sidebar */}
            <div className="w-full md:w-48 flex-shrink-0 border-b md:border-b-0 md:border-r border-[#2E3A47] bg-[#1C2434] overflow-y-auto">
              <TabsList className="bg-transparent h-auto p-3 flex flex-row md:flex-col items-start gap-1 w-full border-none overflow-x-auto md:overflow-x-visible custom-scrollbar">
                {navItems.map((item) => {
                  const Icon = item.icon;
                  return (
                    <TabsTrigger
                      key={item.id}
                      value={item.id}
                      className="relative w-auto md:w-full justify-start items-center gap-3 text-[11px] h-10 px-3.5 rounded-md font-bold uppercase tracking-wider border border-transparent data-[state=active]:bg-[#24303F] data-[state=active]:text-white data-[state=active]:border-[#2E3A47] data-[state=active]:before:absolute data-[state=active]:before:left-0 data-[state=active]:before:top-1/2 data-[state=active]:before:-translate-y-1/2 data-[state=active]:before:h-5 data-[state=active]:before:w-0.5 data-[state=active]:before:bg-[#3C50E0] data-[state=active]:before:rounded-full transition-all text-[#8A99AF] hover:text-[#DEE4EE] group whitespace-nowrap"
                    >
                      <Icon size={15} className="opacity-70 group-data-[state=active]:opacity-100 group-data-[state=active]:text-[#3C50E0]" />
                      {item.lbl}
                    </TabsTrigger>
                  );
                })}
              </TabsList>
            </div>

            {/* Content */}
            <div className="flex-1 overflow-hidden min-h-0 min-w-0 bg-[#24303F]">
              <ScrollArea className="h-full px-8 py-5 custom-scrollbar">

                {/* ── Schedule & Performance ── */}
                <TabsContent value="jadwal" className="mt-0 mb-6 space-y-6 animate-in fade-in slide-in-from-right-2">
                  {schedStatus && (
                    <div className="rounded-md p-5 bg-[#1C2434] border border-[#2E3A47] relative overflow-hidden group">
                      <div className="absolute -right-3 -top-3 p-4 opacity-[0.03] pointer-events-none group-hover:scale-110 transition-transform duration-700">
                        <Clock size={100} />
                      </div>
                      <div className="flex items-center justify-between mb-5">
                        <div className="flex items-center gap-3">
                          <div className="w-9 h-9 bg-[#24303F] border border-[#2E3A47] rounded-md flex items-center justify-center">
                            <Cpu size={16} className="text-[#DEE4EE]" />
                          </div>
                          <div>
                            <h4 className="text-[13px] font-bold text-[#DEE4EE] tracking-wide leading-none">{t.schedulerStatus}</h4>
                            <p className="text-[11px] text-[#8A99AF] mt-1">Automated diagnostic routines</p>
                          </div>
                        </div>
                        <Pill v={schedStatus.scanning ? "neutral" : schedStatus.running ? "green" : "red"} className="text-[10px] py-1 px-3 tracking-widest font-bold">
                          {schedStatus.scanning ? (t.scanningLabel || "Scanning…") : schedStatus.running ? t.statusActive : t.statusInactive}
                        </Pill>
                      </div>
                      <div className="grid grid-cols-1 xs:grid-cols-2 md:grid-cols-3 gap-y-4 xs:gap-y-5 gap-x-6">
                        {[
                          { lbl: t.interval, val: schedStatus.interval_label, col: "text-[#3C50E0]" },
                          { lbl: t.domainsCount, val: schedStatus.domains_count, col: "text-[#DEE4EE]" },
                          { lbl: "Audit Sequence", val: schedStatus.checks_total ?? 0, col: "text-[#DEE4EE]" },
                          { lbl: t.last, val: fmtShort(schedStatus.last_run), col: "text-[#8A99AF]" },
                          { lbl: t.next, val: schedStatus.scanning ? (t.scanningLabel || "Scanning…") : fmtShort(schedStatus.next_run), col: "text-emerald-500" },
                        ].map((d) => (
                          <div key={d.lbl}>
                            <p className="text-[9px] font-semibold text-[#8A99AF] uppercase tracking-wider mb-1">{d.lbl}</p>
                            <p className={cn("text-[12px] font-bold uppercase tracking-wider tabular-nums", d.col)}>{d.val || "—"}</p>
                          </div>
                        ))}
                      </div>
                    </div>
                  )}

                  {/* Interval picker */}
                  <div>
                    <Label className="text-[11px] font-bold text-[#DEE4EE] uppercase tracking-widest mb-3 block">{t.autoScanInterval}</Label>
                    <div className="grid grid-cols-2 xs:grid-cols-3 sm:grid-cols-5 gap-2">
                      {(intervalOptions || []).map((opt) => (
                        <button
                          key={opt.label}
                          onClick={() => setCfg((p) => ({ ...p, scheduler_interval: opt.seconds, scheduler_interval_label: opt.label }))}
                          className={cn(
                            "py-2.5 rounded-md text-[11px] font-bold tracking-widest transition-all border",
                            active === opt.label
                              ? "bg-[#3C50E0] border-[#3C50E0] text-white shadow-lg shadow-[#3C50E0]/20"
                              : "bg-[#1C2434] border-[#2E3A47] text-[#8A99AF] hover:text-[#DEE4EE] hover:border-[#344054]"
                          )}
                        >
                          {opt.label.toUpperCase()}
                        </button>
                      ))}
                    </div>
                  </div>

                  {/* Request timeout */}
                  <div className="border-t border-[#2E3A47] pt-2">
                    <Row title={t.requestTimeout} desc={t.timeoutDesc}>
                      <NumField value={cfg.timeout} fallback={10} min={3} max={60} suffix="Secs" onChange={(v) => set("timeout", v)} />
                    </Row>
                  </div>

                  {/* ── Concurrency & Throughput ── */}
                  <div className="border-t border-[#2E3A47] pt-5">
                    <Banner
                      icon={Gauge}
                      tone="#10b981"
                      title="Concurrency & Throughput"
                      desc="Atur jumlah worker paralel saat scan. Naikkan saat server di-upgrade untuk throughput lebih tinggi — tanpa menyentuh kode."
                    />

                    {/* Live preview */}
                    <div className="flex items-center gap-3 p-4 rounded-md bg-[#10b981]/10 border border-[#10b981]/25 mb-4">
                      <Zap size={18} className="text-[#10b981] shrink-0" />
                      <div className="min-w-0 flex-1">
                        <p className="text-[10px] font-bold text-[#8A99AF] uppercase tracking-wider">Estimasi worker aktif sekarang</p>
                        <p className="text-[12px] text-[#DEE4EE] mt-0.5">
                          <span className="font-bold text-[#10b981] tabular-nums">{effectiveWorkers}</span> worker
                          <span className="text-[#8A99AF]"> untuk {domainsCount} domain </span>
                          <span className="text-[#8A99AF] font-mono">· clamp({domainsCount}÷{cDiv}, {cMin}, {cMax})</span>
                        </p>
                      </div>
                    </div>

                    <div className="divide-y divide-[#2E3A47]">
                      <Row
                        title="Scheduler Max Concurrent"
                        desc="Batas atas worker paralel scheduler. Sesuaikan dengan CPU & bandwidth server."
                      >
                        <NumField value={cfg.scheduler_max_concurrent} fallback={50} min={1} max={500} suffix="wkr" onChange={(v) => set("scheduler_max_concurrent", v)} />
                      </Row>
                      <Row
                        title="Scheduler Min Concurrent"
                        desc="Batas bawah worker, dipakai saat jumlah domain sedikit."
                      >
                        <NumField value={cfg.scheduler_min_concurrent} fallback={5} min={1} max={100} suffix="wkr" onChange={(v) => set("scheduler_min_concurrent", v)} />
                      </Row>
                      <Row
                        title="Concurrency Divisor"
                        desc="Worker ≈ jumlah domain ÷ divisor. Makin kecil divisor, makin banyak worker."
                      >
                        <NumField value={cfg.scheduler_concurrency_divisor} fallback={3} min={1} max={50} suffix="div" onChange={(v) => set("scheduler_concurrency_divisor", v)} />
                      </Row>
                      <Row
                        title="Bulk Check Max Concurrent"
                        desc="Batas worker untuk pemeriksaan manual /check/bulk dari dashboard."
                      >
                        <NumField value={cfg.bulk_max_concurrent} fallback={20} min={1} max={200} suffix="wkr" onChange={(v) => set("bulk_max_concurrent", v)} />
                      </Row>
                      <Row
                        title="History Retention (Days)"
                        desc="Lama penyimpanan data mentah check_history. Set 0 untuk mematikan pembersihan app-level (mis. jika TimescaleDB sudah menangani retensi via drop_chunks)."
                      >
                        <NumField value={cfg.history_retention_days} fallback={30} min={0} max={3650} suffix="Days" onChange={(v) => set("history_retention_days", v)} />
                      </Row>
                    </div>
                  </div>
                </TabsContent>

                {/* ── Risk Scoring Engine ── */}
                <TabsContent value="scoring" className="mt-0 mb-6 animate-in fade-in slide-in-from-right-2">
                  <Banner icon={Award} title="Scoring Algorithm Tuning" desc={t.scoringDesc} />
                  <div className="divide-y divide-[#2E3A47]">
                    {[
                      ["TLS 1.3 Audit Weight",        "grade_tls13_score"],
                      ["TLS 1.2 Audit Weight",        "grade_tls12_score"],
                      ["Cryptographic Shield Weight", "grade_aes256_score"],
                      ["Legacy Cipher Weight",        "grade_aes128_score"],
                      ["Long-Lived Cert Weight",      "grade_days60_score"],
                      ["Critical Expiry Weight",      "grade_days14_score"],
                    ].map(([lbl, key]) => (
                      <Row key={key} title={lbl}>
                        <NumField value={cfg[key]} min={0} max={100} w="w-20" suffix="pts" onChange={(v) => set(key, v)} />
                      </Row>
                    ))}
                  </div>
                  <div className="mt-5 pt-5 border-t border-[#2E3A47]">
                    <span className="text-[11px] font-bold text-[#DEE4EE] uppercase tracking-widest block mb-2">Grade Thresholds</span>
                    <div className="divide-y divide-[#2E3A47]">
                      {[
                        ["Grade A Minimum", "grade_a_threshold"],
                        ["Grade B Minimum", "grade_b_threshold"],
                        ["Grade C Minimum", "grade_c_threshold"],
                      ].map(([lbl, key]) => (
                        <Row key={key} title={lbl}>
                          <NumField value={cfg[key]} min={0} max={100} w="w-20" suffix="pts" onChange={(v) => set(key, v)} />
                        </Row>
                      ))}
                    </div>
                  </div>
                </TabsContent>

                {/* ── Alert Thresholds ── */}
                <TabsContent value="alert" className="mt-0 mb-6 animate-in fade-in slide-in-from-right-2">
                  <Banner
                    icon={Shield}
                    tone="#f59e0b"
                    title={t.alertTab || "Alert Guidelines"}
                    desc="Configure thresholds for automated SSL and latency alerts across your infrastructure."
                  />
                  <div className="divide-y divide-[#2E3A47]">
                    <Row title="SSL Warning Days" desc="Flag warnings if days remaining drop below this.">
                      <NumField value={cfg.ssl_warn_days} fallback={30} suffix={lang === "ID" ? "Hari" : "Days"} onChange={(v) => set("ssl_warn_days", v)} />
                    </Row>
                    <Row title="SSL Critical Days" desc="Flag critical alerts if expiry is imminent.">
                      <NumField value={cfg.ssl_critical_days} fallback={7} suffix={lang === "ID" ? "Hari" : "Days"} onChange={(v) => set("ssl_critical_days", v)} />
                    </Row>
                    <Row title="Latency Spike Multiplier" desc="Used in Multiplier mode, and as fallback when a domain's baseline is perfectly flat. Alert if ping > baseline × multiplier.">
                      <NumField value={cfg.latency_spike_multiplier} fallback={3.0} step="0.1" suffix="x" onChange={(v) => set("latency_spike_multiplier", v)} />
                    </Row>
                    <Row title="Latency Baseline Window" desc="Number of recent pings used to calculate the baseline (median & MAD).">
                      <NumField value={cfg.latency_baseline_window} fallback={10} suffix="ping" onChange={(v) => set("latency_baseline_window", v)} />
                    </Row>
                    <Row title="Anomaly Detection Method" desc="MAD = robust z-score, adaptive per-domain (recommended). Multiplier = legacy fixed threshold.">
                      <div className="flex gap-1.5 p-1 rounded-md bg-[#1C2434] border border-[#2E3A47]">
                        {["mad", "multiplier"].map((m) => (
                          <button
                            key={m}
                            type="button"
                            onClick={() => set("latency_anomaly_method", m)}
                            className={cn(
                              "px-3 py-1.5 text-[11px] font-bold rounded uppercase tracking-wide transition-all",
                              (cfg.latency_anomaly_method ?? "mad") === m ? "bg-[#3C50E0] text-white" : "text-[#8A99AF] hover:text-[#DEE4EE]"
                            )}
                          >
                            {m}
                          </button>
                        ))}
                      </div>
                    </Row>
                    <Row title="MAD Threshold (k)" desc="Robust z-score threshold for MAD mode. Higher = less sensitive. Default 3.5 (Three-Sigma Rule)">
                      <NumField value={cfg.latency_mad_k} fallback={3.5} step="0.1" min={0.1} suffix="k" onChange={(v) => set("latency_mad_k", v)} />
                    </Row>
                    <Row title="Latency Floor" desc="Latency below this is never flagged as an anomaly — suppresses noise on fast, stable domains.">
                      <NumField value={cfg.latency_min_floor_ms} fallback={150} min={0} suffix="ms" onChange={(v) => set("latency_min_floor_ms", v)} />
                    </Row>

                    <Row title="Offline Failure Threshold" desc="Jumlah kegagalan berturut sebelum alert offline (redam false-positive transien).">
                      <NumField value={cfg.alert_failure_threshold} fallback={2} min={1} suffix="fail" onChange={(v) => set("alert_failure_threshold", v)} />
                    </Row>
                    <Row title="Anomaly Consecutive" desc="Jumlah check anomali berturut sebelum alert latency dikirim.">
                      <NumField value={cfg.latency_anomaly_consecutive} fallback={2} min={1} suffix="ping" onChange={(v) => set("latency_anomaly_consecutive", v)} />
                    </Row>
                    <Row title="Latency Alert Severity" desc="Severity alert anomali latency (default info — lebih rendah dari down).">
                      <div className="flex gap-1.5 p-1 rounded-md bg-[#1C2434] border border-[#2E3A47]">
                        {["info", "high", "critical"].map((m) => (
                          <button
                            key={m}
                            type="button"
                            onClick={() => set("latency_anomaly_severity", m)}
                            className={cn(
                              "px-2.5 py-1.5 text-[11px] font-bold rounded uppercase tracking-wide transition-all",
                              (cfg.latency_anomaly_severity ?? "info") === m ? "bg-[#3C50E0] text-white" : "text-[#8A99AF] hover:text-[#DEE4EE]"
                            )}
                          >
                            {m}
                          </button>
                        ))}
                      </div>
                    </Row>
                    <Row title="Recovery Grace" desc="Menit setelah domain pulih: anomali latency disenyapkan (hindari false-spike cold-start).">
                      <NumField value={cfg.latency_recovery_grace_mins} fallback={5} min={0} suffix="min" onChange={(v) => set("latency_recovery_grace_mins", v)} />
                    </Row>
                    <Row title="Flap Threshold" desc="Jumlah perubahan status dalam window untuk declare FLAPPING.">
                      <NumField value={cfg.flap_threshold} fallback={4} min={2} suffix="flap" onChange={(v) => set("flap_threshold", v)} />
                    </Row>
                    <Row title="Flap Window" desc="Panjang window deteksi flapping.">
                      <NumField value={cfg.flap_window_mins} fallback={15} min={1} suffix="min" onChange={(v) => set("flap_window_mins", v)} />
                    </Row>
                    <Row title="Flap Cooldown" desc="Jeda antar alert FLAPPING.">
                      <NumField value={cfg.flap_cooldown_mins} fallback={30} min={1} suffix="min" onChange={(v) => set("flap_cooldown_mins", v)} />
                    </Row>
                    <Row title="Kirim Alert Flapping" desc="OFF (default): tak kirim pesan FLAPPING ke Telegram; alert offline/pulih tetap terkirim walau domain bouncing. ON: kirim 1 alert FLAPPING + redam offline/pulih individual.">
                      <Toggle checked={cfg.flap_alert_enabled ?? false} onChange={(v) => set("flap_alert_enabled", v)} label="Flap alert" />
                    </Row>
                    <Row title="Maintenance Window Until" desc="Global mute: senyapkan SEMUA alert sampai waktu ini. Kosongkan untuk nonaktif.">
                      <input
                        type="datetime-local"
                        className="h-9 text-[12px] text-[#DEE4EE] bg-[#1C2434] border border-[#2E3A47] rounded-md px-2 outline-none focus:border-[#3C50E0] focus:ring-1 focus:ring-[#3C50E0]/30 transition-all"
                        value={cfg.alerts_maintenance_until ? String(cfg.alerts_maintenance_until).slice(0, 16) : ""}
                        onChange={(e) => set("alerts_maintenance_until", e.target.value)}
                      />
                    </Row>
                  </div>
                </TabsContent>

                {/* ── Port Scan Registry ── */}
                <TabsContent value="security" className="mt-0 mb-6 space-y-6 animate-in fade-in slide-in-from-right-2">
                  <div className="flex items-center justify-between">
                    <div>
                      <h4 className="text-[13px] font-bold text-[#DEE4EE]">Orchestrator Severity</h4>
                      <p className="text-[11px] text-[#8A99AF] mt-1 max-w-sm">Global scanning intensity and policy enforcement level.</p>
                    </div>
                    <div className="flex gap-1.5 p-1 rounded-md bg-[#1C2434] border border-[#2E3A47]">
                      {["normal", "high"].map((m) => (
                        <button
                          key={m}
                          type="button"
                          onClick={() => set("security_scan_severity", m)}
                          className={cn(
                            "px-4 py-1.5 text-[11px] font-bold rounded uppercase tracking-wide transition-all",
                            cfg.security_scan_severity === m ? "bg-[#3C50E0] text-white" : "text-[#8A99AF] hover:text-[#DEE4EE]"
                          )}
                        >
                          {m}
                        </button>
                      ))}
                    </div>
                  </div>

                  <div className="flex items-center justify-between border-t border-[#2E3A47] pt-5">
                    <div>
                      <h4 className="text-[12.5px] font-bold text-[#DEE4EE]">Audited Ports Registry</h4>
                      <p className="text-[11px] text-[#8A99AF] mt-1">Specific service vectors for automated penetration tests</p>
                    </div>
                    <button
                      onClick={() => {
                        const newList = [...(cfg.security_scan_ports || [])];
                        newList.push({ port: 0, name: "NEW SERVICE", severity: "high" });
                        set("security_scan_ports", newList);
                      }}
                      className="px-4 py-2 rounded-md bg-transparent border border-[#2E3A47] text-[11px] font-bold text-[#3C50E0] hover:bg-white/5 transition-colors"
                    >
                      <Plus size={14} className="inline mr-1" /> Add Port
                    </button>
                  </div>

                  <div className="space-y-2 max-h-[340px] pr-1 custom-scrollbar overflow-y-auto">
                    {(Array.isArray(cfg.security_scan_ports) ? cfg.security_scan_ports : []).map((p, idx) => {
                      const portValue = typeof p === "object" ? p.port : p;
                      const nameValue = typeof p === "object" ? p.name : `Port ${p}`;
                      const severityValue = typeof p === "object" ? p.severity : "high";
                      return (
                        <div key={idx} className="flex items-center gap-2 p-2.5 rounded-md bg-[#1C2434] border border-[#2E3A47] transition-colors">
                          <Input
                            type="number"
                            className="w-20 h-9 text-[13px] text-[#DEE4EE] font-mono font-bold bg-[#1C2434] border-0 border-r border-[#2E3A47] rounded-none outline-none focus:border-[#3C50E0]"
                            value={portValue}
                            onChange={(e) => {
                              const newList = [...cfg.security_scan_ports];
                              const current = typeof newList[idx] === "object" ? newList[idx] : { port: newList[idx], name: `Port ${newList[idx]}`, severity: "high" };
                              newList[idx] = { ...current, port: parseInt(e.target.value) || 0 };
                              set("security_scan_ports", newList);
                            }}
                            placeholder="PORT"
                          />
                          <Input
                            className="flex-1 h-9 text-[12px] font-semibold text-[#DEE4EE] bg-transparent border-none focus:ring-0 outline-none uppercase tracking-wide px-2"
                            value={nameValue}
                            onChange={(e) => {
                              const newList = [...cfg.security_scan_ports];
                              const current = typeof newList[idx] === "object" ? newList[idx] : { port: newList[idx], name: `Port ${newList[idx]}`, severity: "high" };
                              newList[idx] = { ...current, name: e.target.value.toUpperCase() };
                              set("security_scan_ports", newList);
                            }}
                            placeholder="SERVICE NAME"
                          />
                          <select
                            className="h-9 text-[11px] font-bold rounded px-2.5 bg-[#24303F] border border-[#2E3A47] text-[#DEE4EE] hover:bg-[#344054] transition-colors outline-none cursor-pointer tracking-wider"
                            value={severityValue}
                            onChange={(e) => {
                              const newList = [...cfg.security_scan_ports];
                              const current = typeof newList[idx] === "object" ? newList[idx] : { port: newList[idx], name: `Port ${newList[idx]}`, severity: "high" };
                              newList[idx] = { ...current, severity: e.target.value };
                              set("security_scan_ports", newList);
                            }}
                          >
                            <option value="high">HIGH</option>
                            <option value="low">LOW</option>
                          </select>
                          <button
                            onClick={() => set("security_scan_ports", cfg.security_scan_ports.filter((_, i) => i !== idx))}
                            className="w-9 h-9 flex items-center justify-center text-[#8A99AF] hover:text-red-500 hover:bg-red-500/10 transition-all rounded-md"
                          >
                            <Trash2 size={15} />
                          </button>
                        </div>
                      );
                    })}
                  </div>
                </TabsContent>

                {/* ── Telegram Integration ── */}
                <TabsContent value="telegram" className="mt-0 mb-6 space-y-6 animate-in fade-in slide-in-from-right-2">
                  <div className="flex items-center justify-between pb-5 border-b border-[#2E3A47]">
                    <div>
                      <h4 className="text-[13px] font-bold text-[#DEE4EE]">{t.alertsEnabled}</h4>
                      <p className="text-[11px] text-[#8A99AF] mt-1 max-w-sm">{t.tgEnabledDesc}</p>
                    </div>
                    <button
                      type="button"
                      role="switch"
                      aria-checked={cfg.telegram_alerts_enabled}
                      onClick={() => set("telegram_alerts_enabled", !cfg.telegram_alerts_enabled)}
                      className={cn(
                        "relative inline-flex h-7 w-[52px] shrink-0 cursor-pointer items-center rounded-full border-2 border-transparent transition-all duration-300 ease-in-out focus:outline-none",
                        cfg.telegram_alerts_enabled ? "bg-[#3C50E0]" : "bg-[#1C2434] border-[#2E3A47]"
                      )}
                    >
                      <span className="sr-only">Enable Telegram Alerts</span>
                      <span
                        aria-hidden="true"
                        className={cn(
                          "pointer-events-none inline-block h-6 w-6 transform rounded-full bg-white shadow-sm ring-0 transition-all",
                          cfg.telegram_alerts_enabled ? "translate-x-[24px]" : "translate-x-0"
                        )}
                      />
                    </button>
                  </div>

                  <div className="space-y-2">
                    <Label className="text-[12px] font-semibold text-[#DEE4EE] ml-0.5">{t.botToken}</Label>
                    <div className="relative group">
                      <Input
                        type={pwVis ? "text" : "password"}
                        className="w-full h-11 bg-[#1C2434] border border-[#2E3A47] rounded-md px-4 text-[13px] text-[#DEE4EE] focus:border-[#3C50E0] focus:ring-1 focus:ring-[#3C50E0]/30 transition-all font-mono outline-none"
                        value={cfg.telegram_bot_token || ""}
                        onChange={(e) => set("telegram_bot_token", e.target.value)}
                        placeholder="ACCESS TOKEN MANIFEST"
                      />
                      <button
                        onClick={() => setPwVis((p) => !p)}
                        className="absolute right-4 top-1/2 -translate-y-1/2 text-[#8A99AF] hover:text-[#DEE4EE] transition-colors"
                      >
                        {pwVis ? <EyeOff size={16} /> : <Eye size={16} />}
                      </button>
                    </div>
                    <p className="text-[10px] font-medium text-[#8A99AF] ml-0.5 leading-relaxed">Obtain your secret token via @BotFather in Telegram. Example: `123456:ABC-DEF1234ghIkl-zyx5`</p>
                  </div>

                  <div className="grid grid-cols-1 md:grid-cols-2 gap-5">
                    <div className="space-y-2">
                      <Label className="text-[12px] font-semibold text-[#DEE4EE] ml-0.5">{t.chatId}</Label>
                      <Input
                        className="w-full h-11 bg-[#1C2434] border border-[#2E3A47] rounded-md px-4 text-[13px] text-[#DEE4EE] focus:border-[#3C50E0] focus:ring-1 focus:ring-[#3C50E0]/30 transition-all font-mono outline-none"
                        value={cfg.telegram_chat_id || ""}
                        onChange={(e) => set("telegram_chat_id", e.target.value)}
                        placeholder="-100123456789"
                      />
                      <p className="text-[10px] font-medium text-[#8A99AF] ml-0.5 leading-relaxed">The destination user or group chat ID. Note: Group IDs usually start with `-100`.</p>
                    </div>
                    <div className="space-y-2">
                      <Label className="text-[12px] font-semibold text-[#DEE4EE] ml-0.5">Cooldown Timer</Label>
                      <div className="relative">
                        <Input
                          type="number"
                          className="w-full h-11 bg-[#1C2434] border border-[#2E3A47] rounded-md px-4 text-[13px] text-[#DEE4EE] focus:border-[#3C50E0] focus:ring-1 focus:ring-[#3C50E0]/30 transition-all outline-none tabular-nums"
                          value={cfg.telegram_alert_cooldown || 300}
                          onChange={(e) => set("telegram_alert_cooldown", Number(e.target.value))}
                          min={30}
                        />
                        <span className="absolute right-4 top-1/2 -translate-y-1/2 text-[11px] font-bold text-[#8A99AF] uppercase">Secs</span>
                      </div>
                      <p className="text-[10px] font-medium text-[#8A99AF] ml-0.5 leading-relaxed">Prevent alert spam by setting a silence duration between repetitive triggers.</p>
                    </div>
                  </div>

                  <div className="grid grid-cols-1 md:grid-cols-2 gap-5">
                    <div className="space-y-2">
                      <Label className="text-[12px] font-semibold text-[#DEE4EE] ml-0.5">Digest Threshold</Label>
                      <div className="relative">
                        <Input
                          type="number"
                          className="w-full h-11 bg-[#1C2434] border border-[#2E3A47] rounded-md px-4 text-[13px] text-[#DEE4EE] focus:border-[#3C50E0] focus:ring-1 focus:ring-[#3C50E0]/30 transition-all outline-none tabular-nums"
                          value={cfg.telegram_digest_threshold ?? 3}
                          onChange={(e) => set("telegram_digest_threshold", Number(e.target.value))}
                          min={1}
                        />
                        <span className="absolute right-4 top-1/2 -translate-y-1/2 text-[11px] font-bold text-[#8A99AF] uppercase">Alerts</span>
                      </div>
                      <p className="text-[10px] font-medium text-[#8A99AF] ml-0.5 leading-relaxed">Jumlah alert pending minimum sebelum digabung menjadi satu digest. Alert P1 (critical) selalu dikirim individual.</p>
                    </div>
                  </div>

                  <div className="flex items-center gap-3 pt-2">
                    <button
                      onClick={testTg}
                      disabled={testLoading}
                      className="flex items-center gap-2 px-5 py-2.5 rounded-md bg-emerald-500/10 text-emerald-400 border border-emerald-500/20 text-[12px] font-bold tracking-wide hover:bg-emerald-500/20 transition-colors"
                    >
                      {testLoading ? <RefreshCw size={14} className="animate-spin" /> : <Send size={14} />}
                      Test Connection
                    </button>
                    {testMsg && (
                      <div className={cn("px-4 py-2 rounded-md border text-[11px] font-bold flex items-center gap-2 animate-in slide-in-from-left-4", testMsg.type === "success" ? "bg-emerald-500/10 border-emerald-500/20 text-emerald-400" : "bg-red-500/10 border-red-500/20 text-red-400")}>
                        <AlertCircle size={14} />
                        {testMsg.text}
                      </div>
                    )}
                  </div>
                </TabsContent>

                {/* ── Backups ── */}
                <TabsContent value="backup" className="mt-0 mb-6 space-y-6 animate-in fade-in slide-in-from-right-2" onMouseEnter={loadBkp}>
                  {/* ── Automated Backup ── */}
                  <div>
                    <Banner
                      icon={Database}
                      tone="#10b981"
                      title={t.autoBackupTitle}
                      desc={t.autoBackupDesc}
                    />

                    {autoStatus && (
                      <div className="flex items-center gap-3 p-4 rounded-md bg-[#1C2434] border border-[#2E3A47] mb-4">
                        <div className={cn("w-2.5 h-2.5 rounded-full shrink-0", autoStatus.enabled ? "bg-emerald-500 animate-pulse" : "bg-[#8A99AF]")} />
                        <div className="min-w-0 flex-1">
                          <p className="text-[12px] font-bold text-[#DEE4EE]">
                            {autoStatus.enabled ? t.autoBackupStatusOn : t.autoBackupStatusOff}
                            {autoStatus.enabled && (
                              <span className="text-[#8A99AF] font-medium">
                                {" · "}
                                {autoStatus.schedule_mode === "daily"
                                  ? `${t.scheduleDaily.toLowerCase()} ${autoStatus.time} (${autoStatus.timezone})`
                                  : `${t.scheduleInterval.toLowerCase()} ${autoStatus.interval_hours}h`}
                                {" · "}{t.backupRetention.toLowerCase()} {autoStatus.keep_days === 0 ? "∞" : `${autoStatus.keep_days}d`}
                              </span>
                            )}
                          </p>
                          <p className="text-[10px] text-[#8A99AF] mt-0.5">
                            {autoStatus.enabled && autoStatus.next_run && (
                              <span>{t.backupNext}: {fmtShort(autoStatus.next_run)} · </span>
                            )}
                            {t.backupLast}: {autoStatus.last_backup ? fmtShort(autoStatus.last_backup) : "—"}
                            {autoStatus.last_error && <span className="text-red-400"> · {autoStatus.last_error}</span>}
                          </p>
                        </div>
                      </div>
                    )}

                    <div className="divide-y divide-[#2E3A47]">
                      <Row title={t.autoBackupEnabled} desc={t.autoBackupEnabledDesc}>
                        <Toggle checked={cfg.auto_backup_enabled ?? true} onChange={(v) => set("auto_backup_enabled", v)} label={t.autoBackupEnabled} />
                      </Row>

                      <Row title={t.scheduleModeTitle} desc={t.scheduleModeDesc}>
                        <div className="flex gap-1.5 p-1 rounded-md bg-[#1C2434] border border-[#2E3A47]">
                          {[["interval", t.scheduleInterval], ["daily", t.scheduleDaily]].map(([m, lbl]) => (
                            <button
                              key={m}
                              type="button"
                              onClick={() => set("auto_backup_schedule_mode", m)}
                              className={cn(
                                "px-3 py-1.5 text-[11px] font-bold rounded uppercase tracking-wide transition-all",
                                (cfg.auto_backup_schedule_mode ?? "interval") === m ? "bg-[#3C50E0] text-white" : "text-[#8A99AF] hover:text-[#DEE4EE]"
                              )}
                            >
                              {lbl}
                            </button>
                          ))}
                        </div>
                      </Row>

                      {(cfg.auto_backup_schedule_mode ?? "interval") === "daily" ? (
                        <>
                          <Row title={t.autoBackupTime} desc={t.autoBackupTimeDesc}>
                            <input
                              type="time"
                              className="h-9 text-[13px] font-bold text-[#DEE4EE] bg-[#1C2434] border border-[#2E3A47] rounded-md px-3 outline-none focus:border-[#3C50E0] focus:ring-1 focus:ring-[#3C50E0]/30 transition-all tabular-nums"
                              value={cfg.auto_backup_time || "02:00"}
                              onChange={(e) => set("auto_backup_time", e.target.value)}
                            />
                          </Row>
                          <Row title={t.autoBackupTimezone} desc={t.autoBackupTimezoneDesc}>
                            <select
                              className="h-9 text-[12px] font-bold rounded px-2.5 bg-[#1C2434] border border-[#2E3A47] text-[#DEE4EE] hover:bg-[#344054] transition-colors outline-none cursor-pointer"
                              value={cfg.auto_backup_timezone || "Asia/Jakarta"}
                              onChange={(e) => set("auto_backup_timezone", e.target.value)}
                            >
                              <option value="Asia/Jakarta">Asia/Jakarta (WIB)</option>
                              <option value="Asia/Makassar">Asia/Makassar (WITA)</option>
                              <option value="Asia/Jayapura">Asia/Jayapura (WIT)</option>
                              <option value="UTC">UTC</option>
                            </select>
                          </Row>
                        </>
                      ) : (
                        <Row title={t.autoBackupInterval} desc={t.autoBackupIntervalDesc}>
                          <NumField value={cfg.auto_backup_interval_hours} fallback={24} min={1} max={720} suffix="Hrs" onChange={(v) => set("auto_backup_interval_hours", v)} />
                        </Row>
                      )}

                      <Row title={t.autoBackupOnStartup} desc={t.autoBackupOnStartupDesc}>
                        <Toggle checked={cfg.auto_backup_on_startup ?? false} onChange={(v) => set("auto_backup_on_startup", v)} label={t.autoBackupOnStartup} />
                      </Row>
                      <Row title={t.backupRetention} desc={t.backupRetentionDesc}>
                        <NumField value={cfg.backup_keep_days} fallback={7} min={0} max={3650} suffix="Days" onChange={(v) => set("backup_keep_days", v)} />
                      </Row>
                    </div>
                  </div>

                  <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-5 p-6 rounded-md bg-[#1C2434] border border-[#2E3A47] relative overflow-hidden">
                    <div className="space-y-1">
                      <h4 className="text-[13px] font-bold text-[#DEE4EE]">Infrastructure Snapshot</h4>
                      <p className="text-[11px] font-medium text-[#8A99AF]">Complete Database Recovery Archive</p>
                    </div>
                    <div className="flex items-center gap-2.5 relative z-10">
                      <button
                        onClick={doBkp}
                        className="flex items-center gap-2 px-5 py-2.5 rounded-md bg-[#3C50E0] text-white text-[12px] font-bold tracking-wide hover:bg-[#3C50E0]/90 transition-colors"
                      >
                        <Database size={14} /> Execute Backup
                      </button>
                      <label className="flex items-center gap-2 px-5 py-2.5 rounded-md bg-transparent border border-[#2E3A47] text-[12px] font-bold text-[#DEE4EE] hover:bg-white/5 transition-colors cursor-pointer">
                        {uploadLoading ? <RotateCcw size={14} className="animate-spin" /> : <Upload size={14} />}
                        Restore
                        <input type="file" accept=".sql,.gz" className="hidden" onChange={doUpload} disabled={uploadLoading} />
                      </label>
                    </div>
                  </div>

                  {backupMsg && (
                    <div className="flex items-center gap-3 px-5 py-3 rounded-md bg-[#3C50E0]/10 border border-[#3C50E0]/20 text-[#3C50E0] animate-in duration-300">
                      <Database size={16} />
                      <span className="text-[12px] font-bold">{backupMsg}</span>
                    </div>
                  )}

                  <div className="space-y-3">
                    <div className="flex items-center justify-between px-0.5">
                      <p className="text-[12px] font-bold text-[#DEE4EE]">{t.backupList}</p>
                      <button onClick={loadBkp} className="w-8 h-8 rounded-md bg-[#1C2434] border border-[#2E3A47] text-[#8A99AF] hover:text-[#DEE4EE] hover:bg-white/5 transition-colors flex items-center justify-center">
                        <RotateCcw size={14} />
                      </button>
                    </div>

                    <div className="space-y-2">
                      {backups === null ? (
                        <div className="py-14 text-center text-[#8A99AF] flex flex-col items-center gap-3">
                          <Spinner size={24} />
                          <p className="text-[12px] font-medium">Connecting to Storage Node...</p>
                        </div>
                      ) : backups.length === 0 ? (
                        <div className="py-14 border border-dashed border-[#2E3A47] rounded-md flex flex-col items-center justify-center text-[#8A99AF] gap-3">
                          <Database size={30} />
                          <p className="text-[12px] font-medium">{t.noBackups}</p>
                        </div>
                      ) : (
                        <div className="grid grid-cols-1 gap-2">
                          {backups.map((b) => (
                            <div key={b.file} className="flex items-center justify-between p-3.5 rounded-md bg-[#1C2434] border border-[#2E3A47] hover:border-[#344054] transition-colors group/bk">
                              <div className="flex items-center gap-3.5 min-w-0">
                                <div className="w-9 h-9 rounded-md bg-[#24303F] border border-[#2E3A47] flex items-center justify-center text-[#8A99AF] group-hover/bk:text-[#3C50E0] transition-colors">
                                  <Database size={16} />
                                </div>
                                <div className="min-w-0">
                                  <p className="text-[12.5px] font-bold text-[#DEE4EE] truncate">{b.file}</p>
                                  <div className="flex items-center gap-2 mt-0.5">
                                    <span className="text-[11px] text-[#8A99AF]">{(b.size_bytes / 1024).toFixed(0)} KB</span>
                                    <div className="w-1 h-1 rounded-full bg-[#2E3A47]" />
                                    <span className="text-[11px] text-[#8A99AF]">{fmtShort(b.created_at)}</span>
                                  </div>
                                </div>
                              </div>
                              <div className="flex items-center gap-2">
                                <button
                                  disabled={!b.exists}
                                  onClick={() => {
                                    if (window.confirm(t.backupRestoreConfirm(b.file))) {
                                      api.restoreBackup(b.file).then(() => { setBackupMsg(t.backupRestored); loadBkp(); }).catch(() => setBackupMsg("Failed."));
                                    }
                                  }}
                                  title={!b.exists ? "File tidak tersedia di server" : undefined}
                                  className={`px-4 py-1.5 rounded-md text-[11px] font-bold transition-colors ${
                                    b.exists
                                      ? "text-emerald-400 bg-emerald-500/10 border border-emerald-500/20 hover:bg-emerald-500/20"
                                      : "text-[#8A99AF] bg-[#24303F] border border-[#2E3A47] opacity-40 cursor-not-allowed"
                                  }`}
                                >
                                  Restore
                                </button>
                                <button
                                  onClick={() => {
                                    if (window.confirm(`Delete backup ${b.file}?`)) {
                                      api.deleteBackup(b.file).then(() => { setBackupMsg("Backup deleted."); loadBkp(); }).catch(() => setBackupMsg("Delete failed."));
                                    }
                                  }}
                                  className="w-8 h-8 flex items-center justify-center text-[#8A99AF] hover:text-red-500 hover:bg-red-500/10 transition-all rounded-md"
                                >
                                  <Trash2 size={15} />
                                </button>
                              </div>
                            </div>
                          ))}
                        </div>
                      )}
                    </div>
                  </div>
                </TabsContent>

              </ScrollArea>
            </div>
          </div>
        </Tabs>

        {/* Footer */}
        <div className="px-6 py-4 flex items-center justify-end gap-3 border-t border-[#2E3A47] bg-[#1C2434] shrink-0">
          <button onClick={onClose} className="px-6 py-2.5 rounded-md text-[12px] font-bold text-[#DEE4EE] bg-transparent border border-[#2E3A47] hover:bg-white/5 transition-colors">
            {t.cancel}
          </button>
          <button
            onClick={() => { onSave(cfg); onClose(); }}
            className="flex items-center gap-2 px-8 py-2.5 rounded-md bg-[#3C50E0] text-white text-[12px] font-bold hover:bg-[#3C50E0]/90 active:scale-95 transition-all shadow-lg shadow-[#3C50E0]/20"
          >
            <Save size={16} />
            Save Settings
          </button>
        </div>
      </DialogContent>
    </Dialog>
  );
}
