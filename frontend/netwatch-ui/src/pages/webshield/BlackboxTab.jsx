import React, { useState } from "react";
import { Search, ShieldAlert, AlertTriangle, CheckCircle2, Globe, Activity } from "lucide-react";
import { wsApi } from "../../lib/webshield_api";

export function BlackboxTab() {
  const [url, setUrl] = useState("");
  const [scanning, setScanning] = useState(false);
  const [result, setResult] = useState(null);
  const [error, setError] = useState("");

  const handleScan = async (e) => {
    e.preventDefault();
    if (!url) return;
    setScanning(true);
    setError("");
    setResult(null);
    try {
      const data = await wsApi.triggerBlackboxScan(url);
      setResult(data);
    } catch (err) {
      setError("External audit failed: " + err.message);
    } finally {
      setScanning(false);
    }
  };

  return (
    <div className="space-y-6 text-[#DEE4EE]">
      <div className="bg-[#24303F] border border-[#2E3A47] p-8 rounded-sm">
        <h3 className="text-sm font-bold uppercase tracking-widest text-[#DEE4EE] flex items-center gap-3 mb-6">
           <Globe size={18} className="text-red-500" /> Layer 2 — External Content Audit
        </h3>
        <p className="text-[10px] font-bold text-[#8A99AF] uppercase tracking-[0.2em] mb-8 leading-relaxed max-w-2xl">
          Conduct a non-invasive blackbox audit of a public URL. This module analyzes HTML output, 
          identifies hidden iframes, gambling signatures, and suspicious redirection patterns.
        </p>
        
        <form onSubmit={handleScan} className="flex gap-4">
          <div className="relative flex-1 group">
            <Globe size={16} className="absolute left-4 top-1/2 -translate-y-1/2 text-[#8A99AF] group-focus-within:text-red-500 transition-colors" />
            <input 
              required
              type="url" 
              placeholder="https://target-government-site.go.id"
              className="w-full bg-[#1C2434] border border-[#2E3A47] rounded-sm pl-12 pr-4 py-4 text-xs font-bold text-[#DEE4EE] placeholder-[#8A99AF] outline-none focus:border-red-500 transition-all"
              value={url}
              onChange={(e) => setUrl(e.target.value)}
            />
          </div>
          <button 
            type="submit" 
            disabled={scanning}
            className="px-8 py-4 bg-red-500 hover:bg-red-600 disabled:opacity-50 text-white rounded-sm text-[10px] font-bold uppercase tracking-widest transition-all active:scale-95 flex items-center gap-2"
          >
            {scanning ? <Activity size={16} className="animate-spin" /> : <Search size={16} />}
            {scanning ? "AUDITING..." : "INITIALIZE SCAN"}
          </button>
        </form>
      </div>

      {error && (
        <div className="p-6 rounded-sm bg-red-500/10 border border-red-500/20 flex items-center gap-4 animate-in fade-in slide-in-from-top-2">
          <AlertTriangle size={20} className="text-red-500" />
          <p className="text-[10px] font-bold uppercase tracking-widest text-red-500">{error}</p>
        </div>
      )}

      {result && (
        <div className="bg-[#24303F] border border-[#2E3A47] p-8 rounded-sm animate-in fade-in zoom-in-95 duration-500">
           <div className="flex items-center justify-between mb-8 border-b border-[#2E3A47] pb-6">
             <div>
               <h4 className="text-xs font-bold uppercase tracking-widest text-[#DEE4EE]">Scan Summary for {result.url}</h4>
               <p className="text-[9px] font-bold uppercase tracking-widest text-[#8A99AF] mt-1">Status Code: {result.status_code}</p>
             </div>
             <div className={`px-4 py-2 rounded-sm text-[10px] font-bold uppercase tracking-widest border ${result.risk_level === 'high' ? 'bg-red-500/10 text-red-500 border-red-500/20' : 'bg-emerald-500/10 text-emerald-400 border-emerald-500/20'}`}>
               {result.risk_level === 'high' ? 'Threat Detected' : 'Infrastructure Clean'}
             </div>
           </div>

           <div className="space-y-4">
             {result.findings.length === 0 ? (
               <div className="flex flex-col items-center justify-center py-12 text-emerald-500">
                  <CheckCircle2 size={48} className="mb-4 opacity-20" />
                  <p className="text-[10px] font-bold uppercase tracking-widest">No suspicious patterns detected in external HTML manifest</p>
               </div>
             ) : (
               result.findings.map((f, i) => (
                 <div key={i} className="flex items-start gap-4 p-4 bg-[#1C2434] border border-[#2E3A47] rounded-sm">
                   <div className="p-2 rounded-sm bg-red-500/10 border border-red-500/20 text-red-500">
                      <ShieldAlert size={16} />
                   </div>
                   <div>
                     <p className="text-[10px] font-bold text-[#DEE4EE] uppercase tracking-widest">{f.type.replace('_', ' ')}</p>
                     <p className="text-xs font-mono font-bold text-[#8A99AF] mt-1 break-all">{f.detail}</p>
                   </div>
                 </div>
               ))
             )}
           </div>
        </div>
      )}
    </div>
  );
}
