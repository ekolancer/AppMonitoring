import React, { useState, useEffect } from "react";
import { FileDown, FileText, Server, Clock, Download, Activity } from "lucide-react";
import { wsApi } from "../../lib/webshield_api";

export function ReportsTab() {
  const [agents, setAgents] = useState([]);
  const [loading, setLoading] = useState(true);
  const [generating, setGenerating] = useState(false);

  useEffect(() => {
    wsApi.getAgents().then(setAgents).catch(() => {}).finally(() => setLoading(false));
  }, []);

  const handleGenerate = async (agentId = null) => {
    setGenerating(true);
    try {
      const { blob, filename } = await wsApi.generateReport(agentId);
      const url = window.URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = filename || "Appmon - WebShield.pdf";
      document.body.appendChild(a);
      a.click();
      a.remove();
      window.URL.revokeObjectURL(url);
    } catch (err) {
      alert("Report generation failed: " + err.message);
    } finally {
      setGenerating(false);
    }
  };

  if (loading) return <div className="text-center py-20 text-[10px] uppercase font-bold tracking-widest text-[#8A99AF] animate-pulse">Syncing Node Registry...</div>;

  return (
    <div className="space-y-6 text-[#DEE4EE]">
      <div className="bg-[#24303F] border border-[#2E3A47] p-8 rounded-sm">
        <h3 className="text-sm font-bold uppercase tracking-widest text-[#DEE4EE] flex items-center gap-3 mb-6">
           <FileText size={18} className="text-red-500" /> Evidence Generation Pipeline
        </h3>
        <p className="text-[10px] font-bold text-[#8A99AF] uppercase tracking-[0.2em] mb-8 leading-relaxed max-w-2xl">
          Generate comprehensive forensic-ready PDF reports based on node telemetry. 
          Select a specific node or generate a global fleet summary.
        </p>

        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-4">
           {/* Global Report Card */}
           <div className="p-6 rounded-sm bg-red-500/5 border border-red-500/10 flex flex-col justify-between hover:border-red-500/30 transition-all group">
              <div>
                <div className="w-12 h-12 rounded-sm bg-red-500 text-white flex items-center justify-center mb-6 shadow-lg shadow-red-500/20 group-hover:scale-110 transition-transform">
                  <FileDown size={24} />
                </div>
                <h4 className="text-xs font-bold uppercase tracking-widest text-[#DEE4EE]">Aggregate Fleet Report</h4>
                <p className="text-[9px] font-bold uppercase tracking-widest text-[#8A99AF] mt-2">Summarizes findings across all {agents.length || 0} active nodes</p>
              </div>
              <button 
                onClick={() => handleGenerate(null)}
                disabled={generating}
                className="mt-8 w-full py-4 bg-red-500 hover:bg-red-600 text-white rounded-sm text-[9px] font-bold uppercase tracking-[0.2em] flex items-center justify-center gap-2 transition-all disabled:opacity-50"
              >
                {generating ? <Activity size={14} className="animate-spin" /> : <Download size={14} />}
                GENERATE GLOBAL PDF
              </button>
           </div>

           {/* Per Agent Reports */}
           {agents.map(ag => (
              <div key={ag.id} className="p-6 rounded-sm bg-[#1C2434] border border-[#2E3A47] flex flex-col justify-between hover:border-red-500/20 transition-all">
                 <div>
                   <div className="w-10 h-10 rounded-sm bg-[#24303F] border border-[#2E3A47] flex items-center justify-center mb-6 text-[#8A99AF]">
                     <Server size={18} />
                   </div>
                   <h4 className="text-xs font-bold uppercase tracking-widest text-[#DEE4EE]">{ag.name}</h4>
                   <p className="text-[9px] font-bold uppercase tracking-widest text-[#8A99AF] mt-2">Node ID: {ag.id.substring(0,8)}</p>
                   <p className="text-[8px] font-bold uppercase tracking-widest text-[#8A99AF] mt-1 flex items-center gap-1">
                     <Clock size={10} className="text-[#8A99AF]" /> Last telemetry: {ag.last_heartbeat ? new Date(ag.last_heartbeat).toLocaleDateString() : "Never"}
                   </p>
                 </div>
                 <button 
                   onClick={() => handleGenerate(ag.id)}
                   disabled={generating}
                   className="mt-8 w-full py-4 bg-[#24303F] hover:bg-[#3C50E0] text-[#DEE4EE] hover:text-white border border-[#2E3A47] hover:border-[#3C50E0] rounded-sm text-[9px] font-bold uppercase tracking-[0.2em] flex items-center justify-center gap-2 transition-all disabled:opacity-50"
                 >
                   {generating ? <Activity size={14} className="animate-spin" /> : <Download size={14} />}
                   EXPORT NODE DATA
                 </button>
              </div>
           ))}
        </div>
      </div>
    </div>
  );
}
