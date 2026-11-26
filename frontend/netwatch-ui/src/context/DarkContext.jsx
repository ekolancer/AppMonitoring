import React, { createContext, useContext, useEffect } from "react";

export const DarkCtx = React.createContext(true);
export const useDark = () => React.useContext(DarkCtx);

export const APP_LOGO = "/logo.png";

// Injects basic global overrides if needed, but mostly relies on index.css now
export function injectGlobalStyles() {
  // Ensure the body has the correct font from our tailwind config
  document.documentElement.style.setProperty("font-family", "'Inter', sans-serif");
  document.body.style.fontFamily = "'Inter', sans-serif";

  const styleId = "glass-overrides";
  if (document.getElementById(styleId)) return;

  const s = document.createElement("style");
  s.id = styleId;
  s.textContent = `
    @keyframes fadeInUp {
      from { opacity: 0; transform: translateY(10px); }
      to   { opacity: 1; transform: translateY(0); }
    }
    .animate-fadeInUp { animation: fadeInUp 0.35s ease both; }
    
    /* Better scrollbar for glass theme */
    ::-webkit-scrollbar { width: 6px; height: 6px; }
    ::-webkit-scrollbar-track { background: transparent; }
    ::-webkit-scrollbar-thumb { background: rgba(255, 255, 255, 0.1); border-radius: 10px; }
    ::-webkit-scrollbar-thumb:hover { background: rgba(255, 255, 255, 0.2); }
  `;
  document.head.appendChild(s);
}
