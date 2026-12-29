import React, { useState, useEffect } from "react";
import { FileCode2, Save, Trash2, Plus, Edit, ShieldCheck, ShieldOff } from "lucide-react";
import { wsApi } from "../../lib/webshield_api";

export function RulesTab() {
  const [rules, setRules] = useState([]);
  const [loadFailed, setLoadFailed] = useState(false);
  const [loading, setLoading] = useState(true);
  const [showEditor, setShowEditor] = useState(false);
  const [editingId, setEditingId] = useState(null);
  const [formData, setFormData] = useState({ name: "", category: "webshell", content: "" });

  useEffect(() => {
    fetchRules();
  }, []);

  const fetchRules = async () => {
    try {
      const data = await wsApi.getRules();
      setRules(data);
      setLoadFailed(false);
    } catch {
      setLoadFailed(true);
    } finally {
      setLoading(false); 
    }
  };

  const handleSave = async (e) => {
    e.preventDefault();
    try {
      if (editingId) {
        await wsApi.updateRule(editingId, formData);
      } else {
        await wsApi.createRule(formData);
      }
      setFormData({ name: "", category: "webshell", content: "" });
      setShowEditor(false);
      setEditingId(null);
      fetchRules();
    } catch (e) {
      alert("Error: " + e.message);
    }
  };

  const handleEdit = (rule) => {
    setFormData({ name: rule.name, category: rule.category, content: rule.content });
    setEditingId(rule.id);
    setShowEditor(true);
  };

  const handleToggle = async (rule) => {
    try {
      await wsApi.updateRule(rule.id, { is_active: !rule.is_active });
      setRules(rules.map(r => r.id === rule.id ? { ...r, is_active: !r.is_active } : r));
    } catch (e) {
      alert("Toggle failed: " + e.message);
    }
  };

  const handleDelete = async (id) => {
    if (!window.confirm("Delete this YARA rule globally?")) return;
    try {
      await wsApi.deleteRule(id);
      setRules(rules.filter(r => r.id !== id));
    } catch (e) {
      alert("Error: " + e.message);
    }
  };

  if (loading) return <div className="text-center py-10 animate-pulse text-[#8A99AF] text-[10px] uppercase tracking-widest font-bold">Loading Signature DB...</div>;

  return (
    <div className="space-y-6 text-[#DEE4EE]">
      <div className="flex items-center justify-between">
        <h3 className="text-sm font-bold uppercase tracking-widest text-[#DEE4EE] flex items-center gap-3">
           <FileCode2 size={18} className="text-red-500" /> Signatures Database
        </h3>
        {!showEditor && (
          <button onClick={() => { setEditingId(null); setShowEditor(true); setFormData({ name: "", category: "webshell", content: "" }); }} className="flex items-center gap-2 px-4 py-2 bg-red-500 hover:bg-red-600 text-white rounded-sm text-[10px] font-bold uppercase tracking-widest transition-colors shadow-lg shadow-red-500/10">
            <Plus size={14} /> Inject New Rule
          </button>
        )}
      </div>

      {showEditor && (
        <form onSubmit={handleSave} className="bg-[#24303F] border border-[#2E3A47] p-6 rounded-sm space-y-4 animate-in fade-in slide-in-from-top-4">
          <div className="flex items-center justify-between">
             <h4 className="text-[10px] font-bold uppercase tracking-[0.2em] text-red-500">Rule Injection Pipeline</h4>
             <button type="button" onClick={() => setShowEditor(false)} className="text-[#8A99AF] hover:text-[#DEE4EE] text-[10px] font-bold uppercase transition-colors">Cancel</button>
          </div>
          <div className="grid grid-cols-2 gap-4">
            <input required placeholder="Rule Name (e.g. Detect_Webshell_PHP)" value={formData.name} onChange={(e) => setFormData({...formData, name: e.target.value})} className="bg-[#1C2434] border border-[#2E3A47] rounded-sm px-4 py-3 text-xs font-bold text-[#DEE4EE] placeholder-[#8A99AF] outline-none focus:border-red-500 transition-colors" />
            <select value={formData.category} onChange={(e) => setFormData({...formData, category: e.target.value})} className="bg-[#1C2434] border border-[#2E3A47] rounded-sm px-4 py-3 text-xs font-bold text-[#DEE4EE] outline-none focus:border-red-500 appearance-none transition-colors">
              <option value="webshell" className="bg-[#24303F]">WEBSHELL</option>
              <option value="backdoor" className="bg-[#24303F]">BACKDOOR</option>
              <option value="gambling" className="bg-[#24303F]">GAMBLING (JUDI ONLINE)</option>
              <option value="generic" className="bg-[#24303F]">GENERIC</option>
            </select>
          </div>
          <textarea required placeholder={"rule Example {\n  strings:\n    $a = \"eval(base64_decode\"\n  condition:\n    $a\n}"} value={formData.content} onChange={(e) => setFormData({...formData, content: e.target.value})} className="w-full h-48 bg-[#1C2434] border border-[#2E3A47] rounded-sm px-4 py-3 text-xs font-mono text-emerald-400 outline-none focus:border-red-500 custom-scrollbar transition-colors" />
          <button type="submit" className="w-full py-4 bg-red-500 hover:bg-red-600 rounded-sm text-white text-[10px] font-bold uppercase tracking-[0.2em] flex items-center justify-center gap-2 transition-all">
            <Save size={16} /> Deploy Signature to Fleet
          </button>
        </form>
      )}

      <div className="grid gap-4">
        {loadFailed && (
          <div role="alert" className="p-4 text-center text-sm text-amber-400">Unable to refresh YARA signatures.</div>
        )}
        {!loadFailed && rules.length === 0 ? (
          <div className="text-center p-10 border border-dashed border-[#2E3A47] bg-[#24303F] rounded-sm text-[#8A99AF] text-[10px] font-bold uppercase tracking-widest">
            No YARA Signatures Defined in Registry
          </div>
        ) : rules.map((r) => (
          <div key={r.id} className="bg-[#24303F] border border-[#2E3A47] p-6 rounded-sm flex flex-col md:flex-row gap-6 hover:border-red-500/20 transition-colors">
            <div className="flex-1">
               <div className="flex items-center gap-3 mb-2">
                 <h4 className="text-sm font-bold text-[#DEE4EE]">{r.name}</h4>
                 <span className="px-2 py-0.5 rounded-sm bg-red-500/10 border border-red-500/20 text-red-400 text-[8px] font-bold uppercase tracking-widest">{r.category}</span>
                 <span className="px-2 py-0.5 rounded-sm bg-[#1C2434] border border-[#2E3A47] text-[#8A99AF] text-[8px] font-bold uppercase tracking-widest">v{r.version}</span>
               </div>
               <p className="text-[9px] font-bold text-[#8A99AF] uppercase tracking-widest mb-4">Last Updated: {new Date(r.updated_at).toLocaleString()}</p>
               <pre className="text-[10px] font-mono text-emerald-400 bg-[#1C2434] p-4 rounded-sm overflow-x-auto border border-[#2E3A47] custom-scrollbar">
                 {r.content}
               </pre>
            </div>
            <div className="flex flex-row md:flex-col gap-2 justify-end md:justify-start">
              <button onClick={() => handleToggle(r)} className={`p-3 rounded-sm border transition-colors ${r.is_active ? 'bg-emerald-500/10 text-emerald-400 border-emerald-500/20 hover:bg-emerald-500/20' : 'bg-[#1C2434] text-[#8A99AF] border-[#2E3A47] hover:bg-slate-500/10'}`} title={r.is_active ? 'Deactivate' : 'Activate'}>
                {r.is_active ? <ShieldCheck size={16} /> : <ShieldOff size={16} />}
              </button>
              <button onClick={() => handleEdit(r)} className="p-3 bg-[#1C2434] border border-[#2E3A47] hover:bg-red-500/10 hover:text-red-400 text-[#8A99AF] rounded-sm transition-colors" title="Edit">
                <Edit size={16} />
              </button>
              <button onClick={() => handleDelete(r.id)} className="p-3 bg-red-500/10 border border-red-500/20 hover:bg-red-500/20 text-red-500 rounded-sm transition-colors" title="Delete">
                <Trash2 size={16} />
              </button>
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}
