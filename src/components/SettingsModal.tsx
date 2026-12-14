import { useCallback, useEffect, useRef, useState } from "react";
import {
  Accessibility,
  ArrowDownCircle,
  CheckCircle2,
  Database,
  Globe,
  Keyboard,
  Languages,
  Loader2,
  Monitor,
  Moon,
  MousePointerClick,
  RefreshCw,
  Save,
  ShieldCheck,
  Sliders,
  Sun,
  Trash2,
  X,
} from "lucide-react";
import {
  getPortableStatus,
  libraryClearDisposableCache,
  libraryGetCacheStats,
  libraryGetSettings,
  librarySaveSettings,
} from "../lib/invoke";
import {
  SUPPORTED_LANGUAGES,
  normalizeLanguage,
  useLanguage,
  type AppLanguage,
} from "../lib/i18n";
import { normalizeThemePreference, type ThemePreference } from "../hooks/useTheme";
import { clearMemoryIconCache } from "./CachedIconImage";
import { Modal } from "./Modal";
import type {
  CacheClearReport,
  LibrarySettings,
  PortableStatusInfo,
} from "../lib/types";
import type { StatusMessage } from "../hooks/useFolderIcon";
import type { UpdateStatus } from "../hooks/useUpdater";

interface SettingsModalProps {
  isOpen: boolean;
  onClose: () => void;
  themePreference: ThemePreference;
  onChangeThemePreference: (theme: ThemePreference) => void;
  onCommitThemePreference?: (theme: ThemePreference) => void;
  onClearThemePreview?: () => void;
  onSettingsChanged: (settings: LibrarySettings) => void;
  onOpenContextMenuModal: () => void;
  contextMenuActive: boolean | null;
  updateStatus: UpdateStatus;
  onCheckUpdatesNow: () => void;
  onShowStatus: (msg: StatusMessage) => void;
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export function SettingsModal({
  isOpen,
  onClose,
  themePreference,
  onChangeThemePreference,
  onCommitThemePreference,
  onClearThemePreview,
  onSettingsChanged,
  onOpenContextMenuModal,
  contextMenuActive,
  updateStatus,
  onCheckUpdatesNow,
  onShowStatus,
}: SettingsModalProps) {
  const { language, setLanguage, t } = useLanguage();
  const [draft, setDraft] = useState<LibrarySettings | null>(null);
  const [cacheStats, setCacheStats] = useState<CacheClearReport | null>(null);
  const [portableStatus, setPortableStatus] = useState<PortableStatusInfo | null>(null);
  const [isLoading, setIsLoading] = useState(false);
  const [isSaving, setIsSaving] = useState(false);
  const [isClearingCache, setIsClearingCache] = useState(false);
  const [confirmClearCache, setConfirmClearCache] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const initialThemeRef = useRef<ThemePreference>(themePreference);
  const initialLanguageRef = useRef<AppLanguage>(language);

  useEffect(() => {
    if (!isOpen) return;
    let active = true;
    initialThemeRef.current = themePreference;
    initialLanguageRef.current = language;
    setConfirmClearCache(false);
    setIsLoading(true);
    setError(null);

    Promise.all([libraryGetSettings(), libraryGetCacheStats(), getPortableStatus()])
      .then(([settingsRes, statsRes, portableRes]) => {
        if (!active) return;
        setPortableStatus(portableRes);
        setDraft({
          ...settingsRes,
          language: normalizeLanguage(settingsRes.language ?? initialLanguageRef.current),
          theme: normalizeThemePreference(initialThemeRef.current),
          auto_check_updates: settingsRes.auto_check_updates ?? true,
          confirm_before_destructive: settingsRes.confirm_before_destructive ?? true,
          default_import_recursive: settingsRes.default_import_recursive ?? false,
          default_skip_duplicates: settingsRes.default_skip_duplicates ?? true,
          reduced_motion: settingsRes.reduced_motion ?? false,
          high_contrast_focus: settingsRes.high_contrast_focus ?? false,
          hide_legacy_discovery_banner: settingsRes.hide_legacy_discovery_banner ?? false,
        });
        setCacheStats(statsRes);
      })
      .catch((err: unknown) => {
        if (active) {
          setError(typeof err === "string" ? err : "Failed loading settings.");
        }
      })
      .finally(() => {
        if (active) setIsLoading(false);
      });

    return () => {
      active = false;
    };
    // Intentionally fetch only when opening modal so mid-edit theme/language previews never reset unsaved toggles.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [isOpen]);

  const handleCancel = useCallback(() => {
    setConfirmClearCache(false);
    if (onClearThemePreview) {
      onClearThemePreview();
    } else {
      onChangeThemePreference(initialThemeRef.current);
    }
    setLanguage(initialLanguageRef.current);
    onClose();
  }, [onChangeThemePreference, onClearThemePreview, onClose, setLanguage]);

  const handleSave = async () => {
    if (!draft) return;
    setIsSaving(true);
    setError(null);
    try {
      const nextLang = normalizeLanguage(draft.language);
      const nextTheme = normalizeThemePreference(draft.theme);
      const payload: LibrarySettings = {
        ...draft,
        language: nextLang,
        theme: nextTheme,
      };
      await librarySaveSettings(payload);
      initialLanguageRef.current = nextLang;
      initialThemeRef.current = nextTheme;
      setLanguage(nextLang);
      if (onCommitThemePreference) {
        onCommitThemePreference(nextTheme);
      } else {
        onChangeThemePreference(nextTheme);
      }
      onSettingsChanged(payload);
      onShowStatus({ text: t("Settings saved."), type: "success" });
      onClose();
    } catch (err: unknown) {
      setError(typeof err === "string" ? err : "Failed saving settings.");
    } finally {
      setIsSaving(false);
    }
  };

  const executeClearCache = async () => {
    setIsClearingCache(true);
    setConfirmClearCache(false);
    setError(null);
    try {
      const [report] = await Promise.all([
        libraryClearDisposableCache(),
        clearMemoryIconCache(),
      ]);
      setCacheStats({
        removed_bytes: 0,
        removed_files: 0,
        preserved_library_assets: report.preserved_library_assets,
      });
      onShowStatus({
        text: `Cleared ${report.removed_files} cached files (${formatBytes(
          report.removed_bytes
        )}). ${report.preserved_library_assets} permanent library assets were untouched.`,
        type: "info",
      });
    } catch (err: unknown) {
      setError(typeof err === "string" ? err : "Could not clear icon cache.");
    } finally {
      setIsClearingCache(false);
    }
  };

  const handleClearCacheClick = () => {
    if (draft?.confirm_before_destructive ?? true) {
      setConfirmClearCache(true);
    } else {
      void executeClearCache();
    }
  };

  return (
    <Modal
      isOpen={isOpen}
      onClose={handleCancel}
      canClose={!isSaving}
      labelledBy="settings-modal-title"
      maxWidthClass="max-w-2xl"
      panelClassName="overflow-hidden flex flex-col max-h-[88vh]"
    >
      {/* Modal Header */}
        <div className="px-5 py-4 border-b border-zinc-200 dark:border-zinc-800 flex items-center justify-between shrink-0">
          <div className="flex items-center gap-2.5">
            <div className="w-8 h-8 rounded-xl bg-blue-500/10 text-blue-600 dark:text-blue-400 flex items-center justify-center">
              <Sliders className="w-4 h-4" />
            </div>
            <div>
              <h2
                id="settings-modal-title"
                className="text-sm font-bold text-zinc-900 dark:text-zinc-100"
              >
                {t("Settings")}
              </h2>
              <p className="text-[11px] text-zinc-500 dark:text-zinc-400">
                {t("Configure FolderPainter theme, language, online providers, updates, cache, and accessibility.")}
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={handleCancel}
            aria-label={t("Close")}
            className="p-1.5 rounded-lg text-zinc-400 hover:text-zinc-700 dark:hover:text-zinc-200 hover:bg-zinc-100 dark:hover:bg-zinc-800 transition-colors cursor-pointer"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Body */}
        <div className="p-5 overflow-y-auto space-y-5 flex-1">
          {error && (
            <div className="p-3 rounded-xl bg-rose-50 dark:bg-rose-950/40 border border-rose-200 dark:border-rose-800 text-xs text-rose-800 dark:text-rose-200">
              {error}
            </div>
          )}

          {isLoading || !draft ? (
            <div className="py-12 flex items-center justify-center gap-2 text-xs text-zinc-500">
              <Loader2 className="w-4 h-4 animate-spin" />
              <span>{t("Preparing...")}</span>
            </div>
          ) : (
            <>
              {portableStatus?.is_portable && (
                <section className="rounded-xl border border-indigo-200 dark:border-indigo-800/70 bg-indigo-50/70 dark:bg-indigo-950/30 p-3.5 space-y-1 text-xs">
                  <div className="flex items-center justify-between gap-2">
                    <span className="font-bold text-indigo-800 dark:text-indigo-200">
                      {t("Portable Mode")}
                    </span>
                    <span className="px-2 py-0.5 rounded-full bg-indigo-600/10 text-indigo-700 dark:text-indigo-300 text-[10px] font-semibold">
                      INI
                    </span>
                  </div>
                  <p className="text-[11px] text-indigo-700/90 dark:text-indigo-300/90">
                    {t("Preferences and app data are stored alongside the executable instead of AppData.")}
                  </p>
                  {portableStatus.ini_path && (
                    <div className="text-[11px] font-mono text-indigo-900 dark:text-indigo-100 break-all bg-white/70 dark:bg-zinc-900/60 px-2 py-1 rounded border border-indigo-200/70 dark:border-indigo-800/60">
                      {portableStatus.ini_path}
                    </div>
                  )}
                </section>
              )}

              {/* Appearance & Language */}
              <section className="rounded-xl border border-zinc-200 dark:border-zinc-800 p-4 space-y-3 bg-zinc-50/60 dark:bg-zinc-950/40">
                <h3 className="text-xs font-bold uppercase tracking-wider text-zinc-500 flex items-center gap-1.5">
                  <Languages className="w-3.5 h-3.5" />
                  <span>{t("Appearance")}</span>
                </h3>

                <div>
                  <span
                    id="settings-theme-label"
                    className="block text-xs font-medium text-zinc-700 dark:text-zinc-300 mb-1.5"
                  >
                    {t("Theme")}
                  </span>
                  <div
                    role="group"
                    aria-labelledby="settings-theme-label"
                    className="grid grid-cols-3 gap-1 p-1 rounded-lg bg-zinc-200/70 dark:bg-zinc-800"
                  >
                    {(
                      [
                        ["light", t("Light"), Sun],
                        ["dark", t("Dark"), Moon],
                        ["system", t("Follow system"), Monitor],
                      ] as const
                    ).map(([mode, label, IconComp]) => (
                      <button
                        key={mode}
                        type="button"
                        aria-pressed={draft.theme === mode}
                        onClick={() => {
                          setDraft({ ...draft, theme: mode });
                          onChangeThemePreference(mode);
                        }}
                        className={`py-1.5 px-2.5 rounded-md text-[11px] font-medium flex items-center justify-center gap-1.5 cursor-pointer transition-colors min-w-0 ${
                          draft.theme === mode
                            ? "bg-white dark:bg-zinc-900 text-blue-600 dark:text-blue-400 shadow-xs"
                            : "text-zinc-600 dark:text-zinc-400 hover:text-zinc-900 dark:hover:text-zinc-100"
                        }`}
                      >
                        <IconComp className="w-3.5 h-3.5 shrink-0" />
                        <span className="truncate">{label}</span>
                      </button>
                    ))}
                  </div>
                </div>

                <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                  <div>
                    <label
                      htmlFor="settings-language"
                      className="block text-xs font-medium text-zinc-700 dark:text-zinc-300 mb-1.5"
                    >
                      {t("Language")}
                    </label>
                    <select
                      id="settings-language"
                      value={draft.language || "en"}
                      onChange={(e) => {
                        const lang = normalizeLanguage(e.target.value);
                        setDraft({ ...draft, language: lang });
                        setLanguage(lang);
                      }}
                      className="w-full px-2.5 py-2 rounded-lg text-xs bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-700"
                    >
                      {SUPPORTED_LANGUAGES.map((item) => (
                        <option key={item.code} value={item.code}>
                          {item.nativeName}
                        </option>
                      ))}
                    </select>
                  </div>

                  <div>
                    <label
                      htmlFor="settings-default-workspace"
                      className="block text-xs font-medium text-zinc-700 dark:text-zinc-300 mb-1.5"
                    >
                      {t("Default Workspace")}
                    </label>
                    <select
                      id="settings-default-workspace"
                      value={draft.default_workspace}
                      onChange={(e) => setDraft({ ...draft, default_workspace: e.target.value })}
                      className="w-full px-2.5 py-2 rounded-lg text-xs bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-700"
                    >
                      <option value="presets">{t("Colors")}</option>
                      <option value="designer">{t("Create")}</option>
                      <option value="my_library">{t("My Icons")}</option>
                      <option value="catalog">{t("Icons & Packs")}</option>
                    </select>
                  </div>
                </div>
              </section>

              {/* Online & Providers */}
              <section className="rounded-xl border border-zinc-200 dark:border-zinc-800 p-4 space-y-2.5">
                <h3 className="text-xs font-bold uppercase tracking-wider text-zinc-500 flex items-center gap-1.5">
                  <Globe className="w-3.5 h-3.5" />
                  <span>{t("Online & Providers")}</span>
                </h3>

                <label className="flex items-center gap-2 text-xs cursor-pointer">
                  <input
                    type="checkbox"
                    checked={draft.disable_all_online_providers}
                    onChange={(e) =>
                      setDraft({ ...draft, disable_all_online_providers: e.target.checked })
                    }
                    className="accent-blue-600"
                  />
                  <span>{t("Disable online galleries and community icon providers")}</span>
                </label>

                <label className="flex items-center gap-2 text-xs cursor-pointer">
                  <input
                    type="checkbox"
                    checked={draft.hide_builtin_collections}
                    onChange={(e) =>
                      setDraft({ ...draft, hide_builtin_collections: e.target.checked })
                    }
                    className="accent-blue-600"
                  />
                  <span>{t("Hide built-in collections")}</span>
                </label>

                <label className="flex items-center gap-2 text-xs cursor-pointer">
                  <input
                    type="checkbox"
                    checked={draft.hide_online_collections}
                    onChange={(e) =>
                      setDraft({ ...draft, hide_online_collections: e.target.checked })
                    }
                    className="accent-blue-600"
                  />
                  <span>{t("Hide online collections")}</span>
                </label>

                <div className="pt-1">
                  <label
                    htmlFor="settings-catalog-url"
                    className="block text-[11px] font-medium text-zinc-500 mb-1"
                  >
                    {t("Community catalog index URL")}
                  </label>
                  <input
                    id="settings-catalog-url"
                    type="text"
                    value={draft.community_catalog_url || ""}
                    onChange={(e) =>
                      setDraft({
                        ...draft,
                        community_catalog_url: e.target.value.trim() ? e.target.value : null,
                      })
                    }
                    placeholder="https://example.org/community-index.json"
                    className="w-full px-2.5 py-1.5 rounded-lg text-xs bg-white dark:bg-zinc-950 border border-zinc-200 dark:border-zinc-700 font-mono"
                  />
                </div>
              </section>

              {/* Updates & Context Menu */}
              <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
                <section className="rounded-xl border border-zinc-200 dark:border-zinc-800 p-4 space-y-2.5">
                  <h3 className="text-xs font-bold uppercase tracking-wider text-zinc-500 flex items-center gap-1.5">
                    <ArrowDownCircle className="w-3.5 h-3.5" />
                    <span>{t("Update Preferences")}</span>
                  </h3>

                  <label className="flex items-center gap-2 text-xs cursor-pointer">
                    <input
                      type="checkbox"
                      checked={draft.auto_check_updates ?? true}
                      onChange={(e) =>
                        setDraft({ ...draft, auto_check_updates: e.target.checked })
                      }
                      className="accent-blue-600"
                    />
                    <span>{t("Automatically check for updates on launch")}</span>
                  </label>

                  <div className="flex items-center gap-2 pt-1">
                    <button
                      type="button"
                      onClick={onCheckUpdatesNow}
                      disabled={
                        updateStatus.state === "checking" || updateStatus.state === "downloading"
                      }
                      className="px-3 py-1.5 rounded-lg border border-zinc-200 dark:border-zinc-700 text-xs font-medium hover:bg-zinc-100 dark:hover:bg-zinc-800 flex items-center gap-1.5 cursor-pointer disabled:opacity-50"
                    >
                      <RefreshCw
                        className={`w-3.5 h-3.5 ${
                          updateStatus.state === "checking" ? "animate-spin" : ""
                        }`}
                      />
                      <span>{t("Check for Updates Now")}</span>
                    </button>
                    {updateStatus.state === "upToDate" && (
                      <span className="text-[11px] text-emerald-600 dark:text-emerald-400 flex items-center gap-1">
                        <CheckCircle2 className="w-3.5 h-3.5" />
                        <span>{t("FolderPainter is up to date.")}</span>
                      </span>
                    )}
                  </div>

                  <p className="text-[11px] text-zinc-500 dark:text-zinc-400 leading-relaxed flex items-start gap-1.5 pt-1">
                    <ShieldCheck className="w-3.5 h-3.5 shrink-0 text-emerald-500 mt-0.5" />
                    <span>
                      {t(
                        "Updates are verified with Minisign signatures in-app, separate from Windows Authenticode installer signing."
                      )}
                    </span>
                  </p>
                </section>

                <section className="rounded-xl border border-zinc-200 dark:border-zinc-800 p-4 space-y-2.5">
                  <h3 className="text-xs font-bold uppercase tracking-wider text-zinc-500 flex items-center gap-1.5">
                    <MousePointerClick className="w-3.5 h-3.5" />
                    <span>{t("Explorer Integration")}</span>
                  </h3>

                  <p className="text-xs text-zinc-600 dark:text-zinc-400">
                    Status:{" "}
                    <span className="font-semibold text-zinc-900 dark:text-zinc-100">
                      {contextMenuActive ? "Active" : contextMenuActive === false ? "Off" : "Checking..."}
                    </span>
                  </p>

                  <button
                    type="button"
                    onClick={() => {
                      onClose();
                      onOpenContextMenuModal();
                    }}
                    className="px-3 py-1.5 rounded-lg bg-zinc-900 text-white dark:bg-zinc-100 dark:text-zinc-900 text-xs font-medium hover:opacity-90 cursor-pointer"
                  >
                    {t("Manage Context Menu...")}
                  </button>
                </section>
              </div>

              {/* Imports & Cache Management */}
              <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
                <section className="rounded-xl border border-zinc-200 dark:border-zinc-800 p-4 space-y-2.5">
                  <h3 className="text-xs font-bold uppercase tracking-wider text-zinc-500 flex items-center gap-1.5">
                    <Save className="w-3.5 h-3.5" />
                    <span>{t("Import & Confirmation Defaults")}</span>
                  </h3>

                  <label className="flex items-center gap-2 text-xs cursor-pointer">
                    <input
                      type="checkbox"
                      checked={draft.default_import_recursive ?? false}
                      onChange={(e) =>
                        setDraft({ ...draft, default_import_recursive: e.target.checked })
                      }
                      className="accent-blue-600"
                    />
                    <span>{t("Import subdirectories recursively by default")}</span>
                  </label>

                  <label className="flex items-center gap-2 text-xs cursor-pointer">
                    <input
                      type="checkbox"
                      checked={draft.default_skip_duplicates ?? true}
                      onChange={(e) =>
                        setDraft({ ...draft, default_skip_duplicates: e.target.checked })
                      }
                      className="accent-blue-600"
                    />
                    <span>{t("Skip duplicate icons by default")}</span>
                  </label>

                  <label className="flex items-center gap-2 text-xs cursor-pointer">
                    <input
                      type="checkbox"
                      checked={draft.confirm_before_destructive ?? true}
                      onChange={(e) =>
                        setDraft({ ...draft, confirm_before_destructive: e.target.checked })
                      }
                      className="accent-blue-600"
                    />
                    <span>{t("Confirm before destructive actions")}</span>
                  </label>

                  <label className="flex items-center gap-2 text-xs cursor-pointer">
                    <input
                      type="checkbox"
                      checked={!(draft.hide_legacy_discovery_banner ?? false)}
                      onChange={(e) =>
                        setDraft({ ...draft, hide_legacy_discovery_banner: !e.target.checked })
                      }
                      className="accent-blue-600"
                    />
                    <span>{t("Show older icons banner in My Icons")}</span>
                  </label>
                </section>

                <section className="rounded-xl border border-zinc-200 dark:border-zinc-800 p-4 space-y-2.5">
                  <h3 className="text-xs font-bold uppercase tracking-wider text-zinc-500 flex items-center gap-1.5">
                    <Database className="w-3.5 h-3.5" />
                    <span>{t("Disposable Cache & Storage")}</span>
                  </h3>

                  <p className="text-xs text-zinc-600 dark:text-zinc-400 leading-relaxed">
                    {cacheStats
                      ? t(
                          "Disposable cache: {bytes} across {files} files. {assets} permanent library assets remain untouched.",
                          {
                            bytes: formatBytes(cacheStats.removed_bytes),
                            files: cacheStats.removed_files,
                            assets: cacheStats.preserved_library_assets,
                          }
                        )
                      : "..."}
                  </p>

                  {confirmClearCache ? (
                    <div className="flex flex-wrap items-center gap-2 p-2.5 rounded-lg bg-amber-50 dark:bg-amber-950/30 border border-amber-200 dark:border-amber-800/60 text-xs">
                      <span className="text-amber-900 dark:text-amber-200 flex-1">
                        {t("Clear disposable cache files now? Saved library icons will stay untouched.")}
                      </span>
                      <button
                        type="button"
                        onClick={() => setConfirmClearCache(false)}
                        className="px-2.5 py-1 rounded-md border border-zinc-200 dark:border-zinc-700 hover:bg-zinc-100 dark:hover:bg-zinc-800 cursor-pointer"
                      >
                        {t("Cancel")}
                      </button>
                      <button
                        type="button"
                        disabled={isClearingCache}
                        onClick={() => void executeClearCache()}
                        className="px-2.5 py-1 rounded-md bg-amber-600 hover:bg-amber-700 text-white font-semibold cursor-pointer disabled:opacity-50"
                      >
                        {t("Confirm Clear")}
                      </button>
                    </div>
                  ) : (
                    <button
                      type="button"
                      onClick={handleClearCacheClick}
                      disabled={isClearingCache}
                      className="px-3 py-1.5 rounded-lg border border-zinc-200 dark:border-zinc-700 text-xs font-medium hover:bg-zinc-100 dark:hover:bg-zinc-800 flex items-center gap-1.5 cursor-pointer disabled:opacity-50"
                    >
                      {isClearingCache ? (
                        <Loader2 className="w-3.5 h-3.5 animate-spin" />
                      ) : (
                        <Trash2 className="w-3.5 h-3.5 text-zinc-500" />
                      )}
                      <span>{isClearingCache ? t("Clearing cache...") : t("Clear Cache")}</span>
                    </button>
                  )}
                </section>
              </div>

              {/* Accessibility & Keyboard Shortcuts */}
              <section className="rounded-xl border border-zinc-200 dark:border-zinc-800 p-4 space-y-3">
                <h3 className="text-xs font-bold uppercase tracking-wider text-zinc-500 flex items-center gap-1.5">
                  <Accessibility className="w-3.5 h-3.5" />
                  <span>{t("Accessibility")}</span>
                </h3>

                <div className="flex flex-wrap gap-4">
                  <label className="flex items-center gap-2 text-xs cursor-pointer">
                    <input
                      type="checkbox"
                      checked={draft.reduced_motion ?? false}
                      onChange={(e) => setDraft({ ...draft, reduced_motion: e.target.checked })}
                      className="accent-blue-600"
                    />
                    <span>{t("Reduce animations and transitions")}</span>
                  </label>

                  <label className="flex items-center gap-2 text-xs cursor-pointer">
                    <input
                      type="checkbox"
                      checked={draft.high_contrast_focus ?? false}
                      onChange={(e) =>
                        setDraft({ ...draft, high_contrast_focus: e.target.checked })
                      }
                      className="accent-blue-600"
                    />
                    <span>{t("High-contrast keyboard focus outlines")}</span>
                  </label>
                </div>

                <div className="pt-2 border-t border-zinc-200 dark:border-zinc-800">
                  <div className="text-[11px] font-semibold text-zinc-500 flex items-center gap-1.5 mb-2">
                    <Keyboard className="w-3.5 h-3.5" />
                    <span>{t("Keyboard Shortcuts")}</span>
                  </div>
                  <div className="grid grid-cols-1 sm:grid-cols-2 gap-1.5 text-[11px] text-zinc-600 dark:text-zinc-400">
                    <div className="flex justify-between gap-2 bg-zinc-50 dark:bg-zinc-950/50 px-2 py-1 rounded">
                      <span>{t("Undo last folder change")}</span>
                      <kbd className="font-mono font-semibold">Ctrl+Z</kbd>
                    </div>
                    <div className="flex justify-between gap-2 bg-zinc-50 dark:bg-zinc-950/50 px-2 py-1 rounded">
                      <span>{t("Redo last folder change")}</span>
                      <kbd className="font-mono font-semibold">Ctrl+Y</kbd>
                    </div>
                    <div className="flex justify-between gap-2 bg-zinc-50 dark:bg-zinc-950/50 px-2 py-1 rounded">
                      <span>{t("Open Settings")}</span>
                      <kbd className="font-mono font-semibold">Ctrl+,</kbd>
                    </div>
                    <div className="flex justify-between gap-2 bg-zinc-50 dark:bg-zinc-950/50 px-2 py-1 rounded">
                      <span>{t("Switch main workspace tabs")}</span>
                      <kbd className="font-mono font-semibold">Ctrl+1..4</kbd>
                    </div>
                  </div>
                </div>
              </section>
            </>
          )}
        </div>

        {/* Footer */}
        <div className="px-5 py-3 border-t border-zinc-200 dark:border-zinc-800 bg-zinc-50 dark:bg-zinc-950/60 flex justify-end gap-2 shrink-0">
          <button
            type="button"
            onClick={handleCancel}
            className="px-3 py-1.5 rounded-lg text-xs font-medium text-zinc-600 dark:text-zinc-300 hover:bg-zinc-200 dark:hover:bg-zinc-800 cursor-pointer"
          >
            {t("Cancel")}
          </button>
          <button
            type="button"
            onClick={handleSave}
            disabled={isLoading || isSaving || !draft}
            className="px-4 py-1.5 rounded-lg bg-blue-600 hover:bg-blue-700 text-white text-xs font-semibold flex items-center gap-1.5 cursor-pointer disabled:opacity-50"
          >
            {isSaving && <Loader2 className="w-3.5 h-3.5 animate-spin" />}
            <span>{t("Save Settings")}</span>
          </button>
        </div>
    </Modal>
  );
}
