import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { zh } from "./zh";

export const SUPPORTED_LANGUAGES = [
  { code: "en", nativeName: "English", label: "English" },
  { code: "zh-CN", nativeName: "简体中文", label: "Simplified Chinese" },
  { code: "zh-TW", nativeName: "繁體中文", label: "Traditional Chinese" },
  { code: "ja", nativeName: "日本語", label: "Japanese" },
  { code: "ko", nativeName: "한국어", label: "Korean" },
  { code: "es", nativeName: "Español", label: "Spanish" },
  { code: "fr", nativeName: "Français", label: "French" },
  { code: "de", nativeName: "Deutsch", label: "German" },
  { code: "pt-BR", nativeName: "Português (Brasil)", label: "Portuguese (Brazil)" },
  { code: "ru", nativeName: "Русский", label: "Russian" },
] as const;

export type AppLanguage = (typeof SUPPORTED_LANGUAGES)[number]["code"];
export type TranslationDict = Record<string, string>;
export type TranslationValues = Record<string, string | number>;
export type TranslateFn = (message: string, values?: TranslationValues) => string;

const LANGUAGE_STORAGE_KEY = "folderpainter_language";

const dictionaryCache: Partial<Record<AppLanguage, TranslationDict>> = {
  "zh-CN": zh,
};

const inFlightLoads: Partial<Record<AppLanguage, Promise<TranslationDict>>> = {};

const LOCALE_LOADERS: Partial<Record<AppLanguage, () => Promise<TranslationDict>>> = {
  "zh-TW": () => import("./locales/zh-TW").then((m) => m.zhTW),
  ja: () => import("./locales/ja").then((m) => m.ja),
  ko: () => import("./locales/ko").then((m) => m.ko),
  es: () => import("./locales/es").then((m) => m.es),
  fr: () => import("./locales/fr").then((m) => m.fr),
  de: () => import("./locales/de").then((m) => m.de),
  "pt-BR": () => import("./locales/pt-BR").then((m) => m.ptBR),
  ru: () => import("./locales/ru").then((m) => m.ru),
};

export function loadLanguageDictionary(language: AppLanguage): Promise<TranslationDict> {
  if (language === "en") return Promise.resolve({});
  const cached = dictionaryCache[language];
  if (cached) return Promise.resolve(cached);
  const existing = inFlightLoads[language];
  if (existing) return existing;
  const loader = LOCALE_LOADERS[language];
  if (!loader) return Promise.resolve({});

  const promise = loader()
    .then((dict) => {
      dictionaryCache[language] = dict;
      delete inFlightLoads[language];
      return dict;
    })
    .catch((err) => {
      delete inFlightLoads[language];
      throw err;
    });
  inFlightLoads[language] = promise;
  return promise;
}

const LanguageContext = createContext<{
  language: AppLanguage;
  setLanguage: (language: AppLanguage) => void;
  t: TranslateFn;
  isLoadingLanguage: boolean;
} | null>(null);

export function normalizeLanguage(raw?: string | null): AppLanguage {
  if (!raw) return "en";
  const clean = raw.trim().toLowerCase().replace(/_/g, "-");
  if (
    clean === "zh-tw" ||
    clean === "zh-hk" ||
    clean === "zh-mo" ||
    clean.startsWith("zh-hant")
  ) {
    return "zh-TW";
  }
  if (
    clean === "zh" ||
    clean === "zh-cn" ||
    clean === "zh-sg" ||
    clean.startsWith("zh-hans")
  ) {
    return "zh-CN";
  }
  if (clean === "ja" || clean.startsWith("ja-")) return "ja";
  if (clean === "ko" || clean.startsWith("ko-")) return "ko";
  if (clean === "es" || clean.startsWith("es-")) return "es";
  if (clean === "fr" || clean.startsWith("fr-")) return "fr";
  if (clean === "de" || clean.startsWith("de-")) return "de";
  if (clean === "pt" || clean.startsWith("pt-")) return "pt-BR";
  if (clean === "ru" || clean.startsWith("ru-")) return "ru";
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
  values?: TranslationValues,
  customDict?: TranslationDict
): string {
  const dict = customDict ?? (language === "en" ? undefined : dictionaryCache[language]);
  const template = dict ? (dict[message] ?? message) : message;
  if (!values) return template;
  return Object.entries(values).reduce(
    (result, [key, value]) => result.split(`{${key}}`).join(String(value)),
    template
  );
}

export function LanguageProvider({ children }: { children: ReactNode }) {
  const [language, setLanguageState] = useState<AppLanguage>(readInitialLanguage);
  const [dictVersion, setDictVersion] = useState<number>(0);
  const [isLoadingLanguage, setIsLoadingLanguage] = useState<boolean>(
    () => language !== "en" && !dictionaryCache[language]
  );
  const activeLanguageRef = useRef<AppLanguage>(language);

  useEffect(() => {
    activeLanguageRef.current = language;
    document.documentElement.lang = language;
    if (language === "en" || dictionaryCache[language]) {
      setIsLoadingLanguage(false);
      return;
    }

    let cancelled = false;
    setIsLoadingLanguage(true);
    loadLanguageDictionary(language)
      .then(() => {
        if (!cancelled && activeLanguageRef.current === language) {
          setDictVersion((v) => v + 1);
          setIsLoadingLanguage(false);
        }
      })
      .catch(() => {
        if (!cancelled && activeLanguageRef.current === language) {
          setIsLoadingLanguage(false);
        }
      });

    return () => {
      cancelled = true;
    };
  }, [language]);

  const setLanguage = useCallback((next: AppLanguage) => {
    const normalized = normalizeLanguage(next);
    activeLanguageRef.current = normalized;
    setLanguageState(normalized);
    if (normalized !== "en" && !dictionaryCache[normalized]) {
      setIsLoadingLanguage(true);
    }
    try {
      localStorage.setItem(LANGUAGE_STORAGE_KEY, normalized);
    } catch {
      // Ignore storage write errors cleanly
    }
  }, []);

  const value = useMemo(() => {
    const activeDict = language === "en" ? undefined : dictionaryCache[language];
    return {
      language,
      setLanguage,
      isLoadingLanguage,
      t: (message: string, values?: TranslationValues) =>
        formatTranslation(language, message, values, activeDict),
    };
  }, [language, setLanguage, isLoadingLanguage, dictVersion]);

  return <LanguageContext.Provider value={value}>{children}</LanguageContext.Provider>;
}

export function useLanguage() {
  const ctx = useContext(LanguageContext);
  if (ctx) return ctx;
  return {
    language: "en" as AppLanguage,
    setLanguage: () => {},
    isLoadingLanguage: false,
    t: (message: string, values?: TranslationValues) =>
      formatTranslation("en", message, values),
  };
}
