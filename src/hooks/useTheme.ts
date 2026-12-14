import { useCallback, useEffect, useState } from "react";
import { setWindowTheme } from "../lib/invoke";

export type ThemePreference = "light" | "dark" | "system";
export type ResolvedTheme = "light" | "dark";

export const THEME_STORAGE_KEY = "folderpainter_theme";

function readSystemDark(): boolean {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
    return false;
  }
  return window.matchMedia("(prefers-color-scheme: dark)").matches;
}

export function normalizeThemePreference(raw?: string | null): ThemePreference {
  const normalized = raw?.trim().toLowerCase();
  if (normalized === "dark" || normalized === "light" || normalized === "system") {
    return normalized;
  }
  return "light";
}

export function readStoredThemePreference(): ThemePreference | null {
  try {
    const raw = localStorage.getItem(THEME_STORAGE_KEY);
    if (raw === null) return null;
    const normalized = raw.trim().toLowerCase();
    if (normalized === "dark" || normalized === "light" || normalized === "system") {
      return normalized;
    }
    return null;
  } catch {
    return null;
  }
}

export function useTheme() {
  const [themePreference, setThemePreferenceState] = useState<ThemePreference>(
    () => readStoredThemePreference() ?? "light"
  );
  const [previewPreference, setPreviewPreference] = useState<ThemePreference | null>(null);
  const [systemIsDark, setSystemIsDark] = useState<boolean>(readSystemDark);

  useEffect(() => {
    if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
      return;
    }
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const listener = (e: MediaQueryListEvent) => setSystemIsDark(e.matches);
    setSystemIsDark(mq.matches);
    if (typeof mq.addEventListener === "function") {
      mq.addEventListener("change", listener);
      return () => mq.removeEventListener("change", listener);
    }
    if (typeof mq.addListener === "function") {
      mq.addListener(listener);
      return () => mq.removeListener(listener);
    }
    return undefined;
  }, []);

  useEffect(() => {
    if (typeof window === "undefined") {
      return;
    }
    const handleStorage = (e: StorageEvent) => {
      if (e.key === THEME_STORAGE_KEY || e.key === null) {
        setThemePreferenceState(readStoredThemePreference() ?? "light");
      }
    };
    window.addEventListener("storage", handleStorage);
    return () => window.removeEventListener("storage", handleStorage);
  }, []);

  const effectivePreference: ThemePreference = previewPreference ?? themePreference;
  const resolvedTheme: ResolvedTheme =
    effectivePreference === "system" ? (systemIsDark ? "dark" : "light") : effectivePreference;

  useEffect(() => {
    const root = window.document.documentElement;
    root.classList.toggle("dark", resolvedTheme === "dark");
    root.dataset.theme = resolvedTheme;
    root.style.colorScheme = resolvedTheme;

    const meta = document.querySelector('meta[name="color-scheme"]');
    if (meta) {
      meta.setAttribute("content", resolvedTheme);
    }

    const nativeArg = effectivePreference === "system" ? "system" : resolvedTheme;
    void setWindowTheme(nativeArg);
  }, [effectivePreference, resolvedTheme]);

  const setThemePreference = useCallback((next: ThemePreference): ThemePreference => {
    const normalized = normalizeThemePreference(next);
    setPreviewPreference(null);
    setThemePreferenceState(normalized);
    try {
      localStorage.setItem(THEME_STORAGE_KEY, normalized);
    } catch {
      // Ignore storage persistence errors
    }
    return normalized;
  }, []);

  const previewThemePreference = useCallback((next: ThemePreference) => {
    setPreviewPreference(normalizeThemePreference(next));
  }, []);

  const clearThemePreview = useCallback(() => {
    setPreviewPreference(null);
  }, []);

  const toggleTheme = useCallback((): ThemePreference => {
    const next: ThemePreference = resolvedTheme === "dark" ? "light" : "dark";
    return setThemePreference(next);
  }, [resolvedTheme, setThemePreference]);

  return {
    theme: resolvedTheme,
    themePreference,
    setThemePreference,
    previewThemePreference,
    clearThemePreview,
    toggleTheme,
  };
}
