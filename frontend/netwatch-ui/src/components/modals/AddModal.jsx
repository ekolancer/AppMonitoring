import { useState, useMemo } from "react";
import { Plus, AlertCircle, CheckCircle2 } from "lucide-react";
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
  DialogDescription,
  DialogFooter,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { T } from "../../lib/i18n";
import { clean } from "../../lib/helpers";
import { cn } from "@/lib/utils";

function validateDomain(d) {
  if (!d) return null;
  if (d.includes(" ")) return "invalid";
  if (!/^[a-z0-9]([a-z0-9-]*\.)+[a-z]{2,}$/i.test(d)) return "invalid";
  return "valid";
}

export function AddModal({ onClose, onAdd, lang }) {
  const t = T[lang] || T.EN;
  const [mode, setMode] = useState("single");
  const [val, setVal] = useState("");
  const [error, setError] = useState("");

  const parsed = useMemo(() => {
    if (mode === "single") {
      const cleaned = clean(val);
      if (!cleaned) return [];
      return [cleaned];
    }
    return val
      .split(/[\n,]/)
      .map((s) => clean(s))
      .filter(Boolean);
  }, [val, mode]);

  const validationState = useMemo(() => {
    if (!parsed.length) return null;
    const results = parsed.map((d) => ({ domain: d, status: validateDomain(d) }));
    const invalid = results.filter((r) => r.status === "invalid");
    return { results, invalid, valid: results.filter((r) => r.status === "valid") };
  }, [parsed]);

  const submit = () => {
    if (!parsed.length) return;
    setError("");

    if (validationState?.invalid.length) {
      setError(
        t.dmInvalidDomains
          ? t.dmInvalidDomains(validationState.invalid.length)
          : `${validationState.invalid.length} invalid domain(s) detected`
      );
      return;
    }

    const validDomains = validationState?.valid.map((r) => r.domain) || [];
    if (validDomains.length) {
      onAdd(validDomains);
      onClose();
    }
  };

  const previewCount = validationState?.valid.length || 0;

  return (
    <Dialog open onOpenChange={onClose}>
      <DialogContent className="max-w-md p-6 bg-[#24303F] border border-[#2E3A47] rounded-sm shadow-2xl text-[#DEE4EE]">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-3 text-lg font-semibold text-[#DEE4EE] uppercase tracking-tight">
            <div className="w-9 h-9 rounded-sm bg-[#3C50E0]/15 border border-[#3C50E0]/30 flex items-center justify-center">
               <Plus size={18} className="text-[#3C50E0]" />
            </div>
            {t.addDomainTitle}
          </DialogTitle>
          <DialogDescription className="text-xs text-[#8A99AF] mt-1">
            {t.dmAddDesc || "Enter domain hostnames to add to monitoring. They will be checked automatically."}
          </DialogDescription>
        </DialogHeader>

        <div className="space-y-4 py-4">
          {/* Mode Switcher */}
          <div className="flex gap-2 p-1.5 bg-[#1C2434] border border-[#2E3A47] rounded-sm">
            {[["single", t.singleDomain], ["bulk", t.bulkDomain]].map(([m, lbl]) => (
              <button
                key={m}
                onClick={() => { setMode(m); setVal(""); setError(""); }}
                className={`flex-1 h-9 text-[11px] font-bold uppercase tracking-widest rounded-sm transition-all ${
                  mode === m
                    ? "bg-[#3C50E0] text-white"
                    : "text-[#98a2b3] hover:text-[#DEE4EE]"
                }`}
              >
                {lbl}
              </button>
            ))}
          </div>

          {/* Input */}
          {mode === "single" ? (
            <div className="space-y-1.5">
              <Input
                autoFocus
                className={cn(
                  "w-full h-11 bg-[#1C2434] rounded-sm px-4 text-sm text-[#DEE4EE] focus:ring-0 transition-all font-mono outline-none",
                  error ? "border-red-500/60 focus:border-red-500" : "border-[#2E3A47] focus:border-[#3C50E0]"
                )}
                value={val}
                onChange={(e) => { setVal(e.target.value); setError(""); }}
                onKeyDown={(e) => e.key === "Enter" && submit()}
                placeholder={t.domainPlaceholder}
              />
              {val.trim() && validationState?.results[0]?.status === "valid" && (
                <div className="flex items-center gap-1.5 text-[10px] text-nw-success">
                  <CheckCircle2 size={10} />
                  <span>{clean(val)}</span>
                </div>
              )}
              {val.trim() && validationState?.results[0]?.status === "invalid" && (
                <div className="flex items-center gap-1.5 text-[10px] text-nw-danger">
                  <AlertCircle size={10} />
                  <span>{t.dmInvalidFormat || "Invalid domain format (expected: example.com)"}</span>
                </div>
              )}
            </div>
          ) : (
            <div className="space-y-1.5">
              <Textarea
                autoFocus
                className={cn(
                  "w-full bg-[#1C2434] rounded-sm p-4 text-sm text-[#DEE4EE] focus:ring-0 transition-all font-mono min-h-[120px] resize-none outline-none",
                  error ? "border-red-500/60 focus:border-red-500" : "border-[#2E3A47] focus:border-[#3C50E0]"
                )}
                value={val}
                onChange={(e) => { setVal(e.target.value); setError(""); }}
                placeholder={t.bulkPlaceholder}
                rows={5}
              />
              {previewCount > 0 && (
                <div className="flex items-center gap-1.5 text-[10px] text-nw-text-secondary">
                  <CheckCircle2 size={10} className="text-nw-success" />
                  <span>
                    {previewCount} {t.dmValidDomains || "valid domain(s)"} 
                    {validationState?.invalid.length > 0 && (
                      <span className="text-nw-danger ml-1">
                        · {validationState.invalid.length} {t.dmInvalid || "invalid"}
                      </span>
                    )}
                  </span>
                </div>
              )}
            </div>
          )}

          {/* Error message */}
          {error && (
            <div className="flex items-center gap-2 px-3 py-2 rounded-sm text-[11px] text-[#ef4444]"
              style={{ background: "rgba(239,68,68,0.08)", border: "1px solid rgba(239,68,68,0.2)" }}>
              <AlertCircle size={12} className="flex-shrink-0" />
              {error}
            </div>
          )}
        </div>

        <DialogFooter className="border-t border-[#2E3A47] pt-6 mt-2 flex items-center justify-end gap-2">
          <button
            onClick={onClose}
            className="px-5 py-2 h-9 rounded-sm text-[11px] font-bold text-[#DEE4EE] bg-transparent border border-[#2E3A47] uppercase tracking-widest hover:bg-white/5 transition-colors"
          >
            {t.cancel}
          </button>
          <button
            className={cn(
              "flex items-center gap-2 px-6 py-2 h-9 text-[11px] font-bold uppercase tracking-widest rounded-sm text-white active:scale-95 transition-all",
              previewCount > 0
                ? "bg-[#3C50E0] hover:bg-[#3C50E0]/90"
                : "bg-[#3C50E0]/50 cursor-not-allowed"
            )}
            onClick={submit}
            disabled={previewCount === 0}
          >
            <Plus size={14} />
            {t.add}
            {previewCount > 1 && (
              <span className="ml-0.5 bg-white/20 text-white text-[9px] px-1.5 py-0.5 rounded-sm">
                {previewCount}
              </span>
            )}
          </button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
