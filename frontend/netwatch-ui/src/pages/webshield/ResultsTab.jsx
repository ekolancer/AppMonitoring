import React, { useState, useEffect } from "react";
import { ShieldAlert, FileCode2, CheckCircle2, X, Eye, ArrowLeft, ListFilter } from "lucide-react";
import { wsApi } from "../../lib/webshield_api";

export function ResultsTab() {
  const [results, setResults] = useState([]);
  const [request, setRequest] = useState(null);
  const [filter, setFilter] = useState("");
  const [selectedResult, setSelectedResult] = useState(null);
  const [inspecting, setInspecting] = useState(false);
  const loading = request?.filter !== filter;

  useEffect(() => {
    const controller = new AbortController();
    const { signal } = controller;
    wsApi.getResults({ risk_level: filter }, { signal })
      .then((data) => {
        if (signal.aborted) return;
        setResults(data);
        setRequest({ filter, failed: false });
      })
      .catch(() => {
        if (!signal.aborted) setRequest({ filter, failed: true });
      });
    return () => controller.abort();
  }, [filter]);

  const handleAction = async (id, action) => {
    try {
      await wsApi.updateResultAction(id, action);
      setResults(results.map(r => r.id === id ? { ...r, status: action } : r));
    } catch(e) {
      alert("Failed action: " + e.message);
    }
  };

  const inspectResult = async (id) => {
    setInspecting(true);
    try {
      const detail = await wsApi.getResultDetail(id);
      setSelectedResult(detail);
    } catch (err) {
      alert("Failed to load investigation data: " + err.message);
    } finally {
      setInspecting(false);
    }
  };

  const threatColor = (level) => {
    if (level === "critical") return "text-red-400 bg-red-500/10 border-red-500/20";
    if (level === "high") return "text-orange-400 bg-orange-500/10 border-orange-500/20";
    if (level === "medium") return "text-yellow-400 bg-yellow-500/10 border-yellow-500/20";
    return "text-[#3C50E0] bg-[#3C50E0]/10 border-[#3C50E0]/20";
  };

  return (
    <>
      <div className="bg-[#24303F] border border-[#2E3A47] rounded-sm overflow-hidden text-[#DEE4EE]">
        <div className="p-6 border-b border-[#2E3A47] flex flex-col md:flex-row md:items-center justify-between gap-4">
          <div>
            <h3 className="text-sm font-bold uppercase tracking-widest text-[#DEE4EE] flex items-center gap-3">
              <ShieldAlert size={18} className="text-orange-500" /> Detected Threats & Anomalies
            </h3>
            <p className="text-[10px] font-bold text-[#8A99AF] uppercase tracking-[0.2em] mt-1">Inspection results from connected agent daemon layer</p>
          </div>
          <div className="flex bg-[#1C2434] p-1 rounded-sm border border-[#2E3A47]">
             {["", "critical", "high", "medium", "low"].map((f) => (
                <button key={f} onClick={() => setFilter(f)} className={`px-4 py-1.5 text-[9px] font-bold uppercase tracking-widest rounded-sm transition-colors ${filter === f ? 'bg-orange-500 text-white' : 'text-[#8A99AF] hover:text-[#DEE4EE]'}`}>
                  {f === "" ? "ALL" : f}
                </button>
             ))}
          </div>
        </div>

        <div className="overflow-x-auto min-h-[300px]">
          {loading ? (
             <div className="flex items-center justify-center h-[300px] text-[#8A99AF] text-[10px] font-bold uppercase tracking-widest animate-pulse">Pulling Telemetry...</div>
          ) : request.failed ? (
            <div role="alert" className="p-6 text-center text-sm text-amber-400">Unable to load scan results.</div>
          ) : (
          <table className="w-full text-left">
            <thead className="bg-[#1C2434]">
              <tr>
                <th className="p-4 text-[9px] font-bold uppercase tracking-[0.2em] text-[#8A99AF]">File Signature</th>
                <th className="p-4 text-[9px] font-bold uppercase tracking-[0.2em] text-[#8A99AF]">Severity</th>
                <th className="p-4 text-[9px] font-bold uppercase tracking-[0.2em] text-[#8A99AF]">Node Array</th>
                <th className="p-4 text-[9px] font-bold uppercase tracking-[0.2em] text-[#8A99AF]">Classification</th>
                <th className="p-4 text-[9px] font-bold uppercase tracking-[0.2em] text-[#8A99AF]">Status</th>
                <th className="p-4 text-[9px] font-bold uppercase tracking-[0.2em] text-[#8A99AF]">Timestamp</th>
                <th className="p-4 text-[9px] font-bold uppercase tracking-[0.2em] text-[#8A99AF] text-right">Triage Actions</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-[#2E3A47]">
              {results.length === 0 ? (
                <tr>
                  <td colSpan="7" className="p-12 text-center text-[10px] font-bold uppercase tracking-[0.2em] text-emerald-400">Zero Threats Detected in Filter Scope</td>
                </tr>
              ) : results.map((r) => (
                <tr key={r.id} className="hover:bg-[#1C2434]/50 transition-colors group">
                  <td className="p-4">
                    <div className="flex items-start gap-3">
                      <FileCode2 size={16} className="text-[#8A99AF] mt-1 flex-shrink-0" />
                      <div>
                        <p className="text-xs font-mono font-bold text-[#DEE4EE] break-all">{r.file_path}</p>
                        <p className="text-[9px] font-medium text-[#8A99AF] uppercase tracking-widest mt-1">ID: {r.id.substring(0,8)}</p>
                      </div>
                    </div>
                  </td>
                  <td className="p-4">
                    <div className={`inline-flex items-center gap-2 px-3 py-1 rounded-sm text-[10px] font-bold uppercase tracking-widest border ${threatColor(r.risk_level)}`}>
                      {r.risk_score} : {r.risk_level}
                    </div>
                  </td>
                  <td className="p-4">
                    <p className="text-[10px] font-bold uppercase tracking-widest text-[#8A99AF]">{r.agent_name}</p>
                  </td>
                  <td className="p-4">
                    <span className="text-[10px] font-bold uppercase tracking-widest text-[#8A99AF]">{r.threat_type || "ANOMALY"}</span>
                  </td>
                  <td className="p-4">
                    <span className={`text-[9px] font-bold uppercase tracking-widest px-2 py-0.5 rounded-sm ${r.status === 'pending' ? 'bg-yellow-500/10 text-yellow-500' : r.status === 'quarantined' ? 'bg-red-500/10 text-red-400' : r.status === 'whitelist' ? 'bg-blue-500/10 text-blue-400' : 'bg-emerald-500/10 text-emerald-400'}`}>
                       {r.status}
                    </span>
                  </td>
                  <td className="p-4 text-[9px] font-bold uppercase tracking-widest text-[#8A99AF]">
                    {new Date(r.scanned_at).toLocaleString()}
                  </td>
                  <td className="p-4 text-right">
                    <div className="flex items-center justify-end gap-2">
                      <button disabled={inspecting} onClick={() => inspectResult(r.id)} className="p-1.5 bg-[#3C50E0]/10 hover:bg-[#3C50E0]/20 text-[#3C50E0] rounded-sm transition-colors" title="Inspect Findings"><Eye size={14}/></button>
                      {r.status === "pending" && (
                        <>
                          <button onClick={() => handleAction(r.id, "quarantined")} className="p-1.5 bg-red-500/10 hover:bg-red-500/20 text-red-400 rounded-sm transition-colors" title="Quarantine"><ShieldAlert size={14}/></button>
                          <button onClick={() => handleAction(r.id, "whitelist")} className="p-1.5 bg-blue-500/10 hover:bg-blue-500/20 text-blue-400 rounded-sm transition-colors" title="Whitelist"><ListFilter size={14}/></button>
                          <button onClick={() => handleAction(r.id, "fp")} className="p-1.5 bg-emerald-500/10 hover:bg-emerald-500/20 text-emerald-400 rounded-sm transition-colors" title="False Positive"><CheckCircle2 size={14}/></button>
                        </>
                      )}
                    </div>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
          )}
        </div>
      </div>

      {/* Investigation Modal */}
      {selectedResult && (
        <div className="fixed inset-0 z-[100] flex items-center justify-center p-6 bg-black/60 animate-in fade-in duration-300">
           <div className="w-full max-w-4xl max-h-[90vh] bg-[#24303F] border border-[#2E3A47] rounded-sm p-6 sm:p-8 overflow-y-auto custom-scrollbar relative text-[#DEE4EE]">
              <button onClick={() => setSelectedResult(null)} className="absolute top-8 right-8 w-8 h-8 flex items-center justify-center rounded-sm bg-[#1C2434] border border-[#2E3A47] text-[#8A99AF] hover:text-[#DEE4EE] transition-all">✕</button>
              
              <div className="flex items-center gap-4 mb-8">
                 <div className="w-10 h-10 rounded-sm bg-[#3C50E0]/15 border border-[#3C50E0]/30 flex items-center justify-center text-[#3C50E0]">
                    <ShieldAlert size={20} />
                 </div>
                 <div>
                    <h3 className="text-lg font-bold uppercase tracking-tight text-[#DEE4EE]">Forensic Investigation: Node Event</h3>
                    <p className="text-[10px] font-bold text-[#8A99AF] uppercase tracking-widest mt-1">Deep analysis of filesystem anomaly</p>
                 </div>
              </div>

              <div className="grid grid-cols-1 md:grid-cols-2 gap-6 mb-8">
                 <div className="space-y-4">
                    <div className="p-4 rounded-sm bg-[#1C2434] border border-[#2E3A47]">
                       <p className="text-[9px] font-bold uppercase tracking-widest text-[#8A99AF] mb-1">Target Path</p>
                       <p className="text-xs font-mono font-bold text-[#DEE4EE] break-all">{selectedResult.file_path}</p>
                    </div>
                    <div className="flex gap-4">
                       <div className="flex-1 p-4 rounded-sm bg-[#1C2434] border border-[#2E3A47]">
                          <p className="text-[9px] font-bold uppercase tracking-widest text-[#8A99AF] mb-1">Risk Score</p>
                          <p className="text-xl font-black text-[#DEE4EE]">{selectedResult.risk_score}/100</p>
                       </div>
                       <div className="flex-1 p-4 rounded-sm bg-[#1C2434] border border-[#2E3A47]">
                          <p className="text-[9px] font-bold uppercase tracking-widest text-[#8A99AF] mb-1">Severity</p>
                          <p className={`text-[10px] font-bold uppercase tracking-widest ${threatColor(selectedResult.risk_level)} px-2 py-1 rounded-sm inline-block mt-1`}>{selectedResult.risk_level}</p>
                       </div>
                    </div>
                 </div>
                 <div className="space-y-4">
                    <div className="p-4 rounded-sm bg-[#1C2434] border border-[#2E3A47]">
                       <p className="text-[9px] font-bold uppercase tracking-widest text-[#8A99AF] mb-1">SHA-256 Hash</p>
                       <p className="text-[10px] font-mono font-bold text-[#8A99AF] break-all">{selectedResult.file_hash || "N/A"}</p>
                    </div>
                    <div className="p-4 rounded-sm bg-[#1C2434] border border-[#2E3A47]">
                       <p className="text-[9px] font-bold uppercase tracking-widest text-[#8A99AF] mb-1">Analysis Engine Classification</p>
                       <p className="text-xs font-bold text-[#3C50E0] uppercase tracking-widest">{selectedResult.threat_type || "GENERIC ANOMALY"}</p>
                    </div>
                 </div>
              </div>

              <div className="space-y-6">
                 <div>
                    <h4 className="text-[10px] font-bold uppercase tracking-widest text-[#DEE4EE] mb-4 flex items-center gap-2">
                       <FileCode2 size={14} className="text-[#3C50E0]" /> Signature Detection Manifest (YARA)
                    </h4>
                    <div className="space-y-2">
                       {selectedResult.yara_matches?.length ? selectedResult.yara_matches.map((m,i) => (
                         <div key={i} className="p-3 bg-red-500/10 border border-red-500/20 rounded-sm">
                             <p className="text-xs font-bold text-red-400 uppercase">Match: {m.rule || m}</p>
                          </div>
                       )) : <p className="text-[10px] font-bold uppercase tracking-widest text-[#8A99AF] bg-[#1C2434] p-4 rounded-sm border border-[#2E3A47] text-center">No static signature matches detected</p>}
                    </div>
                 </div>

                 <div>
                    <h4 className="text-[10px] font-bold uppercase tracking-widest text-[#DEE4EE] mb-4 flex items-center gap-2">
                       <ShieldAlert size={14} className="text-[#3C50E0]" /> Statistical Telemetry
                    </h4>
                    <div className="flex gap-4">
                       <div className="flex-1 p-4 rounded-sm bg-[#1C2434] border border-[#2E3A47]">
                          <p className="text-[9px] font-bold uppercase tracking-widest text-[#8A99AF] mb-1">Shannon Entropy</p>
                          <p className="text-sm font-semibold text-[#DEE4EE]">{selectedResult.entropy_score != null ? selectedResult.entropy_score.toFixed(3) : "N/A"}</p>
                       </div>
                       <div className="flex-1 p-4 rounded-sm bg-[#1C2434] border border-[#2E3A47]">
                          <p className="text-[9px] font-bold uppercase tracking-widest text-[#8A99AF] mb-1">ML Confidence</p>
                          <p className="text-sm font-semibold text-[#DEE4EE]">{selectedResult.ml_confidence != null ? (selectedResult.ml_confidence * 100).toFixed(1) + "%" : "N/A"}</p>
                       </div>
                       <div className="flex-1 p-4 rounded-sm bg-[#1C2434] border border-[#2E3A47]">
                          <p className="text-[9px] font-bold uppercase tracking-widest text-[#8A99AF] mb-1">File Size</p>
                          <p className="text-sm font-semibold text-[#DEE4EE]">{selectedResult.file_size != null ? (selectedResult.file_size / 1024).toFixed(1) + " KB" : "N/A"}</p>
                       </div>
                    </div>
                 </div>
              </div>

              <div className="mt-12 flex justify-end gap-3 pt-6 border-t border-[#2E3A47]">
                 <button onClick={() => setSelectedResult(null)} className="px-6 py-2.5 rounded-sm bg-transparent border border-[#2E3A47] text-[10px] font-bold uppercase tracking-widest text-[#DEE4EE] hover:bg-white/5 transition-all">Dismiss</button>
                 {selectedResult.status === "pending" && (
                   <>
                     <button onClick={() => { handleAction(selectedResult.id, "whitelist"); setSelectedResult(null); }} className="px-6 py-2.5 rounded-sm bg-blue-500/10 text-blue-400 text-[10px] font-bold uppercase tracking-widest border border-blue-500/20 hover:bg-blue-500/20 transition-all">Whitelist</button>
                     <button onClick={() => { handleAction(selectedResult.id, "quarantined"); setSelectedResult(null); }} className="px-6 py-2.5 rounded-sm bg-red-500/10 text-red-400 text-[10px] font-bold uppercase tracking-widest border border-red-500/20 hover:bg-red-500/20 transition-all">Quarantine</button>
                     <button onClick={() => { handleAction(selectedResult.id, "fp"); setSelectedResult(null); }} className="px-6 py-2.5 rounded-sm bg-emerald-500/10 text-emerald-400 text-[10px] font-bold uppercase tracking-widest border border-emerald-500/20 hover:bg-emerald-500/20 transition-all">False Positive</button>
                   </>
                 )}
              </div>
           </div>
        </div>
      )}
    </>
  );
}
