import { Moon, Sun } from "lucide-react";
import { useTheme } from "../context/ThemeProvider";

export function ThemeToggle({ lang = "EN", segmented = false }) {
  const { theme, setTheme, toggleTheme } = useTheme();
  const id = lang === "ID";
  const label = id ? (theme === "dark" ? "Gunakan tema terang" : "Gunakan tema gelap") : (theme === "dark" ? "Use light theme" : "Use dark theme");
  if (!segmented) return <button type="button" className="shell-control" onClick={toggleTheme} aria-label={label} title={label}>
    {theme === "dark" ? <Sun size={18} aria-hidden="true" /> : <Moon size={18} aria-hidden="true" />}
  </button>;
  return <>
    <div className="shell-theme-segment" role="group" aria-label={id ? "Tema tampilan" : "Appearance"}>
      {[["light", Sun, id ? "Tema terang" : "Light theme"], ["dark", Moon, id ? "Tema gelap" : "Dark theme"]].map(([value, Icon, name]) => <button key={value} type="button" aria-label={name} title={name} aria-pressed={theme === value} onClick={() => setTheme(value)}><Icon size={16} aria-hidden="true" /></button>)}
    </div>
    <button type="button" className="shell-control shell-theme-compact" onClick={toggleTheme} aria-label={label} title={label}>{theme === "dark" ? <Sun size={18} /> : <Moon size={18} />}</button>
  </>;
}
