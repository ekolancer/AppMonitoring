import React, { useState, useEffect } from "react";
import { Server, Activity, Clock, Trash2, ShieldAlert, Plus, FolderOpen, X, Copy, Check } from "lucide-react";
import { copyText } from "../../lib/clipboard";
import { wsApi } from "../../lib/webshield_api";

export function AgentsTab() {
  const [agents, setAgents] = useState([]);
  const [loading, setLoading] = useState(true);
  const [showRegister, setShowRegister] = useState(false);
  const [regForm, setRegForm] = useState({ name: "", server_hostname: "", server_ip: "" });
  const [registering, setRegistering] = useState(false);
  const [newCredentials, setNewCredentials] = useState(null); // { api_key, agent_id }
  const [copied, setCopied] = useState(null);
  const [copyError, setCopyError] = useState("");
  async function copyCredential(kind, value) {
    setCopied(null); setCopyError("");
    try { await copyText(value); setCopied(kind); setTimeout(() => setCopied(null), 2000); }
    catch (error) { setCopyError(error.message); }
  }

  useEffect(() => {
    fetchAgents();
  }, []);

  const fetchAgents = async () => {
    try {
      const data = await wsApi.getAgents();
      setAgents(data);
    } catch { /* Registry remains available for retry after a failed load. */ } finally {
      setLoading(false);
    }
  };

  const deleteAgent = async (id) => {
    if (!window.confirm("Remove this agent node permanently?")) return;
    try {
      await wsApi.deleteAgent(id);
      setAgents(agents.filter(a => a.id !== id));
    } catch (e) {
      alert("Error: " + e.message);
    }
  };

  const handleRegister = async (e) => {
    e.preventDefault();
    setRegistering(true);
    try {
      const data = await wsApi.registerAgent(regForm);
      setNewCredentials(data);
      fetchAgents();
    } catch (err) {
      alert("Registration failed: " + err.message);
    } finally {
      setRegistering(false);
    }
  };

  if (loading) return <div className="text-center text-[#8A99AF] text-[10px] font-bold uppercase tracking-widest py-20 animate-pulse">Scanning Registry...</div>;

  return (
    <div className="space-y-6">
      {/* Registration Banner */}
      {newCredentials && (
        <div className="bg-[#24303F] border border-emerald-500/20 rounded-sm p-6 animate-in fade-in slide-in-from-top-4">
          <div className="flex items-start justify-between">
            <div className="flex-1">
              <h4 className="text-xs font-bold uppercase tracking-widest text-emerald-400 flex items-center gap-2 mb-3">
                <Check size={16} /> Agent Successfully Deployed
              </h4>
              <p className="text-[10px] font-bold uppercase tracking-[0.15em] text-[#8A99AF] mb-4">
                Store the credentials below securely. You will need both for initialization.
              </p>
              <div className="space-y-3">
                <div>
                  <label className="text-[8px] font-bold text-[#8A99AF] uppercase tracking-widest mb-1 block">API Key</label>
                  <div className="flex items-center gap-3">
                    <code className="flex-1 bg-[#1C2434] border border-[#2E3A47] rounded-sm px-4 py-3 text-xs font-mono text-[#DEE4EE] break-all select-all">{newCredentials.api_key}</code>
                    <button aria-label="Salin API key" onClick={() => copyCredential("key", newCredentials.api_key)} className="p-3 bg-transparent border border-[#2E3A47] rounded-sm text-[#8A99AF] hover:text-[#DEE4EE] transition-colors shrink-0">
                      {copied === "key" ? <Check size={16} className="text-emerald-400" /> : <Copy size={16} />}
                    </button>
                  </div>
                </div>
                <div>
                  <label className="text-[8px] font-bold text-[#8A99AF] uppercase tracking-widest mb-1 block">Agent ID (Identity)</label>
                  <div className="flex items-center gap-3">
                    <code className="flex-1 bg-[#1C2434] border border-[#2E3A47] rounded-sm px-4 py-2 text-[10px] font-mono text-[#8A99AF] break-all select-all">{newCredentials.agent_id}</code>
                    <button aria-label="Salin Agent ID" onClick={() => copyCredential("id", newCredentials.agent_id)} className="p-2 bg-transparent border border-[#2E3A47] rounded-sm text-[#8A99AF] hover:text-[#DEE4EE] transition-colors shrink-0">
                      {copied === "id" ? <Check size={14} className="text-emerald-400" /> : <Copy size={14} />}
                    </button>
                  </div>
                </div>
              </div>
            </div>
            <button onClick={() => setNewCredentials(null)} className="ml-4 p-2 text-[#8A99AF] hover:text-[#DEE4EE]">
              <X size={16} />
            </button>
          </div>
        </div>
      )}

      {copyError && <p role="alert">{copyError}</p>}

      {/* Registration Form */}
      {showRegister && !newCredentials && (
        <form onSubmit={handleRegister} className="bg-[#24303F] border border-[#3C50E0]/20 rounded-sm p-6 space-y-4 animate-in fade-in slide-in-from-top-4">
          <div className="flex items-center justify-between mb-2">
            <h4 className="text-[10px] font-bold uppercase tracking-[0.2em] text-[#3C50E0]">Deploy New Agent Node</h4>
            <button type="button" onClick={() => setShowRegister(false)} className="text-[#8A99AF] hover:text-[#DEE4EE] text-[10px] font-bold uppercase">Cancel</button>
          </div>
          <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
            <input required placeholder="Agent Name (e.g. Production-Web-01)" value={regForm.name} onChange={(e) => setRegForm({...regForm, name: e.target.value})} className="bg-[#1C2434] border border-[#2E3A47] rounded-sm px-4 py-3 text-xs font-medium text-[#DEE4EE] outline-none focus:border-[#3C50E0]" />
            <input placeholder="Server Hostname (optional)" value={regForm.server_hostname} onChange={(e) => setRegForm({...regForm, server_hostname: e.target.value})} className="bg-[#1C2434] border border-[#2E3A47] rounded-sm px-4 py-3 text-xs font-medium text-[#DEE4EE] outline-none focus:border-[#3C50E0]" />
            <input placeholder="Server IP (optional)" value={regForm.server_ip} onChange={(e) => setRegForm({...regForm, server_ip: e.target.value})} className="bg-[#1C2434] border border-[#2E3A47] rounded-sm px-4 py-3 text-xs font-medium text-[#DEE4EE] outline-none focus:border-[#3C50E0]" />
          </div>
          <button type="submit" disabled={registering} className="w-full py-3 bg-[#3C50E0] hover:bg-[#3C50E0]/90 disabled:opacity-50 rounded-sm text-white text-[10px] font-bold uppercase tracking-[0.2em] flex items-center justify-center gap-2 transition-all">
            {registering ? <Activity size={16} className="animate-spin" /> : <Server size={16} />}
            {registering ? "DEPLOYING..." : "REGISTER NODE"}
          </button>
        </form>
      )}

      {/* Agents Table */}
      <div className="bg-[#24303F] border border-[#2E3A47] rounded-sm overflow-hidden">
        <div className="p-6 border-b border-[#2E3A47] flex items-center justify-between">
          <div>
            <h3 className="text-sm font-bold uppercase tracking-widest text-[#DEE4EE] flex items-center gap-3">
              <Server size={18} className="text-[#3C50E0]" /> Subordinate Agent Nodes
            </h3>
            <p className="text-[10px] font-bold text-[#8A99AF] uppercase tracking-[0.2em] mt-1">Registry of active endpoints running WebShield daemon</p>
          </div>
          {!showRegister && (
            <button onClick={() => { setShowRegister(true); setNewCredentials(null); }} className="flex items-center gap-2 px-4 py-2 bg-[#3C50E0] hover:bg-[#3C50E0]/90 text-white rounded-sm text-[10px] font-bold uppercase tracking-widest transition-colors">
              <Plus size={14} /> Deploy Node
            </button>
          )}
        </div>
        <div className="overflow-x-auto">
          <table className="w-full text-left">
            <thead className="bg-[#1C2434]">
              <tr>
                <th className="p-4 text-[9px] font-bold uppercase tracking-[0.2em] text-[#8A99AF]">Node Name</th>
                <th className="p-4 text-[9px] font-bold uppercase tracking-[0.2em] text-[#8A99AF]">Status</th>
                <th className="p-4 text-[9px] font-bold uppercase tracking-[0.2em] text-[#8A99AF]">Hostname / IP</th>
                <th className="p-4 text-[9px] font-bold uppercase tracking-[0.2em] text-[#8A99AF]">Daemon Ver</th>
                <th className="p-4 text-[9px] font-bold uppercase tracking-[0.2em] text-[#8A99AF]">Watch Dirs</th>
                <th className="p-4 text-[9px] font-bold uppercase tracking-[0.2em] text-[#8A99AF]">Last Telemetry</th>
                <th className="p-4 text-[9px] font-bold uppercase tracking-[0.2em] text-[#8A99AF] text-right">Actions</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-[#2E3A47]">
              {agents.length === 0 ? (
                <tr>
                  <td colSpan="7" className="p-8 text-center">
                    <div className="flex flex-col items-center justify-center text-[#8A99AF]">
                      <ShieldAlert size={24} className="mb-3 opacity-50" />
                      <p className="text-[10px] font-bold uppercase tracking-[0.2em]">No Agents Registered</p>
                      <p className="text-[9px] font-semibold text-[#8A99AF]/60 mt-1">Click "Deploy Node" to register a new agent</p>
                    </div>
                  </td>
                </tr>
              ) : agents.map((ag) => (
                <tr key={ag.id} className="hover:bg-[#1C2434]/50 transition-colors group">
                  <td className="p-4">
                    <p className="text-xs font-bold text-[#DEE4EE] uppercase">{ag.name}</p>
                    <p className="text-[9px] font-medium text-[#8A99AF] uppercase tracking-widest mt-0.5">{ag.id.substring(0,8)}</p>
                  </td>
                  <td className="p-4">
                    <div className={`inline-flex items-center gap-2 px-3 py-1 rounded-sm text-[9px] font-bold uppercase tracking-widest border ${
                      ag.status === 'online' ? 'bg-emerald-500/10 text-emerald-400 border-emerald-500/20' : 
                      ag.status === 'pending' ? 'bg-amber-500/10 text-amber-400 border-amber-500/20' :
                      'bg-[#1C2434] border-[#2E3A47] text-[#8A99AF]'
                    }`}>
                       <div className={`w-1.5 h-1.5 rounded-full ${
                         ag.status === 'online' ? 'bg-emerald-400 animate-pulse' : 
                         ag.status === 'pending' ? 'bg-amber-500' :
                         'bg-slate-400'
                       }`} />
                       {ag.status}
                    </div>
                  </td>
                  <td className="p-4">
                     <p className="text-[10px] font-bold text-[#8A99AF] uppercase tracking-widest">{ag.hostname || "UNKNOWN"}</p>
                     <p className="text-[9px] font-medium text-[#8A99AF] mt-0.5">{ag.ip || "N/A"}</p>
                  </td>
                  <td className="p-4 text-[10px] font-bold text-[#8A99AF] tracking-widest">{ag.version || "-"}</td>
                  <td className="p-4">
                     {ag.watch_dirs && ag.watch_dirs.length > 0 ? (
                       <div className="space-y-1">
                          {ag.watch_dirs.map((dir, i) => (
                            <div key={i} className="flex items-center gap-1.5 text-[9px] font-mono font-semibold text-[#8A99AF]">
                              <FolderOpen size={10} className="text-[#3C50E0] shrink-0" />
                              <span className="truncate max-w-[120px]">{dir}</span>
                            </div>
                          ))}
                       </div>
                     ) : (
                       <span className="text-[9px] font-bold text-[#8A99AF]/40 uppercase tracking-widest">—</span>
                     )}
                  </td>
                  <td className="p-4">
                     <div className="flex items-center gap-2 text-[#8A99AF]">
                       <Clock size={12} />
                       <span className="text-[10px] font-bold tracking-widest uppercase">{ag.last_heartbeat ? new Date(ag.last_heartbeat).toLocaleString() : "Never"}</span>
                     </div>
                  </td>
                  <td className="p-4 text-right">
                     <button onClick={() => deleteAgent(ag.id)} className="p-2 rounded-sm bg-red-500/10 text-red-400 hover:bg-red-500/20 transition-colors inline-block text-[10px] uppercase font-bold tracking-widest">
                        <Trash2 size={12} className="inline mr-1 -mt-0.5" /> Disconnect
                     </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>
    </div>
  );
}
