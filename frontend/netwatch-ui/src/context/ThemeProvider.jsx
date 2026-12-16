import { createContext, useContext, useEffect, useState } from "react";

const ThemeContext = createContext(null);
function savedTheme() {
  try { return localStorage.getItem("nw-theme") === "light" ? "light" : "dark"; }
  catch { return "dark"; }
}
export function ThemeProvider({ children }) {
  const [theme, setTheme] = useState(savedTheme);
  useEffect(() => {
    const root = document.documentElement;
    root.classList.add("theme-changing");
    root.dataset.theme = theme;
    root.classList.toggle("dark", theme === "dark");
    root.style.colorScheme = theme;
    let nextFrame;
    const frame = requestAnimationFrame(() => { nextFrame = requestAnimationFrame(() => root.classList.remove("theme-changing")); });
    try { localStorage.setItem("nw-theme", theme); } catch { /* Theme still works without storage. */ }
    return () => { cancelAnimationFrame(frame); if (nextFrame) cancelAnimationFrame(nextFrame); root.classList.remove("theme-changing"); };
  }, [theme]);
  return <ThemeContext.Provider value={{ theme, setTheme, toggleTheme: () => setTheme(value => value === "dark" ? "light" : "dark") }}>{children}</ThemeContext.Provider>;
}
// eslint-disable-next-line react-refresh/only-export-components
export function useTheme() { return useContext(ThemeContext); }
