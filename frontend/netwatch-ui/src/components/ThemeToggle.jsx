import { Moon, Sun } from "lucide-react";
import { useTheme } from "../context/ThemeProvider";

export function ThemeToggle({ lang = "EN" }) {
  const { theme, toggleTheme } = useTheme();
  const label = lang === "ID" ? (theme === "dark" ? "Gunakan tema terang" : "Gunakan tema gelap") : (theme === "dark" ? "Use light theme" : "Use dark theme");
  return <button type="button" className="nw-btn-ghost min-h-10 min-w-10 p-2" onClick={toggleTheme} aria-label={label} title={label}>
    {theme === "dark" ? <Sun size={18} aria-hidden="true" /> : <Moon size={18} aria-hidden="true" />}
  </button>;
}
