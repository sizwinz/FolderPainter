import { useCallback, useEffect, useState } from "react";
import { setWindowTheme } from "../lib/invoke";

export type ThemePreference = "light" | "dark" | "system";
export type ResolvedTheme = "light" | "dark";

const THEME_STORAGE_KEY = "folderpainter_theme";

function readSystemDark(): boolean {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
    return false;
  }
  return window.matchMedia("(prefers-color-scheme: dark)").matches;
}

export function normalizeThemePreference(raw?: string | null): ThemePreference {
  if (raw === "dark" || raw === "light" || raw === "system") return raw;
  return "light";
}

export function useTheme() {
  const [themePreference, setThemePreferenceState] = useState<ThemePreference>(() => {
    try {
      return normalizeThemePreference(localStorage.getItem(THEME_STORAGE_KEY));
    } catch {
      return "light";
    }
  });
  const [systemIsDark, setSystemIsDark] = useState<boolean>(readSystemDark);

  useEffect(() => {
    if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
      return;
    }
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const listener = (e: MediaQueryListEvent) => setSystemIsDark(e.matches);
    setSystemIsDark(mq.matches);
    mq.addEventListener("change", listener);
    return () => mq.removeEventListener("change", listener);
  }, []);

  const resolvedTheme: ResolvedTheme =
    themePreference === "system" ? (systemIsDark ? "dark" : "light") : themePreference;

  useEffect(() => {
    const root = window.document.documentElement;
    if (resolvedTheme === "dark") {
      root.classList.add("dark");
    } else {
      root.classList.remove("dark");
    }
    setWindowTheme(resolvedTheme);
  }, [resolvedTheme]);

  const setThemePreference = useCallback((next: ThemePreference) => {
    const normalized = normalizeThemePreference(next);
    setThemePreferenceState(normalized);
    try {
      localStorage.setItem(THEME_STORAGE_KEY, normalized);
    } catch {
      // Ignore storage persistence errors
    }
  }, []);

  const toggleTheme = useCallback(() => {
    setThemePreference(resolvedTheme === "dark" ? "light" : "dark");
  }, [resolvedTheme, setThemePreference]);

  return {
    theme: resolvedTheme,
    themePreference,
    setThemePreference,
    toggleTheme,
  };
}
