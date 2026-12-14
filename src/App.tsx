import { lazy, Suspense, useCallback, useEffect, useRef, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { listen } from "@tauri-apps/api/event";
import {
  FolderOpen,
  RotateCcw,
  Undo,
  Redo,
  Sun,
  Moon,
  Loader2,
  X,
  AlertCircle,
  CheckCircle2,
  Info,
  Sparkles,
  Palette,
  ArrowDownCircle,
  Download,
  RefreshCw,
  History,
  Wand2,
  MousePointerClick,
  AlertTriangle,
  Layers,
  Settings,
  ChevronDown,
  MoreHorizontal,
  Paintbrush,
  ImagePlus,
  Pencil,
  Plus,
  FolderPlus,
  Upload,
  PanelRightOpen,
} from "lucide-react";
import logoUrl from "./assets/logo-128.png";
import { IconGrid, WindowsFolderIcon } from "./components/IconGrid";
import { CachedIconImage } from "./components/CachedIconImage";
import { ColorWheel } from "./components/ColorWheel";
import { Modal } from "./components/Modal";
import { CollectionsPanel } from "./components/CollectionsPanel";
import {
  GRID_SIZE_DEFAULT,
  IconSizeControl,
  PREVIEW_SIZE_DEFAULT,
  SIDEBAR_WIDTH_DEFAULT,
  persistStoredSize,
  readStoredSize,
} from "./components/IconSizeControl";
import type { SmartFilter } from "./components/library/libraryUtils";
import {
  useTheme,
  normalizeThemePreference,
  readStoredThemePreference,
  type ThemePreference,
} from "./hooks/useTheme";
import { useFolderIcon } from "./hooks/useFolderIcon";
import { useUpdater } from "./hooks/useUpdater";
import { normalizeLanguage, useLanguage } from "./lib/i18n";
import {
  repairIconCache,
  selectFoldersDialog,
  selectImportFilesDialog,
  selectImportFolderDialog,
  getContextMenuStatus,
  getFolderCurrentDesign,
  getPortableStatus,
  libraryGetSettings,
  libraryListCollections,
  librarySaveSettings,
  takeLaunchImportFolder,
} from "./lib/invoke";
import { buildFlattenedFallbackDesignJson } from "./lib/designerPresets";
import type {
  LibraryCollection,
  LibraryIconView,
  LibrarySettings,
  LoadedDesignerContext,
  MainTabType,
} from "./lib/types";

const MyLibraryTab = lazy(() =>
  import("./components/MyLibraryTab").then((m) => ({ default: m.MyLibraryTab }))
);
const IconLibraryTab = lazy(() =>
  import("./components/IconLibraryTab").then((m) => ({ default: m.IconLibraryTab }))
);
const IconDesignerTab = lazy(() =>
  import("./components/IconDesignerTab").then((m) => ({ default: m.IconDesignerTab }))
);
const ContextMenuModal = lazy(() =>
  import("./components/ContextMenuModal").then((m) => ({ default: m.ContextMenuModal }))
);
const SettingsModal = lazy(() =>
  import("./components/SettingsModal").then((m) => ({ default: m.SettingsModal }))
);

function TabFallback() {
  return (
    <div className="h-full w-full flex items-center justify-center text-xs text-zinc-500 gap-2">
      <Loader2 className="w-4 h-4 animate-spin" />
    </div>
  );
}

export default function App() {
  const {
    theme,
    themePreference,
    setThemePreference,
    previewThemePreference,
    clearThemePreview,
    toggleTheme,
  } = useTheme();
  const { setLanguage, t } = useLanguage();
  const updater = useUpdater();
  const [currentTab, setCurrentTab] = useState<MainTabType>("presets");
  const [appSettings, setAppSettings] = useState<LibrarySettings | null>(null);
  const appSettingsRef = useRef<LibrarySettings | null>(null);
  appSettingsRef.current = appSettings;
  const userChangedThemeRef = useRef(false);
  const themePersistSeqRef = useRef(0);
  const committedThemeRef = useRef<ThemePreference>(themePreference);
  committedThemeRef.current = themePreference;
  const [showSettingsModal, setShowSettingsModal] = useState(false);
  const [showSidebarOptions, setShowSidebarOptions] = useState(false);
  const [showMoreMenu, setShowMoreMenu] = useState(false);
  const [editingDesign, setEditingDesign] = useState<LoadedDesignerContext | null>(null);
  const [legacyEditFallbackPrompt, setLegacyEditFallbackPrompt] = useState<{
    folderName: string;
    previewDataUrl: string;
  } | null>(null);
  const [syncedHsl, setSyncedHsl] = useState<{
    hue: number;
    saturation: number;
    lightness: number;
  } | null>(null);
  const [isDragOver, setIsDragOver] = useState(false);
  const [isImportDragOver, setIsImportDragOver] = useState(false);
  const [isDesignerDragOver, setIsDesignerDragOver] = useState(false);
  const [droppedImportPaths, setDroppedImportPaths] = useState<string[]>([]);
  const [droppedDesignerImagePath, setDroppedDesignerImagePath] = useState<{
    path: string;
    nonce: number;
  } | null>(null);
  const [droppedPackPath, setDroppedPackPath] = useState<string | null>(null);
  const [sidebarWidth, setSidebarWidth] = useState<number>(() =>
    readStoredSize("folderpainter_sidebar_width", 220, 440, SIDEBAR_WIDTH_DEFAULT)
  );
  const [previewSize, setPreviewSize] = useState<number>(() =>
    readStoredSize("folderpainter_preview_size", 56, 160, PREVIEW_SIZE_DEFAULT)
  );
  const [iconGridSize, setIconGridSize] = useState<number>(() =>
    readStoredSize("folderpainter_icon_grid_size", 80, 176, GRID_SIZE_DEFAULT)
  );
  const [showCollectionsPanel, setShowCollectionsPanel] = useState<boolean>(true);
  const [workspaceCollections, setWorkspaceCollections] = useState<LibraryCollection[]>([]);
  const [librarySmartFilter, setLibrarySmartFilter] = useState<SmartFilter>("all");
  const [libraryActiveCollectionId, setLibraryActiveCollectionId] = useState<string | null>(null);
  const [isRepairing, setIsRepairing] = useState(false);
  const [showHistoryModal, setShowHistoryModal] = useState(false);
  const [showContextMenuModal, setShowContextMenuModal] = useState(false);
  const [contextMenuActive, setContextMenuActive] = useState<boolean | null>(null);
  const [openImporterToken, setOpenImporterToken] = useState(0);
  const sidebarDropRef = useRef<HTMLElement | null>(null);
  const libraryDropRef = useRef<HTMLDivElement | null>(null);
  const designerDropRef = useRef<HTMLDivElement | null>(null);
  const moreMenuRef = useRef<HTMLDivElement | null>(null);
  const currentTabRef = useRef<MainTabType>(currentTab);
  currentTabRef.current = currentTab;
  const designLoadNonceRef = useRef(0);
  const designerDropNonceRef = useRef(0);
  const consumeLoadedDesign = useCallback(() => setEditingDesign(null), []);
  const consumeDroppedDesignerImage = useCallback(() => setDroppedDesignerImagePath(null), []);

  const openDesignInStudio = useCallback((ctx: Omit<LoadedDesignerContext, "nonce">) => {
    designLoadNonceRef.current += 1;
    setEditingDesign({
      ...ctx,
      nonce: designLoadNonceRef.current,
    });
    setCurrentTab("designer");
  }, []);

  useEffect(() => {
    let active = true;
    let importLaunched = false;

    const handleImportRequest = (folder: string | null) => {
      if (!active || folder === null) return;
      importLaunched = true;
      setCurrentTab("my_library");
      if (folder.trim().length > 0) {
        setDroppedImportPaths((prev) => Array.from(new Set([...prev, folder])));
      } else {
        setOpenImporterToken((prev) => prev + 1);
      }
    };

    getContextMenuStatus()
      .then((status) => {
        if (active) setContextMenuActive(status.mode !== "off");
      })
      .catch(() => {});

    takeLaunchImportFolder()
      .then(handleImportRequest)
      .catch(() => {});

    let updateTimer: number | undefined;
    Promise.all([libraryGetSettings(), getPortableStatus()])
      .then(([settings, portableStatus]) => {
        if (!active) return;
        const storedTheme = readStoredThemePreference();
        let effectiveSettings = settings;
        if (userChangedThemeRef.current) {
          effectiveSettings = { ...settings, theme: committedThemeRef.current };
        } else if (portableStatus.is_portable && settings.theme) {
          const normalizedIni = normalizeThemePreference(settings.theme);
          effectiveSettings = { ...settings, theme: normalizedIni };
          setThemePreference(normalizedIni);
        } else if (storedTheme !== null) {
          const normalizedDb = settings.theme ? normalizeThemePreference(settings.theme) : null;
          if (normalizedDb !== storedTheme) {
            effectiveSettings = { ...settings, theme: storedTheme };
            void librarySaveSettings(effectiveSettings).catch((err) => {
              console.warn("Failed to reconcile theme setting:", err);
            });
          }
        } else if (settings.theme) {
          const normalizedDb = normalizeThemePreference(settings.theme);
          effectiveSettings = { ...settings, theme: normalizedDb };
          setThemePreference(normalizedDb);
        }
        appSettingsRef.current = effectiveSettings;
        setAppSettings(effectiveSettings);
        if (settings.language) {
          setLanguage(normalizeLanguage(settings.language));
        }
        if (
          !importLaunched &&
          (settings.default_workspace === "presets" ||
            settings.default_workspace === "designer" ||
            settings.default_workspace === "catalog" ||
            settings.default_workspace === "my_library")
        ) {
          setCurrentTab(settings.default_workspace);
        }
        if (settings.auto_check_updates !== false) {
          updateTimer = window.setTimeout(() => {
            if (active) updater.checkForUpdates(false);
          }, 1500);
        }
      })
      .catch(() => {
        updateTimer = window.setTimeout(() => {
          if (active) updater.checkForUpdates(false);
        }, 1500);
      });

    let unlistenImport: (() => void) | undefined;
    listen<string>("import-folder-request", (event) => {
      handleImportRequest(event.payload ?? "");
    })
      .then((fn) => {
        if (!active) fn();
        else unlistenImport = fn;
      })
      .catch(() => {});

    return () => {
      active = false;
      if (updateTimer !== undefined) {
        window.clearTimeout(updateTimer);
      }
      unlistenImport?.();
    };
  }, []);

  const persistThemeSetting = useCallback(async (nextTheme: ThemePreference) => {
    userChangedThemeRef.current = true;
    const seq = ++themePersistSeqRef.current;
    const base = appSettingsRef.current ?? (await libraryGetSettings().catch(() => null));
    if (!base || seq !== themePersistSeqRef.current) return;
    const updated: LibrarySettings = { ...base, theme: nextTheme };
    appSettingsRef.current = updated;
    setAppSettings(updated);
    try {
      await librarySaveSettings(updated);
    } catch (err) {
      console.warn("Failed to persist theme setting:", err);
    }
  }, []);

  const handleToggleTheme = useCallback(() => {
    userChangedThemeRef.current = true;
    const nextTheme = toggleTheme();
    void persistThemeSetting(nextTheme);
  }, [persistThemeSetting, toggleTheme]);

  // Close header More popover on outside click
  useEffect(() => {
    if (!showMoreMenu) return;
    const onPointerDown = (e: PointerEvent) => {
      if (moreMenuRef.current && !moreMenuRef.current.contains(e.target as Node)) {
        setShowMoreMenu(false);
      }
    };
    window.addEventListener("pointerdown", onPointerDown);
    return () => window.removeEventListener("pointerdown", onPointerDown);
  }, [showMoreMenu]);

  // Apply root accessibility classes whenever settings change
  useEffect(() => {
    const root = window.document.documentElement;
    root.classList.toggle("reduced-motion", Boolean(appSettings?.reduced_motion));
    root.classList.toggle("high-contrast-focus", Boolean(appSettings?.high_contrast_focus));
  }, [appSettings?.reduced_motion, appSettings?.high_contrast_focus]);

  // Disable default browser right-click context menu
  useEffect(() => {
    const handleContextMenu = (e: MouseEvent) => {
      e.preventDefault();
    };
    window.addEventListener("contextmenu", handleContextMenu);
    return () => window.removeEventListener("contextmenu", handleContextMenu);
  }, []);

  const {
    selectedFolders,
    selectedFolder,
    currentFolderIcon,
    folderCurrentPreviewUrl,
    showingFolderCurrentIcon,
    selectedIconPath,
    previewColorHex,
    previewImageUrl,
    applyToSubfolders,
    setApplyToSubfolders,
    portableMode,
    setPortableMode,
    libraryRefreshToken,
    bumpLibraryRefresh,
    isApplying,
    isPreparingIcon,
    progressInfo,
    pendingConflict,
    undoInfo,
    statusMessage,
    selectFolders,
    addFolders,
    removeFolder,
    clearFolders,
    previewFolder,
    selectColorPreset,
    selectRemoteIcon,
    selectCustomImagePath,
    apply,
    restore,
    cancelOperation,
    resetToDefaultIcon,
    undo,
    redo,
    undoSpecificEntry,
    resolveConflictPrompt,
    recoverInterrupted,
    showStatus,
    clearStatus,
  } = useFolderIcon();

  const handleEditCurrentFolderDesign = async () => {
    if (!selectedFolder) return;
    const folderName =
      selectedFolder.split(/[\\/]/).filter(Boolean).pop() || selectedFolder;
    try {
      const resolved = await getFolderCurrentDesign(selectedFolder);
      if (!resolved.has_custom_icon) {
        showStatus({
          text: t("This folder is using the standard default icon."),
          type: "info",
        });
        return;
      }
      if (resolved.has_editable_design && resolved.design_json) {
        openDesignInStudio({
          name: resolved.source_icon_name || folderName,
          designJson: resolved.design_json,
          libraryIconId: resolved.is_library_icon_current ? resolved.source_icon_id : null,
          libraryIconName: resolved.source_icon_name,
          isFlattenedFallback: false,
        });
        return;
      }
      setLegacyEditFallbackPrompt({
        folderName,
        previewDataUrl: resolved.preview_data_url || previewImageUrl || "",
      });
    } catch (err: unknown) {
      showStatus({
        text:
          typeof err === "string"
            ? err
            : t("Could not inspect the folder's current design."),
        type: "error",
      });
    }
  };

  // Global keyboard shortcuts (Ctrl+Z, Ctrl+Y / Ctrl+Shift+Z, Ctrl+,, Ctrl+1..4, Escape)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        if (showMoreMenu) setShowMoreMenu(false);
        return;
      }
      const mod = e.ctrlKey || e.metaKey;
      if (!mod) return;

      if (e.key === ",") {
        e.preventDefault();
        setShowSettingsModal((v) => !v);
        return;
      }
      if (e.key === "1") {
        e.preventDefault();
        setCurrentTab("presets");
        return;
      }
      if (e.key === "2") {
        e.preventDefault();
        setCurrentTab("designer");
        return;
      }
      if (e.key === "3") {
        e.preventDefault();
        setCurrentTab("my_library");
        return;
      }
      if (e.key === "4") {
        e.preventDefault();
        setCurrentTab("catalog");
        return;
      }

      const target = e.target as HTMLElement | null;
      const isEditable =
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.tagName === "SELECT" ||
          target.isContentEditable);
      if (isEditable || showSettingsModal || showContextMenuModal) return;

      const lower = e.key.toLowerCase();
      if (lower === "z" && !e.shiftKey) {
        if (undoInfo.can_undo && !isApplying) {
          e.preventDefault();
          void undo();
        }
      } else if (lower === "y" || (lower === "z" && e.shiftKey)) {
        if (undoInfo.can_redo && !isApplying) {
          e.preventDefault();
          void redo();
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    isApplying,
    redo,
    showContextMenuModal,
    showHistoryModal,
    showMoreMenu,
    showSettingsModal,
    undo,
    undoInfo.can_redo,
    undoInfo.can_undo,
  ]);

  // Native Tauri 2 drag-and-drop listener
  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;

    const isInside = (el: HTMLElement | null, lx: number, ly: number) => {
      if (!el) return false;
      const r = el.getBoundingClientRect();
      return lx >= r.left && lx <= r.right && ly >= r.top && ly <= r.bottom;
    };

    getCurrentWebview()
      .onDragDropEvent((event) => {
        const payload = event.payload;
        if (payload.type === "leave") {
          setIsDragOver(false);
          setIsImportDragOver(false);
          setIsDesignerDragOver(false);
          return;
        }
        const dpr = window.devicePixelRatio || 1;
        const lx = payload.position.x / dpr;
        const ly = payload.position.y / dpr;
        const overLibrary = isInside(libraryDropRef.current, lx, ly);
        const overDesigner =
          currentTabRef.current === "designer" && isInside(designerDropRef.current, lx, ly);
        const overFolder = isInside(sidebarDropRef.current, lx, ly);

        if (payload.type === "enter" || payload.type === "over") {
          setIsImportDragOver(overLibrary);
          setIsDesignerDragOver(!overFolder && overDesigner);
          setIsDragOver(!overLibrary && !overDesigner && overFolder);
          return;
        }

        if (payload.type === "drop") {
          setIsDragOver(false);
          setIsImportDragOver(false);
          setIsDesignerDragOver(false);
          const droppedPaths = payload.paths ?? [];
          if (droppedPaths.length === 0) return;

          const packDrop = droppedPaths.find((p) => p.toLowerCase().endsWith(".folderpack"));
          if (packDrop) {
            setCurrentTab("my_library");
            setDroppedPackPath(packDrop);
            return;
          }

          const isSingleSupportedImage =
            droppedPaths.length === 1 && /\.(ico|png|jpe?g|bmp|webp)$/i.test(droppedPaths[0]);

          if (overLibrary) {
            setDroppedImportPaths(droppedPaths);
          } else if (overDesigner && !overFolder && isSingleSupportedImage) {
            designerDropNonceRef.current += 1;
            setDroppedDesignerImagePath({
              path: droppedPaths[0],
              nonce: designerDropNonceRef.current,
            });
          } else if (overFolder) {
            void addFolders(droppedPaths);
          } else {
            const hasNonFolderDrop = droppedPaths.some((p) => {
              const base = (p.split(/[\\/]/).pop() || "").trim().toLowerCase();
              return /\.(ico|png|jpe?g|bmp|webp|folderpack)$/i.test(base);
            });
            if (hasNonFolderDrop) {
              setCurrentTab("my_library");
              setDroppedImportPaths(droppedPaths);
            } else {
              void addFolders(droppedPaths);
            }
          }
        }
      })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch(() => {});

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  const handleRepairIcons = async () => {
    setShowMoreMenu(false);
    setIsRepairing(true);
    try {
      const msg = await repairIconCache();
      showStatus({
        text: msg || "Desktop icon cache refreshed.",
        type: "success",
      });
    } catch (err: unknown) {
      showStatus({
        text: typeof err === "string" ? err : "Could not refresh icon cache.",
        type: "error",
      });
    } finally {
      setIsRepairing(false);
    }
  };

  const handleBrowseFolder = async () => {
    const paths = await selectFoldersDialog();
    if (paths.length > 0) {
      await selectFolders(paths, false);
    }
  };

  const handleAddFolders = async () => {
    const paths = await selectFoldersDialog();
    if (paths.length > 0) {
      await addFolders(paths);
    }
  };

  const refreshWorkspaceCollections = useCallback(() => {
    libraryListCollections()
      .then((cols) => {
        if (Array.isArray(cols)) {
          setWorkspaceCollections(cols);
        }
      })
      .catch(() => {});
  }, []);

  useEffect(() => {
    refreshWorkspaceCollections();
  }, [refreshWorkspaceCollections, libraryRefreshToken]);

  const handleQuickImportFiles = async () => {
    const picked = await selectImportFilesDialog();
    if (picked.length > 0) {
      setDroppedImportPaths(picked);
      setCurrentTab("my_library");
      setOpenImporterToken((v) => v + 1);
    }
  };

  const handleQuickImportFolder = async () => {
    const picked = await selectImportFolderDialog();
    if (picked.length > 0) {
      setDroppedImportPaths(picked);
      setCurrentTab("my_library");
      setOpenImporterToken((v) => v + 1);
    }
  };

  const handleStartSidebarResize = (e: React.PointerEvent) => {
    e.preventDefault();
    const startX = e.clientX;
    const startWidth = sidebarWidth;
    let latestWidth = startWidth;
    const onMove = (ev: PointerEvent) => {
      latestWidth = Math.min(440, Math.max(220, Math.round(startWidth + (ev.clientX - startX))));
      setSidebarWidth(latestWidth);
    };
    const onUp = () => {
      persistStoredSize("folderpainter_sidebar_width", latestWidth);
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  };

  const hasTargets = selectedFolders.length > 0 || Boolean(selectedFolder);
  const hasStagedSelection = Boolean(
    selectedIconPath || isPreparingIcon || (!showingFolderCurrentIcon && previewColorHex)
  );
  const canApply = Boolean(
    hasTargets &&
      selectedIconPath &&
      !isApplying &&
      !isPreparingIcon &&
      !showingFolderCurrentIcon
  );
  const canRestore = Boolean(hasTargets && !isApplying);

  const formatTimestamp = (timestamp?: number) => {
    if (!timestamp) return t("Recent");
    const date = new Date(timestamp * 1000);
    return date.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  };

  const nextStepHint = !hasTargets
    ? t("Step 1: Pick or drop a folder above")
    : !canApply && !isApplying
      ? t("Step 2: Pick an icon or color on the right")
      : null;

  return (
    <div
      onContextMenu={(e) => e.preventDefault()}
      className="flex h-screen w-screen bg-zinc-50 dark:bg-zinc-950 text-zinc-900 dark:text-zinc-100 antialiased overflow-hidden select-none"
    >
      {/* Left Workspace Panel: Clean 1-2-3 Painting Controls */}
      <aside
        ref={sidebarDropRef}
        style={{ width: `${sidebarWidth}px`, minWidth: 210, maxWidth: "45vw" }}
        className="shrink-0 h-screen flex flex-col justify-between border-r border-zinc-200/80 dark:border-zinc-800 bg-zinc-100/70 dark:bg-zinc-900/50 p-3 lg:p-3.5 transition-[background-color] overflow-y-auto no-scrollbar"
      >
        <div className="space-y-2.5 lg:space-y-3">
          {/* Clean Brand Title */}
          <div className="flex items-center gap-2.5 px-1">
            <img
              src={logoUrl}
              alt="FolderPainter"
              className="w-7 h-7 object-contain drop-shadow-xs select-none"
            />
            <h1 className="font-bold text-sm tracking-tight text-zinc-900 dark:text-zinc-100">
              FolderPainter
            </h1>
          </div>

          {/* Step 1: Folder Target Card */}
          <div
            onDragOver={(e) => e.preventDefault()}
            onDrop={(e) => e.preventDefault()}
            className={`p-3 rounded-2xl border transition-all ${
              isDragOver
                ? "border-blue-500 bg-blue-50/70 dark:bg-blue-950/30 ring-2 ring-blue-500/20"
                : hasTargets
                  ? "border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900 shadow-2xs"
                  : "border-dashed border-zinc-300 dark:border-zinc-700 bg-white/80 dark:bg-zinc-900/70"
            }`}
          >
            {selectedFolders.length > 1 ? (
              <div className="space-y-2">
                <div className="flex items-center justify-between gap-1.5">
                  <span className="text-[11px] font-bold text-blue-700 dark:text-blue-300">
                    {t("{count} folders selected", { count: selectedFolders.length })}
                  </span>
                  <div className="flex items-center gap-1">
                    <button
                      type="button"
                      onClick={() => void handleAddFolders()}
                      title={t("Add folders")}
                      aria-label={t("Add folders")}
                      className="px-1.5 py-0.5 text-[10px] font-semibold text-zinc-600 dark:text-zinc-300 hover:bg-zinc-100 dark:hover:bg-zinc-800 rounded-md flex items-center gap-0.5 cursor-pointer"
                    >
                      <Plus className="w-3 h-3" />
                      <span>{t("Add")}</span>
                    </button>
                    <button
                      type="button"
                      onClick={() => void clearFolders()}
                      title={t("Clear all")}
                      className="px-1.5 py-0.5 text-[10px] font-medium text-zinc-500 hover:text-zinc-800 dark:hover:text-zinc-200 hover:bg-zinc-100 dark:hover:bg-zinc-800 rounded-md cursor-pointer"
                    >
                      {t("Clear")}
                    </button>
                  </div>
                </div>
                <div className="max-h-28 overflow-y-auto space-y-1 pr-0.5">
                  {selectedFolders.map((folder) => {
                    const baseName = folder.split(/[\\/]/).filter(Boolean).pop() || folder;
                    const isActive =
                      selectedFolder !== null &&
                      selectedFolder.toLowerCase() === folder.toLowerCase();
                    return (
                      <div
                        key={folder}
                        className={`flex items-center gap-1.5 px-2 py-1 rounded-lg border text-left transition-colors ${
                          isActive
                            ? "border-blue-300 dark:border-blue-800 bg-blue-50/70 dark:bg-blue-950/30"
                            : "border-zinc-200/70 dark:border-zinc-800 bg-zinc-50/60 dark:bg-zinc-800/40"
                        }`}
                      >
                        <button
                          type="button"
                          onClick={() => void previewFolder(folder)}
                          title={folder}
                          className="flex-1 min-w-0 text-left cursor-pointer"
                        >
                          <div className="text-[11px] font-semibold text-zinc-800 dark:text-zinc-100 truncate">
                            {baseName}
                          </div>
                          <div className="text-[9px] text-zinc-500 dark:text-zinc-400 truncate">
                            {folder}
                          </div>
                        </button>
                        <button
                          type="button"
                          onClick={() => void removeFolder(folder)}
                          title={t("Remove {name}", { name: folder })}
                          aria-label={t("Remove {name}", { name: folder })}
                          className="p-1 text-zinc-400 hover:text-zinc-700 dark:hover:text-zinc-200 hover:bg-zinc-200/70 dark:hover:bg-zinc-700 rounded cursor-pointer shrink-0"
                        >
                          <X className="w-3 h-3" />
                        </button>
                      </div>
                    );
                  })}
                </div>
              </div>
            ) : selectedFolder ? (
              <div className="flex items-center gap-1.5">
                <div className="w-8 h-8 shrink-0 rounded-lg bg-zinc-100 dark:bg-zinc-800 p-1 border border-zinc-200/70 dark:border-zinc-700/60 flex items-center justify-center overflow-hidden">
                  {folderCurrentPreviewUrl ? (
                    <img
                      src={folderCurrentPreviewUrl}
                      alt={t("Folder icon")}
                      className="w-full h-full object-contain"
                    />
                  ) : (
                    <WindowsFolderIcon className="w-6 h-6" />
                  )}
                </div>

                <div className="flex-1 min-w-0 text-left">
                  <div
                    className="text-xs font-bold text-zinc-900 dark:text-zinc-100 truncate"
                    title={selectedFolder}
                  >
                    {selectedFolder.split(/[\\/]/).filter(Boolean).pop() || selectedFolder}
                  </div>
                  <div
                    className="text-[10px] text-zinc-500 dark:text-zinc-400 truncate"
                    title={selectedFolder}
                  >
                    {selectedFolder}
                  </div>
                </div>

                <button
                  type="button"
                  onClick={() => void handleAddFolders()}
                  title={t("Add folders")}
                  aria-label={t("Add folders")}
                  className="p-1 text-zinc-500 hover:text-zinc-900 dark:hover:text-zinc-100 hover:bg-zinc-100 dark:hover:bg-zinc-800 rounded-lg cursor-pointer shrink-0"
                >
                  <Plus className="w-3.5 h-3.5" />
                </button>
                <button
                  type="button"
                  onClick={() => void handleBrowseFolder()}
                  title={t("Change Folder")}
                  aria-label={t("Change Folder")}
                  className="p-1 text-zinc-500 hover:text-zinc-900 dark:hover:text-zinc-100 hover:bg-zinc-100 dark:hover:bg-zinc-800 rounded-lg cursor-pointer shrink-0"
                >
                  <FolderOpen className="w-3.5 h-3.5" />
                </button>
                <button
                  type="button"
                  onClick={() => void clearFolders()}
                  title={t("Deselect folder")}
                  aria-label={t("Deselect folder")}
                  className="p-1 text-zinc-400 hover:text-zinc-700 dark:hover:text-zinc-200 hover:bg-zinc-100 dark:hover:bg-zinc-800 rounded-lg cursor-pointer shrink-0"
                >
                  <X className="w-3.5 h-3.5" />
                </button>
              </div>
            ) : (
              <div className="flex flex-col items-center text-center gap-2 py-1">
                <p className="text-xs font-medium text-zinc-600 dark:text-zinc-300">
                  {t("Drop folders here")}
                </p>
                <button
                  type="button"
                  onClick={() => void handleBrowseFolder()}
                  className="w-full py-2 px-3 text-xs font-semibold bg-zinc-900 text-white dark:bg-zinc-100 dark:text-zinc-900 hover:opacity-90 rounded-xl transition-opacity flex items-center justify-center gap-1.5 shadow-xs cursor-pointer"
                >
                  <FolderOpen className="w-3.5 h-3.5" />
                  <span>{t("Choose Folder")}</span>
                </button>
              </div>
            )}

            {/* Collapsible Friendly Options */}
            <div className="mt-2.5 pt-2 border-t border-zinc-100 dark:border-zinc-800">
              <button
                type="button"
                onClick={() => setShowSidebarOptions((v) => !v)}
                className="w-full flex items-center justify-between text-[11px] font-medium text-zinc-500 dark:text-zinc-400 hover:text-zinc-800 dark:hover:text-zinc-200 cursor-pointer"
              >
                <span className="flex items-center gap-1.5 truncate">
                  <span>{t("Options")}</span>
                  {applyToSubfolders && (
                    <span className="px-1.5 py-0.2 rounded-full bg-blue-500/10 text-blue-600 dark:text-blue-400 text-[10px] font-semibold">
                      {t("Subfolders")}
                    </span>
                  )}
                  {portableMode && (
                    <span className="px-1.5 py-0.2 rounded-full bg-indigo-500/10 text-indigo-600 dark:text-indigo-400 text-[10px] font-semibold">
                      {t("Travel-ready")}
                    </span>
                  )}
                </span>
                <ChevronDown
                  className={`w-3.5 h-3.5 shrink-0 transition-transform ${
                    showSidebarOptions ? "rotate-180" : ""
                  }`}
                />
              </button>

              {showSidebarOptions && (
                <div className="mt-2 space-y-1.5 text-left">
                  <label className="flex items-center gap-2 cursor-pointer text-[11px] font-medium text-zinc-600 dark:text-zinc-300">
                    <input
                      type="checkbox"
                      checked={applyToSubfolders}
                      onChange={(e) => setApplyToSubfolders(e.target.checked)}
                      className="w-3.5 h-3.5 rounded accent-blue-600 cursor-pointer"
                    />
                    <span>{t("Also update subfolders")}</span>
                  </label>
                  <label
                    title={t(
                      "Saves a small hidden icon inside the folder so it keeps its look if you move or share the folder."
                    )}
                    className="flex items-center gap-2 cursor-pointer text-[11px] font-medium text-zinc-600 dark:text-zinc-300"
                  >
                    <input
                      type="checkbox"
                      checked={portableMode}
                      onChange={(e) => setPortableMode(e.target.checked)}
                      className="w-3.5 h-3.5 rounded accent-indigo-600 cursor-pointer"
                    />
                    <span>{t("Keep icon if folder moves")}</span>
                  </label>
                </div>
              )}
            </div>
          </div>

          {/* Step 2: Visual Folder Preview Stage */}
          <div
            className={`w-full py-3 lg:py-4 px-3 rounded-2xl border bg-white dark:bg-zinc-900 flex flex-col items-center justify-center shadow-2xs relative overflow-hidden transition-all ${
              canApply
                ? "border-blue-400/70 dark:border-blue-500/50 ring-2 ring-blue-500/10"
                : "border-zinc-200 dark:border-zinc-800"
            }`}
          >
            {isPreparingIcon && (
              <div className="absolute top-2.5 left-2.5 flex items-center gap-1.5 px-2 py-0.5 rounded-full bg-blue-50 dark:bg-blue-950/80 text-blue-600 dark:text-blue-400 text-[10px] font-medium z-10">
                <Loader2 className="w-3 h-3 animate-spin" />
                <span>{t("Preparing...")}</span>
              </div>
            )}

            {hasStagedSelection && (
              <button
                type="button"
                onClick={resetToDefaultIcon}
                title={t("Clear chosen icon")}
                aria-label={t("Clear chosen icon")}
                className="absolute top-2.5 right-2.5 p-1.5 rounded-lg text-zinc-400 hover:text-zinc-700 dark:hover:text-zinc-200 hover:bg-zinc-100 dark:hover:bg-zinc-800 transition-colors z-10 cursor-pointer"
              >
                <RotateCcw className="w-3.5 h-3.5" />
              </button>
            )}

            {previewImageUrl ? (
              <CachedIconImage
                src={previewImageUrl}
                alt={t("Selected folder preview")}
                style={{ width: previewSize, height: previewSize }}
                className="object-contain drop-shadow-md transition-transform hover:scale-105"
              />
            ) : previewColorHex ? (
              <WindowsFolderIcon
                color={previewColorHex}
                style={{ width: previewSize, height: previewSize }}
                className="drop-shadow-md transition-transform hover:scale-105"
              />
            ) : (
              <WindowsFolderIcon
                style={{ width: previewSize, height: previewSize }}
                className="drop-shadow-md transition-transform hover:scale-105"
              />
            )}

            <div className="mt-2 flex flex-wrap items-center justify-center gap-1.5">
              {showingFolderCurrentIcon ? (
                currentFolderIcon ? (
                  <>
                    <span
                      title={currentFolderIcon}
                      className="text-[10px] font-semibold text-emerald-700 dark:text-emerald-400 bg-emerald-50 dark:bg-emerald-950/60 px-2.5 py-0.5 rounded-full border border-emerald-200/80 dark:border-emerald-900"
                    >
                      {t("Custom icon active")}
                    </span>
                    <button
                      type="button"
                      onClick={() => void handleEditCurrentFolderDesign()}
                      className="text-[10px] font-semibold text-blue-600 dark:text-blue-400 bg-blue-50 dark:bg-blue-950/60 hover:bg-blue-100 dark:hover:bg-blue-900/60 px-2.5 py-0.5 rounded-full border border-blue-200/80 dark:border-blue-900 transition-colors flex items-center gap-1 cursor-pointer"
                    >
                      <Pencil className="w-2.5 h-2.5" />
                      <span>{t("Edit Current Design")}</span>
                    </button>
                  </>
                ) : (
                  <span className="text-[10px] font-semibold text-zinc-500 dark:text-zinc-400 bg-zinc-100 dark:bg-zinc-800 px-2.5 py-0.5 rounded-full">
                    {t("Standard folder")}
                  </span>
                )
              ) : hasStagedSelection ? (
                <span className="text-[10px] font-semibold text-blue-600 dark:text-blue-400 bg-blue-50 dark:bg-blue-950/60 px-2.5 py-0.5 rounded-full border border-blue-200/80 dark:border-blue-900">
                  {t("Ready to paint")}
                </span>
              ) : (
                <span className="text-[10px] font-semibold text-zinc-500 dark:text-zinc-400 bg-zinc-100 dark:bg-zinc-800 px-2.5 py-0.5 rounded-full">
                  {t("Default folder")}
                </span>
              )}
            </div>

            <IconSizeControl
              mode="preview"
              value={previewSize}
              onChange={(next) => {
                setPreviewSize(next);
                persistStoredSize("folderpainter_preview_size", next);
              }}
            />
          </div>

          {/* Step 3: Action Controls */}
          <div className="space-y-2">
            {nextStepHint && (
              <p className="text-[11px] text-center font-medium text-zinc-500 dark:text-zinc-400">
                {nextStepHint}
              </p>
            )}

            <button
              type="button"
              onClick={apply}
              disabled={!canApply}
              className="w-full py-2.5 px-3 text-xs font-bold bg-blue-600 hover:bg-blue-700 text-white rounded-xl disabled:opacity-40 disabled:cursor-not-allowed transition-all flex items-center justify-center gap-2 shadow-sm shadow-blue-500/20 cursor-pointer"
            >
              {isApplying ? (
                <Loader2 className="w-4 h-4 animate-spin" />
              ) : (
                <Paintbrush className="w-4 h-4" />
              )}
              <span>
                {selectedFolders.length > 1
                  ? t("Paint {count} Folders", { count: selectedFolders.length })
                  : t("Paint Folder")}
              </span>
            </button>

            <button
              type="button"
              onClick={() => restore()}
              disabled={!canRestore}
              className="w-full py-2 px-3 text-xs font-medium border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900 hover:bg-zinc-50 dark:hover:bg-zinc-800 text-zinc-700 dark:text-zinc-300 rounded-xl disabled:opacity-40 disabled:cursor-not-allowed transition-colors flex items-center justify-center gap-2 cursor-pointer"
            >
              <WindowsFolderIcon className="w-4 h-4 shrink-0" />
              <span>
                {selectedFolders.length > 1
                  ? t("Reset {count} Folders", { count: selectedFolders.length })
                  : t("Reset to Default")}
              </span>
            </button>

            {isApplying && (
              <div className="p-2.5 rounded-xl border border-blue-200 dark:border-blue-900 bg-blue-50/70 dark:bg-blue-950/30 space-y-1.5">
                <div className="flex items-center justify-between text-[11px] text-blue-900 dark:text-blue-200">
                  <span className="truncate font-medium">
                    {progressInfo
                      ? `${progressInfo.phase === "restore" ? t("Resetting") : t("Painting")} ${progressInfo.processed}/${progressInfo.total}`
                      : t("Working...")}
                  </span>
                  <button
                    type="button"
                    onClick={cancelOperation}
                    className="px-2 py-0.5 text-[10px] font-semibold bg-rose-600 hover:bg-rose-700 text-white rounded cursor-pointer"
                  >
                    {t("Cancel")}
                  </button>
                </div>
                {progressInfo && progressInfo.total > 0 && (
                  <div className="w-full h-1.5 bg-blue-200 dark:bg-blue-900 rounded-full overflow-hidden">
                    <div
                      className="h-full bg-blue-600 transition-all"
                      style={{
                        width: `${Math.round((progressInfo.processed / progressInfo.total) * 100)}%`,
                      }}
                    />
                  </div>
                )}
              </div>
            )}

            {/* Undo / Redo / History */}
            <div className="flex items-center gap-1.5 pt-0.5">
              <button
                type="button"
                onClick={() => void undo()}
                disabled={!undoInfo.can_undo || isApplying}
                title={t("Undo last change (Ctrl+Z)")}
                className="flex-1 py-1.5 text-xs font-medium border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900 hover:bg-zinc-50 dark:hover:bg-zinc-800 disabled:opacity-35 disabled:cursor-not-allowed rounded-xl flex items-center justify-center gap-1 transition-colors cursor-pointer"
              >
                <Undo className="w-3.5 h-3.5" />
                <span>{t("Undo")}</span>
              </button>

              <button
                type="button"
                onClick={() => void redo()}
                disabled={!undoInfo.can_redo || isApplying}
                title={t("Redo change (Ctrl+Y)")}
                className="flex-1 py-1.5 text-xs font-medium border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900 hover:bg-zinc-50 dark:hover:bg-zinc-800 disabled:opacity-35 disabled:cursor-not-allowed rounded-xl flex items-center justify-center gap-1 transition-colors cursor-pointer"
              >
                <Redo className="w-3.5 h-3.5" />
                <span>{t("Redo")}</span>
              </button>

              <button
                type="button"
                onClick={() => setShowHistoryModal(true)}
                title={t("History")}
                aria-label={t("History")}
                className="px-2.5 py-1.5 text-xs font-medium border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900 hover:bg-zinc-50 dark:hover:bg-zinc-800 text-zinc-600 dark:text-zinc-400 rounded-xl transition-colors flex items-center justify-center cursor-pointer"
              >
                <History className="w-3.5 h-3.5" />
              </button>
            </div>
          </div>
        </div>

        {/* Status Toast Footer */}
        {statusMessage && (
          <div
            className={`mt-2 p-2.5 rounded-xl text-xs flex items-start gap-2 ${
              statusMessage.type === "success"
                ? "bg-emerald-50 dark:bg-emerald-950/40 text-emerald-800 dark:text-emerald-300 border border-emerald-200 dark:border-emerald-800"
                : statusMessage.type === "error"
                  ? "bg-rose-50 dark:bg-rose-950/40 text-rose-800 dark:text-rose-300 border border-rose-200 dark:border-rose-800"
                  : "bg-blue-50 dark:bg-blue-950/40 text-blue-800 dark:text-blue-300 border border-blue-200 dark:border-blue-800"
            }`}
          >
            {statusMessage.type === "success" && (
              <CheckCircle2 className="w-4 h-4 shrink-0 text-emerald-600 mt-0.5" />
            )}
            {statusMessage.type === "error" && (
              <AlertCircle className="w-4 h-4 shrink-0 text-rose-600 mt-0.5" />
            )}
            {statusMessage.type === "info" && (
              <Info className="w-4 h-4 shrink-0 text-blue-600 mt-0.5" />
            )}
            <div className="flex-1 min-w-0">
              <p className="leading-snug">{statusMessage.text}</p>
            </div>
            <button
              type="button"
              onClick={clearStatus}
              aria-label={t("Dismiss")}
              className="text-zinc-400 hover:text-zinc-600 cursor-pointer"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          </div>
        )}
      </aside>

      {/* Sidebar Resize Divider */}
      <div
        role="separator"
        aria-orientation="vertical"
        aria-label={t("Resize sidebar")}
        title={t("Drag to resize sidebar")}
        onPointerDown={handleStartSidebarResize}
        className="w-1 shrink-0 cursor-col-resize bg-transparent hover:bg-blue-500/40 active:bg-blue-500 transition-colors"
      />

      {/* Right Content Area */}
      <main className="flex-1 flex flex-col h-screen min-w-0 bg-white dark:bg-zinc-950">
        {/* Clean Top Navigation Header */}
        <header className="relative z-30 h-14 border-b border-zinc-200/80 dark:border-zinc-800 px-3 sm:px-5 flex items-center justify-between shrink-0 bg-white/90 dark:bg-zinc-950/90 backdrop-blur-xs gap-2 sm:gap-3 min-w-0">
          {/* 4 Simple Tabs */}
          <div className="flex items-center gap-1 p-1 bg-zinc-100 dark:bg-zinc-900 rounded-xl border border-zinc-200/70 dark:border-zinc-800 overflow-x-auto no-scrollbar shrink min-w-0">
            <button
              type="button"
              onClick={() => setCurrentTab("presets")}
              className={`px-2 sm:px-3 py-1.5 text-xs font-semibold rounded-lg transition-all flex items-center gap-1.5 shrink-0 whitespace-nowrap cursor-pointer ${
                currentTab === "presets"
                  ? "bg-white dark:bg-zinc-800 text-blue-600 dark:text-blue-400 shadow-xs"
                  : "text-zinc-600 dark:text-zinc-400 hover:text-zinc-900 dark:hover:text-zinc-100"
              }`}
            >
              <Palette className="w-3.5 h-3.5 shrink-0" />
              <span>{t("Colors")}</span>
            </button>

            <button
              type="button"
              onClick={() => setCurrentTab("designer")}
              className={`px-2 sm:px-3 py-1.5 text-xs font-semibold rounded-lg transition-all flex items-center gap-1.5 shrink-0 whitespace-nowrap cursor-pointer ${
                currentTab === "designer"
                  ? "bg-white dark:bg-zinc-800 text-blue-600 dark:text-blue-400 shadow-xs"
                  : "text-zinc-600 dark:text-zinc-400 hover:text-zinc-900 dark:hover:text-zinc-100"
              }`}
            >
              <Wand2 className="w-3.5 h-3.5 shrink-0" />
              <span>{t("Create")}</span>
            </button>

            <button
              type="button"
              onClick={() => setCurrentTab("my_library")}
              className={`px-2 sm:px-3 py-1.5 text-xs font-semibold rounded-lg transition-all flex items-center gap-1.5 shrink-0 whitespace-nowrap cursor-pointer ${
                currentTab === "my_library"
                  ? "bg-white dark:bg-zinc-800 text-indigo-600 dark:text-indigo-400 shadow-xs"
                  : "text-zinc-600 dark:text-zinc-400 hover:text-zinc-900 dark:hover:text-zinc-100"
              }`}
            >
              <Layers className="w-3.5 h-3.5 shrink-0" />
              <span>{t("My Icons")}</span>
            </button>

            <button
              type="button"
              onClick={() => setCurrentTab("catalog")}
              className={`px-2 sm:px-3 py-1.5 text-xs font-semibold rounded-lg transition-all flex items-center gap-1.5 shrink-0 whitespace-nowrap cursor-pointer ${
                currentTab === "catalog"
                  ? "bg-white dark:bg-zinc-800 text-blue-600 dark:text-blue-400 shadow-xs"
                  : "text-zinc-600 dark:text-zinc-400 hover:text-zinc-900 dark:hover:text-zinc-100"
              }`}
            >
              <Sparkles className="w-3.5 h-3.5 shrink-0" />
              <span>{t("Icons & Packs")}</span>
            </button>
          </div>

          {/* Compact Right Utilities */}
          <div className="flex items-center gap-1.5 shrink-0">
            <button
              type="button"
              onClick={() => setShowContextMenuModal(true)}
              title={t("Customize Windows right-click menu")}
              aria-label={t("Right-Click Menu")}
              className="px-2 sm:px-2.5 py-1.5 text-xs font-medium text-zinc-700 dark:text-zinc-300 hover:bg-zinc-100 dark:hover:bg-zinc-900 rounded-xl transition-colors border border-zinc-200 dark:border-zinc-800 flex items-center gap-1.5 cursor-pointer"
            >
              <MousePointerClick className="w-3.5 h-3.5 text-blue-500" />
              <span className="hidden min-[900px]:inline">{t("Right-Click Menu")}</span>
              {contextMenuActive !== null && (
                <span
                  className={`w-1.5 h-1.5 rounded-full ${
                    contextMenuActive ? "bg-emerald-500" : "bg-zinc-400 dark:bg-zinc-600"
                  }`}
                />
              )}
            </button>

            <div className="relative" ref={moreMenuRef}>
              <button
                type="button"
                onClick={() => setShowMoreMenu((v) => !v)}
                aria-expanded={showMoreMenu}
                aria-label={t("More tools")}
                title={t("More tools")}
                className="p-2 text-zinc-600 dark:text-zinc-400 hover:text-zinc-900 dark:hover:text-zinc-100 hover:bg-zinc-100 dark:hover:bg-zinc-900 rounded-xl transition-colors border border-zinc-200 dark:border-zinc-800 cursor-pointer relative"
              >
                <MoreHorizontal className="w-4 h-4" />
                {updater.status.state === "available" && (
                  <span className="absolute top-1 right-1 w-2 h-2 rounded-full bg-blue-500" />
                )}
              </button>

              {showMoreMenu && (
                <div className="absolute right-0 mt-1.5 w-56 rounded-xl border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900 shadow-lg py-1.5 z-40 text-xs">
                  <button
                    type="button"
                    disabled={isRepairing}
                    onClick={handleRepairIcons}
                    className="w-full px-3 py-2 text-left flex items-center gap-2 text-zinc-700 dark:text-zinc-200 hover:bg-zinc-100 dark:hover:bg-zinc-800 disabled:opacity-50 cursor-pointer"
                  >
                    <RefreshCw className={`w-3.5 h-3.5 text-zinc-500 ${isRepairing ? "animate-spin" : ""}`} />
                    <span>{isRepairing ? t("Refreshing...") : t("Refresh Desktop Icons")}</span>
                  </button>

                  <button
                    type="button"
                    disabled={updater.status.state === "checking" || updater.status.state === "downloading"}
                    onClick={() => {
                      setShowMoreMenu(false);
                      updater.checkForUpdates(true);
                    }}
                    className="w-full px-3 py-2 text-left flex items-center gap-2 text-zinc-700 dark:text-zinc-200 hover:bg-zinc-100 dark:hover:bg-zinc-800 disabled:opacity-50 cursor-pointer"
                  >
                    <ArrowDownCircle className="w-3.5 h-3.5 text-zinc-500" />
                    <span>
                      {updater.status.state === "checking"
                        ? t("Checking...")
                        : t("Check for Updates")}
                    </span>
                  </button>
                </div>
              )}
            </div>

            <button
              type="button"
              onClick={() => setShowSettingsModal(true)}
              title={`${t("Settings")} (Ctrl+,)`}
              aria-label={t("Settings")}
              className="p-2 text-zinc-600 dark:text-zinc-400 hover:text-zinc-900 dark:hover:text-zinc-100 hover:bg-zinc-100 dark:hover:bg-zinc-900 rounded-xl transition-colors border border-zinc-200 dark:border-zinc-800 cursor-pointer"
            >
              <Settings className="w-4 h-4" />
            </button>

            <button
              type="button"
              onClick={handleToggleTheme}
              className="p-2 text-zinc-600 dark:text-zinc-400 hover:text-zinc-900 dark:hover:text-zinc-100 hover:bg-zinc-100 dark:hover:bg-zinc-900 rounded-xl transition-colors border border-zinc-200 dark:border-zinc-800 cursor-pointer"
              title={theme === "dark" ? t("Switch to light theme") : t("Switch to dark theme")}
              aria-label={theme === "dark" ? t("Switch to light theme") : t("Switch to dark theme")}
            >
              {theme === "dark" ? (
                <Sun className="w-4 h-4 text-amber-400" />
              ) : (
                <Moon className="w-4 h-4 text-zinc-600" />
              )}
            </button>
          </div>
        </header>

        {/* Update & Recovery Banners */}
        {updater.status.state === "available" && (
          <div className="mx-5 mt-3 p-3 bg-blue-50 dark:bg-blue-950/50 border border-blue-200 dark:border-blue-900 rounded-xl flex items-center justify-between shadow-2xs">
            <div className="flex items-center gap-2.5">
              <Download className="w-4 h-4 text-blue-600 dark:text-blue-400 shrink-0" />
              <div>
                <p className="text-xs font-semibold text-blue-900 dark:text-blue-200">
                  {t("FolderPainter v{version} is ready", { version: updater.status.version || "" })}
                </p>
                <p className="text-[11px] text-blue-700 dark:text-blue-300">
                  {updater.status.body || t("New features and enhancements are ready. Update now and restart?")}
                </p>
              </div>
            </div>
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={updater.downloadAndInstallUpdate}
                className="px-3 py-1.5 bg-blue-600 hover:bg-blue-700 text-white text-xs font-semibold rounded-lg transition-colors cursor-pointer"
              >
                {t("Update & Restart")}
              </button>
              <button
                type="button"
                onClick={updater.dismiss}
                className="px-2.5 py-1.5 text-xs font-medium text-zinc-600 dark:text-zinc-400 hover:bg-zinc-200/50 dark:hover:bg-zinc-800 rounded-lg cursor-pointer"
              >
                {t("Later")}
              </button>
            </div>
          </div>
        )}

        {updater.status.state === "downloading" && (
          <div className="mx-5 mt-3 p-3 bg-blue-50 dark:bg-blue-950/50 border border-blue-200 dark:border-blue-900 rounded-xl flex items-center gap-3">
            <Loader2 className="w-4 h-4 animate-spin text-blue-600 shrink-0" />
            <div className="flex-1 min-w-0">
              <div className="flex justify-between text-xs font-medium text-blue-900 dark:text-blue-200 mb-1">
                <span>{t("Downloading update... The app will restart automatically once finished.")}</span>
                {updater.status.total ? (
                  <span>
                    {Math.round(((updater.status.downloaded ?? 0) / updater.status.total) * 100)}%
                  </span>
                ) : null}
              </div>
              <div className="w-full bg-blue-200 dark:bg-blue-900/60 h-1.5 rounded-full overflow-hidden">
                <div
                  className="bg-blue-600 h-full rounded-full transition-all duration-200"
                  style={{
                    width: updater.status.total
                      ? `${Math.round(((updater.status.downloaded ?? 0) / updater.status.total) * 100)}%`
                      : "40%",
                  }}
                />
              </div>
            </div>
          </div>
        )}

        {updater.status.state === "upToDate" && (
          <div className="mx-5 mt-3 p-2.5 bg-emerald-50 dark:bg-emerald-950/40 border border-emerald-200 dark:border-emerald-800 rounded-xl flex items-center justify-between text-xs text-emerald-800 dark:text-emerald-300">
            <div className="flex items-center gap-2">
              <CheckCircle2 className="w-4 h-4 text-emerald-600 shrink-0" />
              <span>{t("FolderPainter is up to date.")}</span>
            </div>
            <button type="button" onClick={updater.dismiss} className="text-emerald-600 hover:text-emerald-800 cursor-pointer">
              <X className="w-3.5 h-3.5" />
            </button>
          </div>
        )}

        {updater.status.state === "error" && (
          <div className="mx-5 mt-3 p-2.5 bg-rose-50 dark:bg-rose-950/40 border border-rose-200 dark:border-rose-800 rounded-xl flex items-center justify-between gap-2 text-xs text-rose-800 dark:text-rose-300">
            <div className="flex items-center gap-2 min-w-0">
              <AlertCircle className="w-4 h-4 text-rose-600 shrink-0" />
              <span className="truncate">
                {t("Update check:")} {updater.status.error || t("Unable to reach release server")}
              </span>
            </div>
            <div className="flex items-center gap-2 shrink-0">
              <button
                type="button"
                onClick={() => updater.checkForUpdates(true)}
                className="px-2 py-0.5 rounded bg-rose-600 hover:bg-rose-700 text-white font-medium text-[11px] cursor-pointer"
              >
                {t("Retry")}
              </button>
              <button
                type="button"
                onClick={updater.dismiss}
                aria-label={t("Dismiss")}
                className="text-rose-600 hover:text-rose-800 cursor-pointer"
              >
                <X className="w-3.5 h-3.5" />
              </button>
            </div>
          </div>
        )}

        {undoInfo.storage_warning && (
          <div className="mx-5 mt-3 p-2.5 bg-amber-50 dark:bg-amber-950/40 border border-amber-200 dark:border-amber-800 rounded-xl flex items-start gap-2 text-xs text-amber-800 dark:text-amber-300">
            <AlertTriangle className="w-4 h-4 text-amber-600 shrink-0 mt-0.5" />
            <span>{undoInfo.storage_warning}</span>
          </div>
        )}

        {undoInfo.interrupted_operations &&
          undoInfo.interrupted_operations.map((op) => (
            <div
              key={op.id}
              className="mx-5 mt-3 p-3 bg-amber-50 dark:bg-amber-950/40 border border-amber-200 dark:border-amber-800 rounded-xl flex flex-wrap items-center justify-between gap-2 text-xs"
            >
              <div className="flex items-start gap-2 text-amber-900 dark:text-amber-200">
                <AlertTriangle className="w-4 h-4 text-amber-600 shrink-0 mt-0.5" />
                <div>
                  <p className="font-semibold">
                    Interrupted {op.action_type} on "{op.root_folder_name}" ({op.applied_items}/{op.total_items} applied)
                  </p>
                  <p className="text-[11px] opacity-80">
                    The previous session ended before finishing. Choose whether to undo partial changes or keep them.
                  </p>
                </div>
              </div>
              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  onClick={() => void recoverInterrupted(op.id, "rollback")}
                  disabled={isApplying}
                  className="px-2.5 py-1 bg-amber-600 hover:bg-amber-700 text-white rounded-lg font-semibold cursor-pointer"
                >
                  {t("Rollback")}
                </button>
                <button
                  type="button"
                  onClick={() => void recoverInterrupted(op.id, "keep")}
                  disabled={isApplying}
                  className="px-2.5 py-1 border border-amber-300 dark:border-amber-700 text-amber-900 dark:text-amber-200 rounded-lg font-medium hover:bg-amber-100/60 dark:hover:bg-amber-900/40 cursor-pointer"
                >
                  {t("Keep Applied")}
                </button>
                <button
                  type="button"
                  onClick={() => void recoverInterrupted(op.id, "dismiss")}
                  disabled={isApplying}
                  className="px-2 py-1 text-zinc-500 hover:text-zinc-800 dark:hover:text-zinc-200 cursor-pointer"
                >
                  {t("Dismiss")}
                </button>
              </div>
            </div>
          ))}

        {/* Prominent Workspace Quick Controls Bar */}
        <div className="shrink-0 border-b border-zinc-200/70 dark:border-zinc-800/80 bg-zinc-50/70 dark:bg-zinc-900/35 px-3 sm:px-5 py-2 flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-wrap items-center gap-1.5">
            <button
              type="button"
              onClick={() => void (hasTargets ? handleAddFolders() : handleBrowseFolder())}
              className="px-2.5 py-1.5 rounded-xl bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-700 hover:bg-zinc-100 dark:hover:bg-zinc-800 text-xs font-semibold text-zinc-700 dark:text-zinc-200 flex items-center gap-1.5 cursor-pointer shadow-2xs"
            >
              <FolderOpen className="w-3.5 h-3.5 text-blue-500" />
              <span>{hasTargets ? t("Add Folders") : t("Target Folders")}</span>
            </button>
            <button
              type="button"
              onClick={() => void handleQuickImportFiles()}
              className="px-2.5 py-1.5 rounded-xl bg-indigo-500 hover:bg-indigo-600 text-white text-xs font-semibold flex items-center gap-1.5 cursor-pointer shadow-2xs"
            >
              <Upload className="w-3.5 h-3.5" />
              <span>{t("Import Files")}</span>
            </button>
            <button
              type="button"
              onClick={() => void handleQuickImportFolder()}
              className="px-2.5 py-1.5 rounded-xl bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-700 hover:bg-zinc-100 dark:hover:bg-zinc-800 text-xs font-semibold text-zinc-700 dark:text-zinc-200 flex items-center gap-1.5 cursor-pointer shadow-2xs"
            >
              <FolderPlus className="w-3.5 h-3.5 text-indigo-500" />
              <span>{t("Import Folder")}</span>
            </button>
          </div>

          <div className="flex items-center gap-2 shrink-0">
            <IconSizeControl
              mode="grid"
              value={iconGridSize}
              onChange={(next) => {
                setIconGridSize(next);
                persistStoredSize("folderpainter_icon_grid_size", next);
              }}
            />
            {!showCollectionsPanel && (
              <button
                type="button"
                onClick={() => setShowCollectionsPanel(true)}
                aria-label={t("Show collections panel")}
                className="px-2.5 py-1.5 rounded-xl border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900 hover:bg-zinc-100 dark:hover:bg-zinc-800 text-xs font-semibold text-zinc-700 dark:text-zinc-200 flex items-center gap-1.5 cursor-pointer"
              >
                <PanelRightOpen className="w-3.5 h-3.5 text-indigo-500" />
                <span>{t("Collections")}</span>
              </button>
            )}
          </div>
        </div>

        {/* Workspace Split Body: Active Tab Section + Right-Hand Collections Panel */}
        <div className="flex-1 min-h-0 flex overflow-hidden">
        {/* Tab Content Body */}
        <section className="relative z-0 flex-1 min-w-0 overflow-hidden p-3.5 sm:p-5 @container">
          {currentTab === "presets" && (
            <div className="overflow-y-auto h-full pr-1 space-y-6">
              <IconGrid
                selectedIconPath={selectedIconPath}
                gridSizePx={iconGridSize}
                onSelectIcon={selectColorPreset}
                onSyncHsl={setSyncedHsl}
                onSavedToLibrary={(iconPath, previewUrl, hex, designMeta) => {
                  selectColorPreset(iconPath, previewUrl, hex, designMeta);
                  bumpLibraryRefresh();
                }}
                onShowStatus={showStatus}
              />

              <div className="pt-5 border-t border-zinc-200/80 dark:border-zinc-800">
                <ColorWheel
                  onSelectIcon={selectColorPreset}
                  syncedHsl={syncedHsl}
                  refreshToken={libraryRefreshToken}
                  onSavedToLibrary={(iconPath, previewUrl, hex, designMeta) => {
                    selectColorPreset(iconPath, previewUrl, hex, designMeta);
                    bumpLibraryRefresh();
                  }}
                  onShowStatus={showStatus}
                />
              </div>

              {/* Friendly Shortcut Banner to Create / Import */}
              <div className="p-3.5 rounded-2xl border border-zinc-200/80 dark:border-zinc-800 bg-zinc-50/70 dark:bg-zinc-900/50 flex flex-wrap items-center justify-between gap-3">
                <span className="text-xs text-zinc-600 dark:text-zinc-400">
                  {t("Want to add a photo, emoji sticker, or your own picture instead?")}
                </span>
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={() => setCurrentTab("designer")}
                    className="px-3 py-1.5 rounded-xl bg-white dark:bg-zinc-800 border border-zinc-200 dark:border-zinc-700 text-xs font-semibold hover:bg-zinc-100 dark:hover:bg-zinc-700 flex items-center gap-1.5 cursor-pointer"
                  >
                    <Wand2 className="w-3.5 h-3.5 text-blue-500" />
                    <span>{t("Make an Icon")}</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      setCurrentTab("my_library");
                      setOpenImporterToken((v) => v + 1);
                    }}
                    className="px-3 py-1.5 rounded-xl bg-white dark:bg-zinc-800 border border-zinc-200 dark:border-zinc-700 text-xs font-semibold hover:bg-zinc-100 dark:hover:bg-zinc-700 flex items-center gap-1.5 cursor-pointer"
                  >
                    <ImagePlus className="w-3.5 h-3.5 text-indigo-500" />
                    <span>{t("Add Pictures")}</span>
                  </button>
                </div>
              </div>
            </div>
          )}

          {currentTab === "designer" && (
            <Suspense fallback={<TabFallback />}>
              <IconDesignerTab
                loadedDesign={editingDesign}
                onConsumeLoadedDesign={consumeLoadedDesign}
                dropZoneRef={designerDropRef}
                isDraggingImage={isDesignerDragOver}
                droppedImagePath={droppedDesignerImagePath}
                onConsumeDroppedImage={consumeDroppedDesignerImage}
                onSelectDesignedIcon={(iconPath, previewUrl, designMeta) => {
                  selectCustomImagePath(iconPath, previewUrl, designMeta);
                }}
                onSavedToLibrary={(iconPath, previewUrl, designMeta) => {
                  selectCustomImagePath(iconPath, previewUrl, designMeta);
                  bumpLibraryRefresh();
                }}
                onShowStatus={showStatus}
              />
            </Suspense>
          )}

          {currentTab === "my_library" && (
            <Suspense fallback={<TabFallback />}>
              <MyLibraryTab
                selectedIconPath={selectedIconPath}
                onSelectIcon={selectCustomImagePath}
                onShowStatus={showStatus}
                onContextMenuPinsChanged={() => {
                  getContextMenuStatus()
                    .then((s) => setContextMenuActive(s.mode !== "off"))
                    .catch(() => {});
                }}
                onGoToStudio={() => setCurrentTab("presets")}
                droppedImportPaths={droppedImportPaths}
                onConsumeDroppedPaths={() => setDroppedImportPaths([])}
                droppedPackPath={droppedPackPath}
                onConsumeDroppedPack={() => setDroppedPackPath(null)}
                isDraggingFiles={isImportDragOver}
                dropZoneRef={libraryDropRef}
                refreshToken={libraryRefreshToken}
                openImporterToken={openImporterToken}
                defaultImportRecursive={appSettings?.default_import_recursive ?? false}
                defaultSkipDuplicates={appSettings?.default_skip_duplicates ?? true}
                confirmBeforeDestructive={appSettings?.confirm_before_destructive ?? true}
                gridSizePx={iconGridSize}
                externalSmartFilter={librarySmartFilter}
                externalActiveCollectionId={libraryActiveCollectionId}
                onExternalFilterChange={(filter, colId) => {
                  setLibrarySmartFilter(filter);
                  setLibraryActiveCollectionId(colId);
                }}
                onSyncCollections={setWorkspaceCollections}
                hideCollectionRail={showCollectionsPanel}
                onEditDesignInStudio={(icon: LibraryIconView) => {
                  if (!icon.design_json) return;
                  openDesignInStudio({
                    name: icon.display_name,
                    designJson: icon.design_json,
                    libraryIconId: icon.id,
                    libraryIconName: icon.display_name,
                    isFlattenedFallback: false,
                  });
                }}
              />
            </Suspense>
          )}

          {currentTab === "catalog" && (
            <Suspense fallback={<TabFallback />}>
              <IconLibraryTab
                selectedIconPath={selectedIconPath}
                selectedRemoteUrl={previewImageUrl}
                gridSizePx={iconGridSize}
                onSelectIcon={selectCustomImagePath}
                onSelectRemoteIcon={(assetUrl) => {
                  void selectRemoteIcon(assetUrl);
                }}
                onSavedToLibrary={(iconPath, previewUrl, designMeta) => {
                  selectCustomImagePath(iconPath, previewUrl, designMeta);
                  bumpLibraryRefresh();
                }}
                onShowStatus={showStatus}
                onSettingsUpdated={(next) => {
                  setAppSettings(next);
                  bumpLibraryRefresh();
                }}
                onPacksChanged={bumpLibraryRefresh}
                confirmBeforeDestructive={appSettings?.confirm_before_destructive ?? true}
                refreshToken={libraryRefreshToken}
              />
            </Suspense>
          )}
        </section>

        {showCollectionsPanel && (
          <CollectionsPanel
            collections={workspaceCollections}
            smartFilter={librarySmartFilter}
            activeCollectionId={libraryActiveCollectionId}
            currentTab={currentTab}
            onSelectSmartFilter={(filter) => {
              setLibrarySmartFilter(filter);
              setLibraryActiveCollectionId(null);
              setCurrentTab("my_library");
            }}
            onSelectCollection={(colId) => {
              setLibrarySmartFilter("collection");
              setLibraryActiveCollectionId(colId);
              setCurrentTab("my_library");
            }}
            onImportToCollection={(colId) => {
              setLibrarySmartFilter("collection");
              setLibraryActiveCollectionId(colId);
              setCurrentTab("my_library");
              setOpenImporterToken((v) => v + 1);
            }}
            onRefreshCollections={bumpLibraryRefresh}
            onShowStatus={showStatus}
            onClosePanel={() => setShowCollectionsPanel(false)}
          />
        )}
        </div>
      </main>

      {/* History Modal */}
      <Modal
        isOpen={showHistoryModal}
        onClose={() => setShowHistoryModal(false)}
        labelledBy="history-modal-title"
        maxWidthClass="max-w-lg"
        panelClassName="overflow-hidden flex flex-col max-h-[80vh]"
      >
        <div className="p-4 border-b border-zinc-200 dark:border-zinc-800 flex items-center justify-between">
          <div>
            <h3 id="history-modal-title" className="text-sm font-bold text-zinc-900 dark:text-zinc-100">
              {t("Recent Icon Updates")}
            </h3>
            <p className="text-xs text-zinc-500 dark:text-zinc-400">
              {t("Visual history of folder customization changes.")}
            </p>
          </div>
              <button
                type="button"
                onClick={() => setShowHistoryModal(false)}
                aria-label={t("Close")}
                className="p-1.5 text-zinc-400 hover:text-zinc-600 dark:hover:text-zinc-200 rounded-lg cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <div className="p-4 overflow-y-auto space-y-2.5 flex-1">
              {undoInfo.undo_stack && undoInfo.undo_stack.length > 0 ? (
                undoInfo.undo_stack
                  .slice()
                  .reverse()
                  .map((entry, index) => (
                    <div
                      key={entry.id || `${entry.folder_path}_${index}`}
                      className="p-3 rounded-xl border border-zinc-200 dark:border-zinc-800 bg-zinc-50 dark:bg-zinc-900/60 flex items-center gap-3"
                    >
                      <div className="w-9 h-9 rounded-lg bg-white dark:bg-zinc-800 p-1 border border-zinc-200 dark:border-zinc-700 flex items-center justify-center shrink-0">
                        {entry.action_type === "restore" ? (
                          <WindowsFolderIcon className="w-6 h-6" />
                        ) : entry.preview_data_url ? (
                          <img
                            src={entry.preview_data_url}
                            alt={t("Entry icon")}
                            className="w-full h-full object-contain"
                          />
                        ) : (
                          <WindowsFolderIcon className="w-6 h-6" />
                        )}
                      </div>

                      <div className="flex-1 min-w-0 text-left">
                        <div className="flex items-center gap-1.5">
                          <span className="text-xs font-semibold text-zinc-900 dark:text-zinc-100 truncate">
                            {entry.folder_name ||
                              entry.folder_path.split(/[\\/]/).filter(Boolean).pop()}
                          </span>
                          <span
                            className={`text-[9px] font-semibold px-1.5 py-0.2 rounded ${
                              entry.action_type === "restore"
                                ? "bg-zinc-200 dark:bg-zinc-700 text-zinc-700 dark:text-zinc-300"
                                : "bg-emerald-100 dark:bg-emerald-950 text-emerald-700 dark:text-emerald-300"
                            }`}
                          >
                            {entry.action_type === "restore" ? t("Restored") : t("Applied")}
                          </span>
                          {entry.affected_count && entry.affected_count > 1 && (
                            <span className="text-[9px] font-semibold px-1.5 py-0.2 rounded bg-blue-100 dark:bg-blue-950 text-blue-700 dark:text-blue-300">
                              {t("{count} folders", { count: entry.affected_count })}
                            </span>
                          )}
                          {entry.is_legacy_unrecoverable && (
                            <span
                              title={t("Migrated from v0.2.5 recursive history without per-child snapshots")}
                              className="text-[9px] font-semibold px-1.5 py-0.2 rounded bg-amber-100 dark:bg-amber-950 text-amber-700 dark:text-amber-300"
                            >
                              {t("Legacy Recursive")}
                            </span>
                          )}
                        </div>
                        <p
                          className="text-[10px] text-zinc-500 dark:text-zinc-400 truncate mt-0.5"
                          title={entry.folder_path}
                        >
                          {entry.folder_path}
                        </p>
                      </div>

                      <div className="flex flex-col items-end gap-1.5 shrink-0">
                        <span className="text-[10px] text-zinc-400">
                          {formatTimestamp(entry.timestamp)}
                        </span>
                        <button
                          type="button"
                          onClick={async () => {
                            if (entry.id) {
                              await undoSpecificEntry(entry.id);
                            } else {
                              await undo();
                            }
                          }}
                          disabled={isApplying}
                          title={t("Undo icon change for {folder}", {
                            folder: entry.folder_name || t("this folder"),
                          })}
                          className="px-2.5 py-1 text-[11px] font-medium bg-zinc-900 text-white dark:bg-zinc-100 dark:text-zinc-900 rounded-lg hover:opacity-90 disabled:opacity-40 transition-opacity flex items-center gap-1 cursor-pointer"
                        >
                          <Undo className="w-3 h-3" />
                          <span>{t("Undo")}</span>
                        </button>
                      </div>
                    </div>
                  ))
              ) : (
                <div className="text-center py-8 text-zinc-400 dark:text-zinc-500">
                  <History className="w-8 h-8 mx-auto mb-2 opacity-40" />
                  <p className="text-xs font-medium">{t("No icon updates recorded yet")}</p>
                  <p className="text-[11px] text-zinc-500 mt-0.5">
                    {t("Changes you apply will appear in this history list.")}
                  </p>
                </div>
              )}
            </div>

            <div className="p-3 border-t border-zinc-200 dark:border-zinc-800 bg-zinc-50 dark:bg-zinc-900 flex justify-end">
              <button
                type="button"
                onClick={() => setShowHistoryModal(false)}
                className="px-3 py-1.5 text-xs font-medium text-zinc-600 dark:text-zinc-300 hover:bg-zinc-200 dark:hover:bg-zinc-800 rounded-lg cursor-pointer"
              >
                {t("Close")}
              </button>
            </div>
      </Modal>

      <Suspense fallback={null}>
        {showContextMenuModal && (
          <ContextMenuModal
            isOpen={showContextMenuModal}
            onClose={() => setShowContextMenuModal(false)}
            onStatusChange={(status) => setContextMenuActive(status.mode !== "off")}
            onCustomizationSaved={bumpLibraryRefresh}
          />
        )}
        {showSettingsModal && (
          <SettingsModal
            isOpen={showSettingsModal}
            onClose={() => setShowSettingsModal(false)}
            themePreference={themePreference}
            onChangeThemePreference={previewThemePreference}
            onCommitThemePreference={(nextTheme) => {
              userChangedThemeRef.current = true;
              themePersistSeqRef.current += 1;
              setThemePreference(nextTheme);
            }}
            onClearThemePreview={clearThemePreview}
            onSettingsChanged={(next) => {
              userChangedThemeRef.current = true;
              themePersistSeqRef.current += 1;
              appSettingsRef.current = next;
              setAppSettings(next);
              bumpLibraryRefresh();
            }}
            onOpenContextMenuModal={() => setShowContextMenuModal(true)}
            contextMenuActive={contextMenuActive}
            updateStatus={updater.status}
            onCheckUpdatesNow={() => updater.checkForUpdates(true)}
            onShowStatus={showStatus}
          />
        )}
      </Suspense>

      <Modal
        isOpen={Boolean(pendingConflict)}
        onClose={() => void resolveConflictPrompt("cancel")}
        labelledBy="conflict-modal-title"
        maxWidthClass="max-w-md"
        zIndexClass="z-[60]"
        panelClassName="p-5 space-y-4"
      >
        {pendingConflict && (
          <>
            <div className="flex items-start gap-2.5">
              <AlertTriangle className="w-5 h-5 text-amber-600 shrink-0 mt-0.5" />
              <div className="space-y-1">
                <h3 id="conflict-modal-title" className="text-sm font-bold text-zinc-900 dark:text-zinc-100">
                  {pendingConflict.outcome.status === "legacy_unrecoverable"
                    ? t("Legacy Recursive History Entry")
                    : t("History or External Conflict Detected")}
                </h3>
                <p className="text-xs text-zinc-600 dark:text-zinc-400 leading-relaxed">
                  {pendingConflict.outcome.message}
                </p>
              </div>
            </div>

            {pendingConflict.outcome.conflicts.length > 0 && (
              <div className="max-h-36 overflow-y-auto rounded-lg border border-zinc-200 dark:border-zinc-800 bg-zinc-50 dark:bg-zinc-950 p-2.5 space-y-1.5">
                {pendingConflict.outcome.conflicts.map((c, i) => (
                  <div key={i} className="text-[11px]">
                    <div className="font-mono font-semibold text-zinc-800 dark:text-zinc-200 truncate">
                      {c.folder_path}
                    </div>
                    <div className="text-zinc-500">{c.reason}</div>
                  </div>
                ))}
              </div>
            )}

            <div className="flex justify-end gap-2 pt-2 border-t border-zinc-200 dark:border-zinc-800">
              <button
                type="button"
                onClick={() => void resolveConflictPrompt("cancel")}
                className="px-3 py-1.5 text-xs font-medium text-zinc-600 dark:text-zinc-300 hover:bg-zinc-100 dark:hover:bg-zinc-800 rounded-lg cursor-pointer"
              >
                {t("Cancel")}
              </button>
              {pendingConflict.outcome.status === "legacy_unrecoverable" && (
                <button
                  type="button"
                  onClick={() => void resolveConflictPrompt("dismiss")}
                  className="px-3 py-1.5 text-xs font-medium border border-zinc-300 dark:border-zinc-700 text-zinc-700 dark:text-zinc-200 hover:bg-zinc-100 dark:hover:bg-zinc-800 rounded-lg cursor-pointer"
                >
                  {t("Dismiss Entry")}
                </button>
              )}
              <button
                type="button"
                onClick={() => void resolveConflictPrompt("force")}
                className="px-3 py-1.5 text-xs font-semibold bg-amber-600 hover:bg-amber-700 text-white rounded-lg cursor-pointer"
              >
                {pendingConflict.outcome.status === "legacy_unrecoverable"
                  ? t("Restore Root Only")
                  : t("Overwrite Anyway")}
              </button>
            </div>
          </>
        )}
      </Modal>

      <Modal
        isOpen={Boolean(legacyEditFallbackPrompt)}
        onClose={() => setLegacyEditFallbackPrompt(null)}
        labelledBy="legacy-edit-fallback-title"
        maxWidthClass="max-w-md"
        zIndexClass="z-[60]"
        panelClassName="p-5 space-y-4"
      >
        {legacyEditFallbackPrompt && (
          <>
            <div className="flex items-start gap-2.5">
              <AlertTriangle className="w-5 h-5 text-amber-600 shrink-0 mt-0.5" />
              <div className="space-y-1.5">
                <h3
                  id="legacy-edit-fallback-title"
                  className="text-sm font-bold text-zinc-900 dark:text-zinc-100"
                >
                  {t("Original Design Layers Not Available")}
                </h3>
                <p className="text-xs text-zinc-600 dark:text-zinc-400 leading-relaxed">
                  {t(
                    "This folder icon was applied from an older version or external image file without saved layer data, so its original background color, cover photo, sticker, and text cannot be recovered separately."
                  )}
                </p>
                <p className="text-xs text-zinc-600 dark:text-zinc-400 leading-relaxed">
                  {t(
                    "You can open the rendered icon as a flattened fallback image in the Studio to resize it, add overlays, or save a new design."
                  )}
                </p>
              </div>
            </div>

            {legacyEditFallbackPrompt.previewDataUrl && (
              <div className="flex items-center justify-center py-2 rounded-xl bg-zinc-50 dark:bg-zinc-950 border border-zinc-200 dark:border-zinc-800">
                <img
                  src={legacyEditFallbackPrompt.previewDataUrl}
                  alt={legacyEditFallbackPrompt.folderName}
                  className="w-16 h-16 object-contain"
                />
              </div>
            )}

            <div className="flex justify-end gap-2 pt-2 border-t border-zinc-200 dark:border-zinc-800">
              <button
                type="button"
                onClick={() => setLegacyEditFallbackPrompt(null)}
                className="px-3 py-1.5 text-xs font-medium text-zinc-600 dark:text-zinc-300 hover:bg-zinc-100 dark:hover:bg-zinc-800 rounded-lg cursor-pointer"
              >
                {t("Cancel")}
              </button>
              <button
                type="button"
                onClick={() => {
                  const pending = legacyEditFallbackPrompt;
                  setLegacyEditFallbackPrompt(null);
                  openDesignInStudio({
                    name: pending.folderName,
                    designJson: buildFlattenedFallbackDesignJson(pending.previewDataUrl),
                    libraryIconId: null,
                    libraryIconName: null,
                    isFlattenedFallback: true,
                  });
                }}
                className="px-3 py-1.5 text-xs font-semibold bg-blue-600 hover:bg-blue-700 text-white rounded-lg cursor-pointer"
              >
                {t("Open Flattened-Image Fallback")}
              </button>
            </div>
          </>
        )}
      </Modal>
    </div>
  );
}
