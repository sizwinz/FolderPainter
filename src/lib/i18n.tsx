import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import { zh } from "./zh";

export type AppLanguage = "en" | "zh-CN";
export type TranslationValues = Record<string, string | number>;
export type TranslateFn = (message: string, values?: TranslationValues) => string;

const LANGUAGE_STORAGE_KEY = "folderpainter_language";

const LanguageContext = createContext<{
  language: AppLanguage;
  setLanguage: (language: AppLanguage) => void;
  t: TranslateFn;
} | null>(null);

export function normalizeLanguage(raw?: string | null): AppLanguage {
  if (!raw) return "en";
  const clean = raw.trim().toLowerCase();
  if (clean === "zh" || clean === "zh-cn" || clean.startsWith("zh-hans")) {
    return "zh-CN";
  }
  return "en";
}

function readInitialLanguage(): AppLanguage {
  try {
    const saved = localStorage.getItem(LANGUAGE_STORAGE_KEY);
    if (saved) return normalizeLanguage(saved);
  } catch {
    // Ignore storage read failures during headless/test execution
  }
  return "en";
}

export function formatTranslation(
  language: AppLanguage,
  message: string,
  values?: TranslationValues
): string {
  const template = language === "zh-CN" ? (zh[message] ?? message) : message;
  if (!values) return template;
  return Object.entries(values).reduce(
    (result, [key, value]) => result.split(`{${key}}`).join(String(value)),
    template
  );
}

export function LanguageProvider({ children }: { children: ReactNode }) {
  const [language, setLanguageState] = useState<AppLanguage>(readInitialLanguage);

  const setLanguage = useCallback((next: AppLanguage) => {
    const normalized = normalizeLanguage(next);
    setLanguageState(normalized);
    try {
      localStorage.setItem(LANGUAGE_STORAGE_KEY, normalized);
    } catch {
      // Ignore storage write errors cleanly
    }
  }, []);

  useEffect(() => {
    document.documentElement.lang = language;
  }, [language]);

  const value = useMemo(
    () => ({
      language,
      setLanguage,
      t: (message: string, values?: TranslationValues) =>
        formatTranslation(language, message, values),
    }),
    [language, setLanguage]
  );

  return <LanguageContext.Provider value={value}>{children}</LanguageContext.Provider>;
}

export function useLanguage() {
  const ctx = useContext(LanguageContext);
  if (ctx) return ctx;
  return {
    language: "en" as AppLanguage,
    setLanguage: () => {},
    t: (message: string, values?: TranslationValues) =>
      formatTranslation("en", message, values),
  };
}
