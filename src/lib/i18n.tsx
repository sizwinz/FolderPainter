import { createContext, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import { zh } from "./zh";

type Language = "en" | "zh-CN";
type Values = Record<string, string | number>;
type Translate = (message: string, values?: Values) => string;

const LanguageContext = createContext<{
  language: Language;
  setLanguage: (language: Language) => void;
  t: Translate;
} | null>(null);

export function LanguageProvider({ children }: { children: ReactNode }) {
  const [language, setLanguage] = useState<Language>(() => {
    const stored = localStorage.getItem("folderpainter.language");
    if (stored === "en" || stored === "zh-CN") return stored;
    return /^zh(?:-|$)/i.test(navigator.language) ? "zh-CN" : "en";
  });

  useEffect(() => {
    document.documentElement.lang = language;
    localStorage.setItem("folderpainter.language", language);
  }, [language]);

  const value = useMemo(() => ({
    language,
    setLanguage,
    t: (message: string, values?: Values) => {
      const localized = language === "zh-CN" ? (zh[message] ?? message) : message;
      return values ? localized.replace(/\{(\w+)\}/g, (match, key: string) => String(values[key] ?? match)) : localized;
    },
  }), [language]);
  return <LanguageContext.Provider value={value}>{children}</LanguageContext.Provider>;
}

export function useLanguage() {
  const context = useContext(LanguageContext);
  if (!context) throw new Error("LanguageProvider is required");
  return context;
}
