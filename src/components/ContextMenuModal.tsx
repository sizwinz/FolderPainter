import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useLanguage } from "../lib/i18n";
import { Modal } from "./Modal";
import {
  AlertCircle,
  AlertTriangle,
  ArrowDown,
  ArrowUp,
  CheckCircle2,
  Folder,
  Layers,
  Loader2,
  MousePointerClick,
  Pin,
  PinOff,
  Plus,
  PowerOff,
  RefreshCw,
  Save,
  ShieldCheck,
  Sliders,
  Sparkles,
  Trash2,
  X,
} from "lucide-react";
import {
  getContextMenuCustomization,
  getContextMenuStatus,
  librarySetIconPinned,
  refreshExplorerShell,
  reorderPinnedMenuIcons,
  saveContextMenuCustomization,
  setContextMenuMode,
  unpinMissingMenuIcons,
} from "../lib/invoke";
import type {
  ContextMenuConfig,
  ContextMenuCustomizationState,
  ContextMenuMode,
  ContextMenuStatus,
  LibraryIconView,
} from "../lib/types";

interface ContextMenuModalProps {
  isOpen: boolean;
  onClose: () => void;
  onStatusChange?: (status: ContextMenuStatus) => void;
  onCustomizationSaved?: () => void;
}

type ModalTab = "integration" | "customize";

function presetIdFromName(name: string): string {
  return name
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "_")
    .replace(/^_+|_+$/g, "");
}

function clampInt(val: number, min: number, max: number): number {
  if (!Number.isFinite(val)) return min;
  return Math.max(min, Math.min(max, Math.round(val)));
}

