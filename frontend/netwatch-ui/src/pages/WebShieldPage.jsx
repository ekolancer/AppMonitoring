import React, { useState } from "react";
import {
  ShieldAlert,
  Server,
  FileCode2,
  Activity,
  LayoutDashboard,
  Globe,
  FileDown
} from "lucide-react";
import { cn } from "@/lib/utils";

// Sub-components
import { OverviewTab } from "./webshield/OverviewTab";
import { AgentsTab } from "./webshield/AgentsTab";
import { ResultsTab } from "./webshield/ResultsTab";
import { RulesTab } from "./webshield/RulesTab";
import { BlackboxTab } from "./webshield/BlackboxTab";
import { ReportsTab } from "./webshield/ReportsTab";

const TABS = [
  { id: "overview", icon: LayoutDashboard, label: "Dashboard overview" },
  { id: "agents", icon: Server, label: "Agent Nodes" },
  { id: "results", icon: ShieldAlert, label: "Threat Events" },
  { id: "rules", icon: FileCode2, label: "YARA Engine Rules" },
  { id: "blackbox", icon: Globe, label: "External Audit" },
  { id: "reports", icon: FileDown, label: "Evidence Export" },
];

export function WebShieldPage({ lang }) {
  const [activeTab, setActiveTab] = useState("overview");

  return (
    <div className="h-full flex flex-col pt-6 px-4 md:px-8 max-w-7xl mx-auto overflow-hidden animate-in fade-in duration-500">
      <div className="mb-8 flex items-end justify-between flex-shrink-0">
        <div>
          <h1 className="text-2xl font-bold text-[#DEE4EE] tracking-tight leading-none mb-2">
            WEBSHIELD <span className="text-red-500">AGENT</span>
          </h1>
          <p className="text-xs font-bold text-[#8A99AF] uppercase tracking-[0.2em] max-w-md">
            Automated Security Detection.
          </p>
        </div>
      </div>

      <div className="flex bg-[#1C2434] border border-[#2E3A47] p-1 rounded-sm mb-6 relative z-10 w-max overflow-x-auto custom-scrollbar flex-shrink-0">
        {TABS.map((tab) => {
          const active = activeTab === tab.id;
          const Icon = tab.icon;
          return (
            <button
              key={tab.id}
              onClick={() => setActiveTab(tab.id)}
              className={cn(
                "relative flex items-center gap-2 px-4 py-2 rounded-sm text-[10px] font-bold uppercase tracking-wider transition-all duration-300 group",
                active ? "text-white" : "text-[#8A99AF] hover:text-[#DEE4EE]"
              )}
            >
              {active && (
                <div className="absolute inset-0 bg-red-500/10 border border-red-500/20 rounded-sm" />
              )}
              <Icon size={16} className={cn("relative z-10", active ? "text-red-400" : "group-hover:text-red-500")} />
              <span className="relative z-10">{tab.label}</span>
            </button>
          );
        })}
      </div>

      <div className="flex-1 overflow-y-auto custom-scrollbar pb-10 relative z-20">
        {activeTab === "overview" && <OverviewTab lang={lang} onNavigate={setActiveTab} />}
        {activeTab === "agents" && <AgentsTab lang={lang} />}
        {activeTab === "results" && <ResultsTab lang={lang} />}
        {activeTab === "rules" && <RulesTab lang={lang} />}
        {activeTab === "blackbox" && <BlackboxTab lang={lang} />}
        {activeTab === "reports" && <ReportsTab lang={lang} />}
      </div>
    </div>
  );
}
