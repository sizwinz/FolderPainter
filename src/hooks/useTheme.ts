import { useEffect, useState } from "react";
import { setWindowTheme } from "../lib/invoke";

export type Theme = "dark" | "light";
export type ThemePreference = Theme | "system";

export function useTheme() {
  const [preference, setPreference] = useState<ThemePreference>(() => {
    const saved = localStorage.getItem("folderpainter_theme");
    if (saved === "dark" || saved === "light") {
      return saved;
    }
    return "system";
  });
  const [systemDark, setSystemDark] = useState(() => matchMedia("(prefers-color-scheme: dark)").matches);
  const theme = preference === "system" ? (systemDark ? "dark" : "light") : preference;

  useEffect(() => {
    const media = matchMedia("(prefers-color-scheme: dark)");
    const update = () => setSystemDark(media.matches);
    media.addEventListener("change", update);
    update();
    return () => media.removeEventListener("change", update);
  }, []);

  useEffect(() => {
    const root = document.documentElement;
    if (theme === "dark") {
      root.classList.add("dark");
    } else {
      root.classList.remove("dark");
    }
    root.style.colorScheme = theme;
    void setWindowTheme(theme).catch((error) => console.error("Could not set the window theme:", error));
  }, [theme]);

  useEffect(() => { localStorage.setItem("folderpainter_theme", preference); }, [preference]);

  return { preference, setPreference };
}