export function ContextMenuModal({
  isOpen,
  onClose,
  onStatusChange,
  onCustomizationSaved,
}: ContextMenuModalProps) {
  const { t } = useLanguage();
  const [activeTab, setActiveTab] = useState<ModalTab>("integration");
  const [status, setStatus] = useState<ContextMenuStatus | null>(null);
  const [customState, setCustomState] =
    useState<ContextMenuCustomizationState | null>(null);
  const [draftConfig, setDraftConfig] = useState<ContextMenuConfig | null>(null);
  const [draftPinned, setDraftPinned] = useState<LibraryIconView[]>([]);
  const [pinOrderDirty, setPinOrderDirty] = useState(false);
  const [iconToPinId, setIconToPinId] = useState<string>("");

  const [isLoading, setIsLoading] = useState(false);
  const [isUpdating, setIsUpdating] = useState(false);
  const [isSavingCustom, setIsSavingCustom] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [successNotice, setSuccessNotice] = useState<string | null>(null);
  const [showCertTrustRetry, setShowCertTrustRetry] = useState(false);

  const onCloseRef = useRef(onClose);
  const onStatusChangeRef = useRef(onStatusChange);
  const onCustomizationSavedRef = useRef(onCustomizationSaved);

  useEffect(() => {
    onCloseRef.current = onClose;
    onStatusChangeRef.current = onStatusChange;
    onCustomizationSavedRef.current = onCustomizationSaved;
  });

  const loadCustomization = useCallback(async () => {
    const custom = await getContextMenuCustomization();
    setCustomState(custom);
    setDraftConfig(structuredClone(custom.config));
    const combinedPinned = [
      ...custom.pinned_icons,
      ...custom.missing_pinned_icons,
    ].sort((a, b) => (a.pinned_order ?? 9999) - (b.pinned_order ?? 9999));
    setDraftPinned(combinedPinned);
    setPinOrderDirty(false);
  }, []);

  const loadAll = useCallback(async () => {
    setError(null);
    setSuccessNotice(null);
    setShowCertTrustRetry(false);
    setIsLoading(true);
    try {
      const [nextStatus] = await Promise.all([
        getContextMenuStatus(),
        loadCustomization(),
      ]);
      setStatus(nextStatus);
      onStatusChangeRef.current?.(nextStatus);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setIsLoading(false);
    }
  }, [loadCustomization]);

  useEffect(() => {
    if (!isOpen) return;
    loadAll();
  }, [isOpen, loadAll]);

  const unpinnedEligible = useMemo(() => {
    if (!customState) return [];
    const pinnedSet = new Set(draftPinned.map((i) => i.id));
    return customState.eligible_icons.filter((i) => !pinnedSet.has(i.id));
  }, [customState, draftPinned]);

  useEffect(() => {
    if (unpinnedEligible.length > 0 && !unpinnedEligible.some((i) => i.id === iconToPinId)) {
      setIconToPinId(unpinnedEligible[0].id);
    } else if (unpinnedEligible.length === 0) {
      setIconToPinId("");
    }
  }, [unpinnedEligible, iconToPinId]);

  if (!isOpen) return null;

  const missingIds = new Set(
    (customState?.missing_pinned_icons ?? []).map((i) => i.id)
  );

  const handleSelectMode = async (
    mode: ContextMenuMode,
    trustCertIfNeeded = false
  ) => {
    if (isUpdating) return;
    setError(null);
    setSuccessNotice(null);
    setShowCertTrustRetry(false);
    setIsUpdating(true);
    try {
      const updated = await setContextMenuMode(mode, trustCertIfNeeded);
      setStatus(updated);
      onStatusChangeRef.current?.(updated);
      setSuccessNotice(t("Explorer mode set to {mode}.", { mode: modeLabel(updated.mode) }));
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
      if (
        mode === "win11_modern" &&
        !trustCertIfNeeded &&
        status &&
        !status.developer_mode_enabled &&
        status.has_msix_artifacts
      ) {
        setShowCertTrustRetry(true);
      }
    } finally {
      setIsUpdating(false);
    }
  };

  const handleUnpinMissing = async () => {
    setError(null);
    setSuccessNotice(null);
    setIsUpdating(true);
    try {
      const removed = await unpinMissingMenuIcons();
      const [nextStatus] = await Promise.all([
        getContextMenuStatus(),
        loadCustomization(),
      ]);
      setStatus(nextStatus);
      onStatusChangeRef.current?.(nextStatus);
      onCustomizationSavedRef.current?.();
      setSuccessNotice(
        removed === 1
          ? t("Removed 1 missing pinned icon.")
          : t("Removed {count} missing pinned icons.", { count: removed })
      );
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setIsUpdating(false);
    }
  };

  const handleRefreshShell = async () => {
    setError(null);
    setSuccessNotice(null);
    setIsUpdating(true);
    try {
      await refreshExplorerShell();
      const nextStatus = await getContextMenuStatus();
      setStatus(nextStatus);
      onStatusChangeRef.current?.(nextStatus);
      setSuccessNotice(t("Explorer context menu synchronized and shell notified."));
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setIsUpdating(false);
    }
  };

  const handleMoveSection = (index: number, delta: -1 | 1) => {
    if (!draftConfig) return;
    const target = index + delta;
    if (target < 0 || target >= draftConfig.section_order.length) return;
    const nextSections = [...draftConfig.section_order];
    const [moved] = nextSections.splice(index, 1);
    nextSections.splice(target, 0, moved);
    setDraftConfig({ ...draftConfig, section_order: nextSections });
  };

  const handleToggleSection = (index: number) => {
    if (!draftConfig) return;
    const nextSections = draftConfig.section_order.map((sec, idx) =>
      idx === index ? { ...sec, enabled: !sec.enabled } : sec
    );
    setDraftConfig({ ...draftConfig, section_order: nextSections });
  };

  const handleMovePinned = (index: number, delta: -1 | 1) => {
    const target = index + delta;
    if (target < 0 || target >= draftPinned.length) return;
    const nextPinned = [...draftPinned];
    const [moved] = nextPinned.splice(index, 1);
    nextPinned.splice(target, 0, moved);
    setDraftPinned(nextPinned);
    setPinOrderDirty(true);
  };

  const handlePinIconNow = async () => {
    if (!iconToPinId) return;
    setError(null);
    setSuccessNotice(null);
    setIsUpdating(true);
    try {
      await librarySetIconPinned(iconToPinId, true);
      await loadCustomization();
      const nextStatus = await getContextMenuStatus();
      setStatus(nextStatus);
      onStatusChangeRef.current?.(nextStatus);
      onCustomizationSavedRef.current?.();
      setSuccessNotice(t("Pinned icon added to Explorer context menu."));
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setIsUpdating(false);
    }
  };

  const handleUnpinIconNow = async (iconId: string) => {
    setError(null);
    setSuccessNotice(null);
    setIsUpdating(true);
    try {
      await librarySetIconPinned(iconId, false);
      await loadCustomization();
      const nextStatus = await getContextMenuStatus();
      setStatus(nextStatus);
      onStatusChangeRef.current?.(nextStatus);
      onCustomizationSavedRef.current?.();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setIsUpdating(false);
    }
  };

  const handleTogglePreset = (presetId: string) => {
    if (!draftConfig || !customState) return;
    const allIds = customState.preset_colors.map((p) => presetIdFromName(p.name));
    const current =
      draftConfig.enabled_presets.length === 0
        ? allIds
        : [...draftConfig.enabled_presets];
    const exists = current.includes(presetId);
    const updated = exists
      ? current.filter((id) => id !== presetId)
      : [...current, presetId];
    const nextList = updated.length === allIds.length ? [] : updated;
    setDraftConfig({ ...draftConfig, enabled_presets: nextList });
  };

  const handleSaveCustomization = async () => {
    if (!draftConfig || isSavingCustom) return;
    setError(null);
    setSuccessNotice(null);
    setIsSavingCustom(true);
    try {
      if (pinOrderDirty && draftPinned.length > 0) {
        await reorderPinnedMenuIcons(draftPinned.map((p) => p.id));
      }
      const nextStatus = await saveContextMenuCustomization({
        ...draftConfig,
        max_pinned_icons: clampInt(draftConfig.max_pinned_icons, 1, 24),
        max_favorite_icons: clampInt(draftConfig.max_favorite_icons, 1, 16),
        max_recent_icons: clampInt(draftConfig.max_recent_icons, 1, 16),
      });
      await loadCustomization();
      setStatus(nextStatus);
      onStatusChangeRef.current?.(nextStatus);
      onCustomizationSavedRef.current?.();
      setSuccessNotice(t("Context menu layout and pinned items saved."));
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setIsSavingCustom(false);
    }
  };

  const modeLabel = (mode: ContextMenuMode): string => {
    if (mode === "win11_modern") return t("Windows 11 Top-Level");
    if (mode === "classic") return t("Classic Submenu");
    return t("Disabled");
  };

  const canEnableWin11 =
    Boolean(status?.win11_supported) && Boolean(status?.has_msix_artifacts);

  return (
    <Modal
      isOpen={isOpen}
      onClose={onClose}
      labelledBy="context-menu-modal-title"
      maxWidthClass="max-w-2xl"
      panelClassName="bg-white dark:bg-zinc-950"
    >
        {/* Header */}
        <div className="px-5 py-3.5 border-b border-zinc-200 dark:border-zinc-800 flex flex-wrap items-center justify-between gap-3 shrink-0">
          <div className="flex items-center gap-2.5 min-w-0 flex-1">
            <div className="w-8 h-8 rounded-lg bg-blue-50 dark:bg-blue-950/60 border border-blue-200 dark:border-blue-900 flex items-center justify-center shrink-0">
              <MousePointerClick className="w-4 h-4 text-blue-600 dark:text-blue-400" />
            </div>
            <div className="min-w-0">
              <h2
                id="context-menu-modal-title"
                className="text-sm font-semibold text-zinc-900 dark:text-zinc-100"
              >
                {t("Explorer Context Menu")}
              </h2>
              <p className="text-[11px] text-zinc-500 dark:text-zinc-400">
                {t("Configure Windows integration mode and customize menu items")}
              </p>
            </div>
          </div>
          <div className="flex items-center gap-2 shrink-0">
            <div className="inline-flex items-center rounded-lg bg-zinc-100 dark:bg-zinc-900 p-0.5 border border-zinc-200 dark:border-zinc-800 shrink-0">
              <button
                type="button"
                onClick={() => setActiveTab("integration")}
                className={`px-2.5 py-1 rounded-md text-xs font-medium inline-flex items-center gap-1.5 whitespace-nowrap shrink-0 transition-colors ${
                  activeTab === "integration"
                    ? "bg-white dark:bg-zinc-800 text-zinc-900 dark:text-zinc-100 shadow-xs"
                    : "text-zinc-500 hover:text-zinc-800 dark:hover:text-zinc-200"
                }`}
              >
                <Layers className="w-3.5 h-3.5 shrink-0" />
                <span>{t("Integration")}</span>
              </button>
              <button
                type="button"
                onClick={() => setActiveTab("customize")}
                className={`px-2.5 py-1 rounded-md text-xs font-medium inline-flex items-center gap-1.5 whitespace-nowrap shrink-0 transition-colors ${
                  activeTab === "customize"
                    ? "bg-white dark:bg-zinc-800 text-zinc-900 dark:text-zinc-100 shadow-xs"
                    : "text-zinc-500 hover:text-zinc-800 dark:hover:text-zinc-200"
                }`}
              >
                <Sliders className="w-3.5 h-3.5 shrink-0" />
                <span>{t("Customize Menu")}</span>
              </button>
            </div>
            <button
              type="button"
              onClick={onClose}
              className="p-1.5 rounded-lg text-zinc-500 hover:text-zinc-900 dark:hover:text-zinc-100 hover:bg-zinc-100 dark:hover:bg-zinc-900 transition-colors shrink-0 cursor-pointer"
              title={t("Close")}
              aria-label={t("Close")}
            >
              <X className="w-4 h-4" />
            </button>
          </div>
        </div>

        {/* Scrollable Body */}
        <div className="p-5 overflow-y-auto flex-1 space-y-4">
          {error && (
            <div className="p-3 rounded-xl bg-red-50 dark:bg-red-950/40 border border-red-200 dark:border-red-900 space-y-2 text-xs text-red-700 dark:text-red-300">
              <div className="flex items-start gap-2.5">
                <AlertCircle className="w-4 h-4 shrink-0 mt-0.5" />
                <span className="leading-relaxed">{error}</span>
              </div>
              {showCertTrustRetry && (
                <div className="pl-6">
                  <button
                    type="button"
                    disabled={isUpdating}
                    onClick={() => handleSelectMode("win11_modern", true)}
                    className="px-2.5 py-1.5 rounded-lg text-[11px] font-medium bg-red-600 hover:bg-red-700 text-white inline-flex items-center gap-1.5 transition-colors disabled:opacity-50"
                  >
                    <ShieldCheck className="w-3.5 h-3.5" />
                    <span>{t("Trust Signed Package Certificate (UAC)")}</span>
                  </button>
                </div>
              )}
            </div>
          )}

          {successNotice && (
            <div className="p-2.5 rounded-xl bg-emerald-50 dark:bg-emerald-950/40 border border-emerald-200 dark:border-emerald-900 flex items-center gap-2 text-xs text-emerald-700 dark:text-emerald-300">
              <CheckCircle2 className="w-4 h-4 shrink-0" />
              <span>{successNotice}</span>
            </div>
          )}

          {status?.health_warning && (
            <div className="p-3 rounded-xl bg-amber-50 dark:bg-amber-950/40 border border-amber-200 dark:border-amber-900 flex items-start justify-between gap-3 text-xs text-amber-800 dark:text-amber-300">
              <div className="flex items-start gap-2">
                <AlertTriangle className="w-4 h-4 shrink-0 mt-0.5" />
                <span className="leading-relaxed">{status.health_warning}</span>
              </div>
              {status.mode !== "off" && (
                <button
                  type="button"
                  disabled={isUpdating}
                  onClick={() => handleSelectMode(status.mode)}
                  className="px-2.5 py-1 rounded-lg text-[11px] font-medium bg-amber-600 hover:bg-amber-700 text-white shrink-0"
                >
                  {t("Repair")}
                </button>
              )}
            </div>
          )}

          {(status?.missing_pinned_count ?? 0) > 0 && (
            <div className="p-3 rounded-xl bg-amber-50/70 dark:bg-amber-950/30 border border-amber-200 dark:border-amber-900 flex items-center justify-between gap-3 text-xs text-amber-800 dark:text-amber-300">
              <div className="flex items-center gap-2">
                <AlertTriangle className="w-4 h-4 shrink-0" />
                <span>
                  {t("{count} pinned icon file(s) are missing from disk and omitted from the Explorer menu.", {
                    count: status?.missing_pinned_count ?? 0,
                  })}
                </span>
              </div>
              <button
                type="button"
                disabled={isUpdating}
                onClick={handleUnpinMissing}
                className="px-2.5 py-1 rounded-lg text-[11px] font-medium border border-amber-400 dark:border-amber-700 hover:bg-amber-100 dark:hover:bg-amber-900/50 inline-flex items-center gap-1 shrink-0"
              >
                <Trash2 className="w-3 h-3" />
                <span>{t("Unpin Missing")}</span>
              </button>
            </div>
          )}

          {isLoading && !status ? (
            <div className="py-10 flex items-center justify-center gap-2 text-xs text-zinc-500 dark:text-zinc-400">
              <Loader2 className="w-4 h-4 animate-spin" />
              <span>{t("Loading Explorer integration state...")}</span>
            </div>
          ) : activeTab === "integration" ? (
            <div className="space-y-2.5">
              {/* Classic Option */}
              <button
                type="button"
                disabled={isUpdating}
                onClick={() => handleSelectMode("classic")}
                className={`w-full text-left p-3.5 rounded-xl border transition-all flex items-start gap-3 ${
                  status?.mode === "classic"
                    ? "border-blue-500 bg-blue-50/70 dark:bg-blue-950/30"
                    : "border-zinc-200 dark:border-zinc-800 hover:border-zinc-300 dark:hover:border-zinc-700 bg-zinc-50/50 dark:bg-zinc-900/40"
                } disabled:opacity-60`}
              >
                <div className="w-8 h-8 rounded-lg bg-zinc-100 dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-800 flex items-center justify-center shrink-0 mt-0.5">
                  <Layers className="w-4 h-4 text-zinc-700 dark:text-zinc-300" />
                </div>
                <div className="flex-1 min-w-0">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-xs font-semibold text-zinc-900 dark:text-zinc-100">
                      {t("Classic Explorer Submenu")}
                    </span>
                    <div className="flex items-center gap-1.5">
                      <span className="px-2 py-0.5 rounded-full text-[10px] font-medium bg-emerald-100 dark:bg-emerald-950/60 text-emerald-700 dark:text-emerald-300 border border-emerald-200 dark:border-emerald-900">
                        {t("Zero Setup")}
                      </span>
                      {status?.mode === "classic" && (
                        <CheckCircle2 className="w-4 h-4 text-blue-600 dark:text-blue-400" />
                      )}
                    </div>
                  </div>
                  <p className="text-[11px] text-zinc-600 dark:text-zinc-400 mt-1 leading-relaxed">
                    {t(
                      'Installs per-user HKCU Explorer verbs with no admin privileges required. Available directly on Windows 10 and under "Show more options" on Windows 11.'
                    )}
                  </p>
                </div>
              </button>

              {/* Windows 11 Modern Option */}
              <button
                type="button"
                disabled={isUpdating || !canEnableWin11}
                onClick={() => handleSelectMode("win11_modern")}
                className={`w-full text-left p-3.5 rounded-xl border transition-all flex items-start gap-3 ${
                  status?.mode === "win11_modern"
                    ? "border-blue-500 bg-blue-50/70 dark:bg-blue-950/30"
                    : "border-zinc-200 dark:border-zinc-800 hover:border-zinc-300 dark:hover:border-zinc-700 bg-zinc-50/50 dark:bg-zinc-900/40"
                } disabled:opacity-55`}
              >
                <div className="w-8 h-8 rounded-lg bg-blue-50 dark:bg-blue-950/60 border border-blue-200 dark:border-blue-900 flex items-center justify-center shrink-0 mt-0.5">
                  <Sparkles className="w-4 h-4 text-blue-600 dark:text-blue-400" />
                </div>
                <div className="flex-1 min-w-0">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-xs font-semibold text-zinc-900 dark:text-zinc-100">
                      {t("Windows 11 Top-Level Menu")}
                    </span>
                    <div className="flex items-center gap-1.5">
                      {!status?.win11_supported ? (
                        <span className="px-2 py-0.5 rounded-full text-[10px] font-medium bg-zinc-200 dark:bg-zinc-800 text-zinc-600 dark:text-zinc-400">
                          {t("Win 11 Only")}
                        </span>
                      ) : status?.developer_mode_enabled ? (
                        <span className="px-2 py-0.5 rounded-full text-[10px] font-medium bg-blue-100 dark:bg-blue-950/60 text-blue-700 dark:text-blue-300 border border-blue-200 dark:border-blue-900">
                          {t("Ready")}
                        </span>
                      ) : (
                        <span className="px-2 py-0.5 rounded-full text-[10px] font-medium bg-amber-100 dark:bg-amber-950/60 text-amber-700 dark:text-amber-300 border border-amber-200 dark:border-amber-900">
                          {t("Needs Dev Mode / Signed MSIX")}
                        </span>
                      )}
                      {status?.mode === "win11_modern" && (
                        <CheckCircle2 className="w-4 h-4 text-blue-600 dark:text-blue-400" />
                      )}
                    </div>
                  </div>
                  <p className="text-[11px] text-zinc-600 dark:text-zinc-400 mt-1 leading-relaxed">
                    {t(
                      'Shows "{title}" in the primary Windows 11 menu and removes Classic duplicates automatically.',
                      { title: draftConfig?.menu_title || t("Change Folder Icon") }
                    )}
                  </p>
                  {status && !status.has_msix_artifacts && (
                    <p className="text-[11px] text-amber-600 dark:text-amber-400 mt-1">
                      {t("Shell extension DLL artifacts were not found in this build.")}
                    </p>
                  )}
                </div>
              </button>

              {/* Off Option */}
              <button
                type="button"
                disabled={isUpdating}
                onClick={() => handleSelectMode("off")}
                className={`w-full text-left p-3.5 rounded-xl border transition-all flex items-start gap-3 ${
                  status?.mode === "off"
                    ? "border-blue-500 bg-blue-50/70 dark:bg-blue-950/30"
                    : "border-zinc-200 dark:border-zinc-800 hover:border-zinc-300 dark:hover:border-zinc-700 bg-zinc-50/50 dark:bg-zinc-900/40"
                } disabled:opacity-60`}
              >
                <div className="w-8 h-8 rounded-lg bg-zinc-100 dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-800 flex items-center justify-center shrink-0 mt-0.5">
                  <PowerOff className="w-4 h-4 text-zinc-600 dark:text-zinc-400" />
                </div>
                <div className="flex-1 min-w-0">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-xs font-semibold text-zinc-900 dark:text-zinc-100">
                      {t("Disabled")}
                    </span>
                    {status?.mode === "off" && (
                      <CheckCircle2 className="w-4 h-4 text-blue-600 dark:text-blue-400" />
                    )}
                  </div>
                  <p className="text-[11px] text-zinc-600 dark:text-zinc-400 mt-1 leading-relaxed">
                    {t(
                      "Removes FolderPainter entries from File Explorer and prevents automatic re-registration on startup or updates."
                    )}
                  </p>
                </div>
              </button>
            </div>
          ) : (
            draftConfig && (
              <div className="space-y-5">
                <div className="p-2.5 rounded-xl bg-zinc-50 dark:bg-zinc-900/60 border border-zinc-200 dark:border-zinc-800 text-[11px] text-zinc-600 dark:text-zinc-400">
                  {t(
                    "Sections appear inside a single Explorer flyout separated by horizontal dividers because Windows 11 truncates multi-level nested submenus."
                  )}
                </div>

                {/* Menu Title */}
                <div className="space-y-1.5">
                  <label className="block text-xs font-semibold text-zinc-800 dark:text-zinc-200">
                    {t("Context Menu Title")}
                  </label>
                  <input
                    type="text"
                    maxLength={48}
                    value={draftConfig.menu_title}
                    onChange={(e) =>
                      setDraftConfig({
                        ...draftConfig,
                        menu_title: e.target.value,
                      })
                    }
                    placeholder={t("Change Folder Icon")}
                    className="w-full px-3 py-1.5 rounded-lg border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900 text-xs text-zinc-900 dark:text-zinc-100 focus:outline-none focus:ring-2 focus:ring-blue-500/40"
                  />
                </div>

                {/* Sections & Order */}
                <div className="space-y-2">
                  <div className="flex items-center justify-between">
                    <span className="text-xs font-semibold text-zinc-800 dark:text-zinc-200">
                      {t("Sections and Display Order")}
                    </span>
                    <span className="text-[11px] text-zinc-500 dark:text-zinc-400">
                      {t("Toggle visibility and move sections up or down")}
                    </span>
                  </div>
                  <div className="space-y-1.5">
                    {draftConfig.section_order.map((sec, idx) => (
                      <div
                        key={sec.id}
                        className="px-3 py-2 rounded-xl border border-zinc-200 dark:border-zinc-800 bg-zinc-50/70 dark:bg-zinc-900/40 flex items-center justify-between gap-2"
                      >
                        <label className="flex items-center gap-2.5 cursor-pointer flex-1">
                          <input
                            type="checkbox"
                            checked={sec.enabled}
                            onChange={() => handleToggleSection(idx)}
                            className="rounded border-zinc-300 dark:border-zinc-700 text-blue-600 focus:ring-blue-500"
                          />
                          <span className="text-xs font-medium text-zinc-800 dark:text-zinc-200">
                            {t(sec.label)}
                          </span>
                          {sec.id === "favorites" &&
                            draftConfig.sync_favorites_to_menu && (
                              <span className="text-[10px] px-1.5 py-0.5 rounded bg-blue-100 dark:bg-blue-950 text-blue-700 dark:text-blue-300">
                                {t("Synced via setting")}
                              </span>
                            )}
                        </label>
                        <div className="flex items-center gap-1">
                          <button
                            type="button"
                            disabled={idx === 0}
                            onClick={() => handleMoveSection(idx, -1)}
                            title={t("Move section up")}
                            aria-label={t("Move section up")}
                            className="p-1 rounded-md text-zinc-500 hover:bg-zinc-200 dark:hover:bg-zinc-800 disabled:opacity-30"
                          >
                            <ArrowUp className="w-3.5 h-3.5" />
                          </button>
                          <button
                            type="button"
                            disabled={idx === draftConfig.section_order.length - 1}
                            onClick={() => handleMoveSection(idx, 1)}
                            title={t("Move section down")}
                            aria-label={t("Move section down")}
                            className="p-1 rounded-md text-zinc-500 hover:bg-zinc-200 dark:hover:bg-zinc-800 disabled:opacity-30"
                          >
                            <ArrowDown className="w-3.5 h-3.5" />
                          </button>
                        </div>
                      </div>
                    ))}
                  </div>
                </div>

                {/* Pinned Icons */}
                <div className="space-y-2.5">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="flex items-center gap-1.5">
                      <Pin className="w-3.5 h-3.5 text-blue-500" />
                      <span className="text-xs font-semibold text-zinc-800 dark:text-zinc-200">
                        {t("Pinned Icons ({count})", { count: draftPinned.length })}
                      </span>
                    </div>
                    <div className="flex items-center gap-3">
                      <label className="inline-flex items-center gap-1.5 text-[11px] text-zinc-600 dark:text-zinc-400">
                        <span>{t("Max Pinned")}</span>
                        <input
                          type="number"
                          min={1}
                          max={24}
                          value={draftConfig.max_pinned_icons}
                          onChange={(e) =>
                            setDraftConfig({
                              ...draftConfig,
                              max_pinned_icons: clampInt(
                                Number(e.target.value),
                                1,
                                24
                              ),
                            })
                          }
                          className="w-14 px-2 py-0.5 rounded-md border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900 text-xs text-zinc-900 dark:text-zinc-100"
                        />
                      </label>
                      <label className="inline-flex items-center gap-1.5 text-[11px] text-zinc-600 dark:text-zinc-400 cursor-pointer">
                        <input
                          type="checkbox"
                          checked={draftConfig.sync_favorites_to_menu}
                          onChange={(e) =>
                            setDraftConfig({
                              ...draftConfig,
                              sync_favorites_to_menu: e.target.checked,
                            })
                          }
                          className="rounded border-zinc-300 dark:border-zinc-700 text-blue-600"
                        />
                        <span>{t("Sync Favorites to Menu")}</span>
                      </label>
                    </div>
                  </div>

                  {draftPinned.length === 0 ? (
                    <div className="p-3 rounded-xl border border-dashed border-zinc-300 dark:border-zinc-800 text-[11px] text-zinc-500 dark:text-zinc-400">
                      {t("No icons pinned yet. Pin any saved icon below or directly from My Icons.")}
                    </div>
                  ) : (
                    <div className="space-y-1.5">
                      {draftPinned.map((icon, idx) => {
                        const isMissing = missingIds.has(icon.id);
                        const customTitle =
                          draftConfig.custom_pin_titles[icon.id] ?? "";
                        return (
                          <div
                            key={icon.id}
                            className={`px-2.5 py-2 rounded-xl border flex items-center gap-2.5 ${
                              isMissing
                                ? "border-amber-300 dark:border-amber-800 bg-amber-50/60 dark:bg-amber-950/20"
                                : "border-zinc-200 dark:border-zinc-800 bg-zinc-50/60 dark:bg-zinc-900/40"
                            }`}
                          >
                            <div className="w-7 h-7 rounded-lg bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-800 flex items-center justify-center shrink-0 overflow-hidden">
                              {icon.preview_data_url ? (
                                <img
                                  src={icon.preview_data_url}
                                  alt={icon.display_name}
                                  className="w-5 h-5 object-contain"
                                />
                              ) : (
                                <Folder className="w-4 h-4 text-zinc-400" />
                              )}
                            </div>
                            <div className="flex-1 min-w-0">
                              <input
                                type="text"
                                maxLength={64}
                                value={customTitle}
                                placeholder={icon.display_name}
                                onChange={(e) => {
                                  const nextTitles = {
                                    ...draftConfig.custom_pin_titles,
                                  };
                                  if (e.target.value.trim()) {
                                    nextTitles[icon.id] = e.target.value;
                                  } else {
                                    delete nextTitles[icon.id];
                                  }
                                  setDraftConfig({
                                    ...draftConfig,
                                    custom_pin_titles: nextTitles,
                                  });
                                }}
                                aria-label={t("Custom menu label for {name}", { name: icon.display_name })}
                                className="w-full px-2 py-1 rounded-md border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900 text-xs text-zinc-900 dark:text-zinc-100"
                              />
                            </div>
                            {isMissing && (
                              <span className="px-1.5 py-0.5 rounded text-[10px] font-medium bg-amber-100 dark:bg-amber-900 text-amber-800 dark:text-amber-200 shrink-0">
                                {t("Missing")}
                              </span>
                            )}
                            <div className="flex items-center gap-0.5 shrink-0">
                              <button
                                type="button"
                                disabled={idx === 0}
                                onClick={() => handleMovePinned(idx, -1)}
                                title={t("Move up")}
                                aria-label={t("Move up")}
                                className="p-1 rounded-md text-zinc-500 hover:bg-zinc-200 dark:hover:bg-zinc-800 disabled:opacity-30"
                              >
                                <ArrowUp className="w-3.5 h-3.5" />
                              </button>
                              <button
                                type="button"
                                disabled={idx === draftPinned.length - 1}
                                onClick={() => handleMovePinned(idx, 1)}
                                title={t("Move down")}
                                aria-label={t("Move down")}
                                className="p-1 rounded-md text-zinc-500 hover:bg-zinc-200 dark:hover:bg-zinc-800 disabled:opacity-30"
                              >
                                <ArrowDown className="w-3.5 h-3.5" />
                              </button>
                              <button
                                type="button"
                                disabled={isUpdating}
                                onClick={() => handleUnpinIconNow(icon.id)}
                                title={t("Unpin from Explorer context menu")}
                                aria-label={t("Unpin from Explorer context menu")}
                                className="p-1 rounded-md text-zinc-500 hover:text-red-600 hover:bg-red-50 dark:hover:bg-red-950/50"
                              >
                                <PinOff className="w-3.5 h-3.5" />
                              </button>
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  )}

                  {unpinnedEligible.length > 0 && (
                    <div className="flex items-center gap-2 pt-1">
                      <select
                        value={iconToPinId}
                        onChange={(e) => setIconToPinId(e.target.value)}
                        className="flex-1 px-2.5 py-1.5 rounded-lg border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900 text-xs text-zinc-800 dark:text-zinc-200"
                      >
                        {unpinnedEligible.map((icon) => (
                          <option key={icon.id} value={icon.id}>
                            {icon.display_name} ({icon.source_format.toUpperCase()})
                          </option>
                        ))}
                      </select>
                      <button
                        type="button"
                        disabled={isUpdating || !iconToPinId}
                        onClick={handlePinIconNow}
                        className="px-3 py-1.5 rounded-lg text-xs font-medium bg-blue-600 hover:bg-blue-700 text-white inline-flex items-center gap-1 disabled:opacity-50"
                      >
                        <Plus className="w-3.5 h-3.5" />
                        <span>{t("Pin Icon")}</span>
                      </button>
                    </div>
                  )}
                </div>

                {/* Favorites and Recent Limits */}
                <div className="grid grid-cols-2 gap-3">
                  <label className="p-2.5 rounded-xl border border-zinc-200 dark:border-zinc-800 bg-zinc-50/50 dark:bg-zinc-900/40 flex items-center justify-between text-xs text-zinc-700 dark:text-zinc-300">
                    <span>{t("Max Favorites Shown")}</span>
                    <input
                      type="number"
                      min={1}
                      max={16}
                      value={draftConfig.max_favorite_icons}
                      onChange={(e) =>
                        setDraftConfig({
                          ...draftConfig,
                          max_favorite_icons: clampInt(
                            Number(e.target.value),
                            1,
                            16
                          ),
                        })
                      }
                      className="w-14 px-2 py-0.5 rounded-md border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900 text-xs"
                    />
                  </label>
                  <label className="p-2.5 rounded-xl border border-zinc-200 dark:border-zinc-800 bg-zinc-50/50 dark:bg-zinc-900/40 flex items-center justify-between text-xs text-zinc-700 dark:text-zinc-300">
                    <span>{t("Max Recent Shown")}</span>
                    <input
                      type="number"
                      min={1}
                      max={16}
                      value={draftConfig.max_recent_icons}
                      onChange={(e) =>
                        setDraftConfig({
                          ...draftConfig,
                          max_recent_icons: clampInt(
                            Number(e.target.value),
                            1,
                            16
                          ),
                        })
                      }
                      className="w-14 px-2 py-0.5 rounded-md border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900 text-xs"
                    />
                  </label>
                </div>

                {/* Color Presets */}
                {customState && (
                  <div className="space-y-2">
                    <div className="flex items-center justify-between">
                      <span className="text-xs font-semibold text-zinc-800 dark:text-zinc-200">
                        {t("Color Presets")}
                      </span>
                      {draftConfig.enabled_presets.length > 0 && (
                        <button
                          type="button"
                          onClick={() =>
                            setDraftConfig({
                              ...draftConfig,
                              enabled_presets: [],
                            })
                          }
                          className="text-[11px] text-blue-600 dark:text-blue-400 hover:underline"
                        >
                          {t("Reset All Presets")}
                        </button>
                      )}
                    </div>
                    <div className="grid grid-cols-2 sm:grid-cols-3 gap-1.5">
                      {customState.preset_colors.map((preset) => {
                        const pid = presetIdFromName(preset.name);
                        const checked =
                          draftConfig.enabled_presets.length === 0 ||
                          draftConfig.enabled_presets.includes(pid);
                        return (
                          <label
                            key={pid}
                            className={`px-2.5 py-1.5 rounded-lg border text-[11px] flex items-center gap-2 cursor-pointer transition-colors ${
                              checked
                                ? "border-blue-400/70 bg-blue-50/40 dark:bg-blue-950/20 text-zinc-900 dark:text-zinc-100"
                                : "border-zinc-200 dark:border-zinc-800 text-zinc-500 dark:text-zinc-400"
                            }`}
                          >
                            <input
                              type="checkbox"
                              checked={checked}
                              onChange={() => handleTogglePreset(pid)}
                              className="rounded border-zinc-300 dark:border-zinc-700 text-blue-600"
                            />
                            <span
                              className="w-2.5 h-2.5 rounded-full shrink-0 border border-black/10"
                              style={{ backgroundColor: preset.hex }}
                            />
                            <span className="truncate">{preset.name}</span>
                          </label>
                        );
                      })}
                    </div>
                  </div>
                )}

                {/* Built-in Actions */}
                <div className="space-y-2">
                  <span className="block text-xs font-semibold text-zinc-800 dark:text-zinc-200">
                    {t("Folder Actions")}
                  </span>
                  <div className="grid grid-cols-1 sm:grid-cols-3 gap-2">
                    <label className="px-2.5 py-2 rounded-xl border border-zinc-200 dark:border-zinc-800 flex items-center gap-2 text-xs text-zinc-800 dark:text-zinc-200 cursor-pointer">
                      <input
                        type="checkbox"
                        checked={draftConfig.include_restore_action}
                        onChange={(e) =>
                          setDraftConfig({
                            ...draftConfig,
                            include_restore_action: e.target.checked,
                          })
                        }
                        className="rounded border-zinc-300 dark:border-zinc-700 text-blue-600"
                      />
                      <span>{t("Restore Default Icon")}</span>
                    </label>
                    <label className="px-2.5 py-2 rounded-xl border border-zinc-200 dark:border-zinc-800 flex items-center gap-2 text-xs text-zinc-800 dark:text-zinc-200 cursor-pointer">
                      <input
                        type="checkbox"
                        checked={draftConfig.include_import_action}
                        onChange={(e) =>
                          setDraftConfig({
                            ...draftConfig,
                            include_import_action: e.target.checked,
                          })
                        }
                        className="rounded border-zinc-300 dark:border-zinc-700 text-blue-600"
                      />
                      <span>{t("Import Icon")}</span>
                    </label>
                    <label className="px-2.5 py-2 rounded-xl border border-zinc-200 dark:border-zinc-800 flex items-center gap-2 text-xs text-zinc-800 dark:text-zinc-200 cursor-pointer">
                      <input
                        type="checkbox"
                        checked={draftConfig.include_open_app_action}
                        onChange={(e) =>
                          setDraftConfig({
                            ...draftConfig,
                            include_open_app_action: e.target.checked,
                          })
                        }
                        className="rounded border-zinc-300 dark:border-zinc-700 text-blue-600"
                      />
                      <span>{t("Open FolderPainter")}</span>
                    </label>
                  </div>
                </div>
              </div>
            )
          )}
        </div>

        {/* Footer */}
        <div className="px-5 py-3 border-t border-zinc-200 dark:border-zinc-800 bg-zinc-50 dark:bg-zinc-900 flex items-center justify-between gap-3 shrink-0">
          <div className="flex items-center gap-2 text-[11px] text-zinc-500 dark:text-zinc-400 min-w-0 truncate">
            {isUpdating || isSavingCustom ? (
              <>
                <Loader2 className="w-3.5 h-3.5 animate-spin text-blue-500 shrink-0" />
                <span>{t("Synchronizing Windows Explorer registration...")}</span>
              </>
            ) : status ? (
              <span className="truncate">
                {t("Active:")}{" "}
                <strong className="text-zinc-700 dark:text-zinc-200">
                  {modeLabel(status.mode)}
                </strong>{" "}
                (v{status.version})
              </span>
            ) : (
              <span>FolderPainter</span>
            )}
          </div>
          <div className="flex items-center gap-2 shrink-0">
            {status && activeTab === "integration" && (
              <button
                type="button"
                disabled={isUpdating || isLoading}
                onClick={handleRefreshShell}
                title={t("Notify File Explorer shell extension to reload manifest and icons")}
                className="px-2.5 py-1.5 text-xs font-medium text-zinc-600 dark:text-zinc-300 hover:bg-zinc-200 dark:hover:bg-zinc-800 rounded-lg transition-colors inline-flex items-center gap-1.5 disabled:opacity-50"
              >
                <RefreshCw
                  className={`w-3.5 h-3.5 ${isUpdating ? "animate-spin" : ""}`}
                />
                <span>{t("Refresh Shell")}</span>
              </button>
            )}
            {activeTab === "customize" && draftConfig && (
              <button
                type="button"
                disabled={isSavingCustom || isUpdating || isLoading}
                onClick={handleSaveCustomization}
                className="px-3 py-1.5 text-xs font-medium bg-blue-600 hover:bg-blue-700 text-white rounded-lg transition-colors inline-flex items-center gap-1.5 disabled:opacity-50"
              >
                {isSavingCustom ? (
                  <Loader2 className="w-3.5 h-3.5 animate-spin" />
                ) : (
                  <Save className="w-3.5 h-3.5" />
                )}
                <span>{t("Save Menu")}</span>
              </button>
            )}
            <button
              type="button"
              onClick={onClose}
              className="px-3 py-1.5 text-xs font-medium text-zinc-600 dark:text-zinc-300 hover:bg-zinc-200 dark:hover:bg-zinc-800 rounded-lg transition-colors cursor-pointer"
            >
              {t("Close")}
            </button>
          </div>
        </div>
    </Modal>
  );
}
