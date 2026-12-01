import { useState, useEffect, useRef } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { listen } from "@tauri-apps/api/event";
import {
  FolderOpen,
  Check,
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
  Image,
  ArrowDownCircle,
  Download,
  Wrench,
  History,
  Wand2,
} from "lucide-react";
import logoUrl from "./assets/logo.png";
import { IconLibraryTab } from "./components/IconLibraryTab";
import { WindowsFolderIcon } from "./components/WindowsFolderIcon";
import { CachedIconImage } from "./components/CachedIconImage";
import { CustomIconTab } from "./components/CustomIconTab";
import { IconDesignerTab } from "./components/IconDesignerTab";
import { SelectMenu } from "./components/SelectMenu";
import { useTheme } from "./hooks/useTheme";
import { useFolderIcon } from "./hooks/useFolderIcon";
import { useUpdater } from "./hooks/useUpdater";
import { repairIconCache, selectFolderDialog, takeFolderLaunch } from "./lib/invoke";
import { useLanguage } from "./lib/i18n";
import type { MainTabType } from "./lib/types";

export default function App() {
  const { language, setLanguage, t } = useLanguage();
  const { theme, toggleTheme } = useTheme();
  const updater = useUpdater();
  const [currentTab, setCurrentTab] = useState<MainTabType>("library");
  const [isDragOver, setIsDragOver] = useState(false);
  const folderDropZone = useRef<HTMLDivElement>(null);
  const onFolderDrop = useRef<(paths: string[]) => void>(null);
  const selectLaunchFolder = useRef<(path: string) => void>(null);
  const [isRepairing, setIsRepairing] = useState(false);
  const [isStagingDesign, setIsStagingDesign] = useState(false);
  const historyDialog = useRef<HTMLDialogElement>(null);
  const historyButton = useRef<HTMLButtonElement>(null);
  const [stagedDesignPath, setStagedDesignPath] = useState<string | null>(null);
  const [designEdited, setDesignEdited] = useState(false);

  // Silent auto-check for updates on application launch
  useEffect(() => {
    const timer = setTimeout(() => {
      updater.checkForUpdates(false);
    }, 1500);
    return () => clearTimeout(timer);
  }, []);

  const {
    selectedFolder,
    currentFolderIcon,
    folderCurrentPreviewUrl,
    showingFolderCurrentIcon,
    selectedIconPath,
    selectedCatalogId,
    previewColorHex,
    previewImageUrl,
    applyToSubfolders,
    setApplyToSubfolders,
    isApplying,
    appliedToTarget,
    isSelectingFolder,
    isPreparingIcon,
    undoInfo,
    statusMessage,
    selectFolder,
    selectRemoteIcon,
    selectCustomImagePath,
    apply,
    restore,
    resetToDefaultIcon,
    undo,
    redo,
    undoSpecificEntry,
    showStatus,
    clearStatus,
  } = useFolderIcon();

  const handleRepairIcons = async () => {
    setIsRepairing(true);
    try {
      const result = await repairIconCache(selectedFolder ?? undefined);
      showStatus({
        text: {
          refresh_requested: "Windows was notified to refresh folder icons.",
          folder_verified: "Windows recognized the saved folder icon.",
          no_custom_icon: "The selected folder has no saved custom icon.",
        }[result],
        type: result === "folder_verified" ? "success" : "info",
      });
    } catch (err: unknown) {
      console.error(err);
      showStatus({
        text: "Could not repair the folder icon.",
        detail: String(err),
        type: "error",
      });
    } finally {
      setIsRepairing(false);
    }
  };

  const handleBrowseFolder = async () => {
    const path = await selectFolderDialog(t("Select Folder to Customize"));
    if (path) {
      selectFolder(path);
    }
  };

  useEffect(() => {
    selectLaunchFolder.current = selectFolder;
    onFolderDrop.current = (paths) => {
      if (paths.length === 1) void selectFolder(paths[0]);
      else showStatus({ text: "Drop one folder at a time.", type: "error" });
    };
  }, [selectFolder, showStatus]);

  useEffect(() => {
    let disposed = false;
    let stopListening: (() => void) | undefined;
    let requests = Promise.resolve();
    const openTarget = () => {
      requests = requests.then(async () => {
        if (disposed) return;
        const target = await takeFolderLaunch();
        if (disposed || !target) return;
        setCurrentTab("designer");
        selectLaunchFolder.current?.(target);
      }).catch((error) => console.error("Could not open the requested folder:", error));
    };
    listen("folder-edit-requested", openTarget).then((stop) => {
      if (disposed) stop();
      else {
        stopListening = stop;
        openTarget();
      }
    }).catch((error) => {
      console.error("Could not listen for folder edit requests:", error);
      openTarget();
    });
    return () => {
      disposed = true;
      stopListening?.();
    };
  }, []);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (disposed) return;
      if (payload.type === "leave") {
        setIsDragOver(false);
        return;
      }

      const x = payload.position.x / window.devicePixelRatio;
      const y = payload.position.y / window.devicePixelRatio;
      const inside = Boolean(folderDropZone.current?.contains(document.elementFromPoint(x, y)));
      setIsDragOver(inside && payload.type !== "drop");
      if (inside && payload.type === "drop") onFolderDrop.current?.(payload.paths);
    }).then((stop) => {
      if (disposed) stop();
      else unlisten = stop;
    }).catch((error) => console.error("Could not listen for Windows folder drops:", error));
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  const designSelected = Boolean(stagedDesignPath && stagedDesignPath === selectedIconPath);
  const staleDesign = designSelected && designEdited;
  const stageDesign = (path: string, preview: string) => {
    setStagedDesignPath(path);
    setDesignEdited(false);
    selectCustomImagePath(path, preview);
  };
  const hasStagedSelection = Boolean(
    selectedIconPath || isPreparingIcon || (!showingFolderCurrentIcon && previewColorHex)
  );
  const canApply = Boolean(
    selectedFolder &&
      selectedIconPath &&
      !isApplying &&
      !isRepairing &&
      !isSelectingFolder &&
      !isPreparingIcon &&
      !isStagingDesign &&
      !staleDesign &&
      !appliedToTarget &&
      !showingFolderCurrentIcon
  );
  const canRestore = Boolean(selectedFolder && !isApplying && !isRepairing && !isSelectingFolder);

  const formatTimestamp = (timestamp?: number) => {
    if (!timestamp) return t("Recent");
    const date = new Date(timestamp * 1000);
    return date.toLocaleTimeString(language, { hour: "2-digit", minute: "2-digit" });
  };

  return (
    <div
      onContextMenu={(event) => {
        if (!(event.target instanceof Element) || !event.target.closest("input, textarea, [contenteditable=true]")) event.preventDefault();
      }}
      className="flex h-screen w-screen bg-zinc-50 dark:bg-zinc-950 text-zinc-900 dark:text-zinc-100 antialiased overflow-hidden select-none"
    >
      {/* Left Workspace Panel */}
      <aside className="@container w-52 min-[840px]:w-56 min-[1040px]:w-64 xl:w-72 shrink-0 h-screen flex flex-col justify-between border-r border-zinc-200 dark:border-zinc-800 bg-zinc-100/70 dark:bg-zinc-900/50 p-3 lg:p-4 transition-all overflow-y-auto no-scrollbar">
        <div className="space-y-2.5">
          {/* App Brand Header */}
          <div className="flex items-center gap-1.5 pt-0.5 pb-1">
            <img
              src={logoUrl}
              alt=""
              className="size-6 shrink-0 object-contain drop-shadow-[0_4px_10px_rgba(0,0,0,0.30)] dark:drop-shadow-[0_4px_12px_rgba(0,0,0,0.60)] select-none transition-transform hover:scale-105"
            />
            <div className="min-w-0 flex-1">
              <h1 className="whitespace-nowrap text-[13px] font-bold tracking-tight text-zinc-900 dark:text-zinc-100 leading-tight">
                FolderPainter
              </h1>
            </div>
            <SelectMenu label={t("Language")} value={language} onChange={setLanguage}
              className="h-7 shrink-0 px-1.5 text-[11px]"
              options={[{ value: "en", label: "English", lang: "en" },
                { value: "zh-CN", label: "简体中文", lang: "zh-CN" }]} />
          </div>

          {/* Big Folder Preview Box */}
          <div className="w-full h-34 lg:h-40 rounded-2xl border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900 flex flex-col items-center justify-center p-2.5 shadow-xs relative overflow-hidden">
            {(isPreparingIcon || isStagingDesign) && (
              <div
                title={t(isStagingDesign ? "Preparing design…" : "Converting icon...")}
                className="absolute top-2 left-2 flex items-center gap-1.5 px-2 py-0.5 rounded-md bg-blue-50/80 dark:bg-blue-950/80 border border-blue-200/60 dark:border-blue-900/60 text-blue-600 dark:text-blue-400 text-[10px] font-medium z-10"
              >
                <Loader2 className="w-3 h-3 animate-spin" />
                <span>{t("Preparing...")}</span>
              </div>
            )}

            {hasStagedSelection && (
              <button
                type="button"
                onClick={resetToDefaultIcon}
                aria-label={t("Reset preview to default Windows folder")}
                title={t("Reset preview to default Windows folder")}
                className="absolute top-2 right-2 p-1.5 rounded-lg text-zinc-400 hover:text-zinc-700 dark:hover:text-zinc-200 hover:bg-zinc-100 dark:hover:bg-zinc-800 transition-colors z-10"
              >
                <RotateCcw className="w-3.5 h-3.5" />
              </button>
            )}

            {previewImageUrl ? (
              <CachedIconImage
                src={previewImageUrl}
                alt={t("Selected folder preview")}
                className="w-20 h-20 lg:w-24 lg:h-24 object-contain drop-shadow-md transition-transform hover:scale-105"
              />
            ) : previewColorHex ? (
              <WindowsFolderIcon
                color={previewColorHex}
                className="w-20 h-20 lg:w-24 lg:h-24 drop-shadow-md transition-transform hover:scale-105"
              />
            ) : (
              <WindowsFolderIcon
                className="w-20 h-20 lg:w-24 lg:h-24 drop-shadow-md transition-transform hover:scale-105"
              />
            )}

            <div role="status" className="mt-1 flex items-center justify-center text-center">
              {isStagingDesign || isPreparingIcon ? null : staleDesign ? (
                <span className="rounded-full bg-amber-50 px-2 py-0.5 text-[11px] font-semibold text-amber-900 dark:bg-amber-950 dark:text-amber-200">{t("Design changed. Stage again.")}</span>
              ) : appliedToTarget ? (
                <span className="rounded-full bg-emerald-50 px-2 py-0.5 text-[11px] font-semibold text-emerald-800 dark:bg-emerald-950 dark:text-emerald-200">{t("Applied to this folder")}</span>
              ) : showingFolderCurrentIcon ? (
                currentFolderIcon ? (
                  <span className="text-[10px] font-semibold text-emerald-600 dark:text-emerald-400 uppercase tracking-wider bg-emerald-50 dark:bg-emerald-950/60 px-2 py-0.5 rounded-full border border-emerald-200 dark:border-emerald-900">
                    {t("Active Custom Icon")}
                  </span>
                ) : (
                  <span className="text-[10px] font-semibold text-zinc-600 dark:text-zinc-400 uppercase tracking-wider bg-zinc-100 dark:bg-zinc-800 px-2 py-0.5 rounded-full">
                    {t("Active: Standard Folder")}
                  </span>
                )
              ) : hasStagedSelection ? (
                <span className="text-[10px] font-semibold text-blue-600 dark:text-blue-400 uppercase tracking-wider bg-blue-50 dark:bg-blue-950/60 px-2 py-0.5 rounded-full border border-blue-200 dark:border-blue-900">
                  {t("New Icon Ready to Apply")}
                </span>
              ) : (
                <span className="text-[10px] font-semibold text-zinc-600 dark:text-zinc-400 uppercase tracking-wider bg-zinc-100 dark:bg-zinc-800 px-2 py-0.5 rounded-full">
                  {t("Default Windows Folder")}
                </span>
              )}
            </div>
          </div>

          {/* Target Folder Selection Zone */}
          <div
            ref={folderDropZone}
            data-testid="folder-drop-zone"
            data-drag-over={isDragOver}
            className={`p-3 rounded-xl border text-center transition-all ${
              isDragOver
                ? "border-blue-500 bg-blue-50/50 dark:bg-blue-950/30"
                : "border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900"
            }`}
          >
            <div className="text-[11px] text-zinc-500 dark:text-zinc-400 font-medium">
              {selectedFolder ? t("Target Folder") : t("Choose folder or drop here")}
            </div>

            {selectedFolder ? (
              <div className="mt-1.5 flex items-center gap-2 p-1.5 bg-zinc-100 dark:bg-zinc-800/80 rounded-lg border border-zinc-200/60 dark:border-zinc-700/60">
                {/* Folder icon preview thumbnail */}
                <div className="w-7 h-7 shrink-0 rounded bg-white dark:bg-zinc-900 p-0.5 border border-zinc-200 dark:border-zinc-700 flex items-center justify-center overflow-hidden">
                  {folderCurrentPreviewUrl ? (
                    <img
                      src={folderCurrentPreviewUrl}
                      alt={t("Folder icon")}
                      className="w-full h-full object-contain"
                    />
                  ) : (
                    <WindowsFolderIcon className="w-5 h-5" />
                  )}
                </div>

                <div className="flex-1 min-w-0 text-left">
                  <div
                    className="text-xs font-semibold text-zinc-900 dark:text-zinc-100 truncate"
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
                  onClick={() => selectFolder("")}
                  title={t("Deselect folder")}
                  className="p-1 text-zinc-400 hover:text-zinc-600 dark:hover:text-zinc-200 rounded shrink-0"
                >
                  <X className="w-3.5 h-3.5" />
                </button>
              </div>
            ) : null}

            <button
              onClick={handleBrowseFolder}
              className="mt-2 w-full py-1.5 px-3 text-xs font-medium bg-zinc-900 text-white dark:bg-zinc-100 dark:text-zinc-900 hover:opacity-90 rounded-lg transition-opacity flex items-center justify-center gap-1.5 shadow-xs"
            >
              <FolderOpen className="w-3.5 h-3.5" />
              <span>{selectedFolder ? t("Change Folder") : t("+ Add Folder")}</span>
            </button>

            {/* Apply to subfolders toggle */}
            <div className="mt-2 pt-2 border-t border-zinc-100 dark:border-zinc-800/80 flex items-center justify-start text-left">
              <label className="flex items-center gap-2 cursor-pointer select-none text-[11px] font-medium text-zinc-600 dark:text-zinc-400 hover:text-zinc-900 dark:hover:text-zinc-200 transition-colors">
                <input
                  type="checkbox"
                  checked={applyToSubfolders}
                  onChange={(e) => setApplyToSubfolders(e.target.checked)}
                  className="w-3.5 h-3.5 rounded border-zinc-300 dark:border-zinc-700 text-blue-600 focus:ring-blue-500 focus:ring-offset-0 cursor-pointer"
                />
                <span>{t("Apply to all subfolders")}</span>
              </label>
            </div>
          </div>

          {/* Actions & Undo controls */}
          <div className="space-y-1.5">
            <button
              onClick={apply}
              aria-label={t(appliedToTarget && !staleDesign ? "Applied to this folder" : "Apply to Folder")}
              disabled={!canApply}
              className="w-full py-2.5 px-3 text-xs font-semibold bg-blue-600 hover:bg-blue-700 text-white rounded-xl disabled:opacity-40 disabled:cursor-not-allowed transition-all flex items-center justify-center gap-2 shadow-xs shadow-blue-500/20"
            >
              {isApplying ? (
                <Loader2 className="w-4 h-4 animate-spin" />
              ) : (
                <Check className="w-4 h-4 stroke-[3]" />
              )}
              <span>{t(isApplying ? "Applying…" : appliedToTarget && !staleDesign ? "Applied to this folder" : "Apply to Folder")}</span>
            </button>

            <button
              onClick={restore}
              aria-label={t("Restore Default Icon")}
              disabled={!canRestore}
              className="w-full py-2 px-3 text-xs font-medium border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900 hover:bg-zinc-50 dark:hover:bg-zinc-800 text-zinc-700 dark:text-zinc-300 rounded-xl disabled:opacity-40 disabled:cursor-not-allowed transition-colors flex items-center justify-center gap-2"
            >
              <WindowsFolderIcon className="w-4 h-4 shrink-0" />
              <span>{t("Restore Default Icon")}</span>
            </button>
          </div>

          {/* Quick Undo / Redo / History */}
          <div className="grid grid-cols-[minmax(0,1fr)_minmax(0,1fr)_2rem] items-stretch gap-1.5">
            <button
              onClick={undo}
              disabled={!undoInfo.can_undo || isApplying}
              aria-label={t("Undo ({count})", { count: undoInfo.undo_count })}
              title={t("Undo last icon change")}
              className="h-8 min-w-0 px-1 text-xs font-medium border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900 hover:bg-zinc-50 dark:hover:bg-zinc-800 disabled:opacity-30 disabled:cursor-not-allowed rounded-lg flex items-center justify-center gap-1 transition-colors"
            >
              <Undo className="size-3.5 shrink-0" />
              <span className="truncate whitespace-nowrap @max-[205px]:hidden">{t("Undo ({count})", { count: undoInfo.undo_count })}</span>
            </button>

            <button
              onClick={redo}
              disabled={!undoInfo.can_redo || isApplying}
              aria-label={t("Redo")}
              title={t("Redo change")}
              className="h-8 min-w-0 px-1 text-xs font-medium border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900 hover:bg-zinc-50 dark:hover:bg-zinc-800 disabled:opacity-30 disabled:cursor-not-allowed rounded-lg flex items-center justify-center gap-1 transition-colors"
            >
              <Redo className="size-3.5 shrink-0" />
              <span className="truncate whitespace-nowrap @max-[205px]:hidden">{t("Redo")}</span>
            </button>

            <button
              ref={historyButton}
              aria-haspopup="dialog"
              onClick={() => historyDialog.current?.showModal()}
              aria-label={t("View recent update history")}
              title={t("View recent update history")}
              className="p-1.5 text-xs font-medium border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900 hover:bg-zinc-50 dark:hover:bg-zinc-800 text-zinc-600 dark:text-zinc-400 rounded-lg transition-colors flex items-center justify-center"
            >
              <History className="size-3.5 shrink-0" />
            </button>
          </div>

          {/* Visual Last Update Card */}
          {undoInfo.last_undo && (
            <div className="p-2.5 rounded-xl bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-800 shadow-2xs">
              <div className="flex items-center justify-between text-[10px] text-zinc-400 dark:text-zinc-500 font-medium mb-1.5">
                <span className="uppercase tracking-wider">{t("Last Update")}</span>
                <span className="text-[10px] font-semibold text-zinc-600 dark:text-zinc-300">
                  {undoInfo.last_undo.action_type === "restore" ? t("Restored") : t("Applied")}
                </span>
              </div>
              <div className="flex items-center gap-2">
                <div className="w-7 h-7 rounded bg-zinc-100 dark:bg-zinc-800 p-0.5 border border-zinc-200 dark:border-zinc-700 flex items-center justify-center shrink-0">
                  {undoInfo.last_undo.action_type === "restore" ? (
                    <WindowsFolderIcon className="w-5 h-5" />
                  ) : undoInfo.last_undo.preview_data_url ? (
                    <img
                      src={undoInfo.last_undo.preview_data_url}
                      alt={t("Last updated icon")}
                      className="w-full h-full object-contain"
                    />
                  ) : (
                    <WindowsFolderIcon className="w-4 h-4" />
                  )}
                </div>
                <div className="flex-1 min-w-0 text-left">
                  <p
                    className="text-xs font-semibold text-zinc-900 dark:text-zinc-100 truncate"
                    title={undoInfo.last_undo.folder_path}
                  >
                    {undoInfo.last_undo.folder_name ||
                      undoInfo.last_undo.folder_path.split(/[\\/]/).filter(Boolean).pop()}
                  </p>
                  <p className="text-[10px] text-zinc-500 dark:text-zinc-400 truncate">
                    {undoInfo.last_undo.recursive ? t("Subfolders updated") : t("Folder only")}
                  </p>
                </div>
              </div>
            </div>
          )}
        </div>

        {/* Status Alert Footer */}
        {statusMessage ? (
          <div
            className={`mt-2 p-2.5 rounded-lg text-xs flex items-start gap-2 ${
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
              <p className="leading-tight" role={statusMessage.type === "error" ? "alert" : "status"}>
                {t(statusMessage.text, statusMessage.values)}
              </p>
              {statusMessage.detail && (
                <details className="mt-1 break-all">
                  <summary className="cursor-pointer">{t("Error details")}</summary>
                  <p className="mt-1 select-text">{statusMessage.detail}</p>
                </details>
              )}
            </div>
            <button onClick={clearStatus} aria-label={t("Dismiss")} className="text-zinc-400 hover:text-zinc-600">
              <X className="w-3.5 h-3.5" />
            </button>
          </div>
        ) : currentFolderIcon ? (
          <div className="mt-2 p-2 rounded-lg bg-zinc-100 dark:bg-zinc-800/80 text-[11px] text-zinc-500 dark:text-zinc-400 truncate">
            {t("Active:")} <span className="font-mono text-zinc-700 dark:text-zinc-300">{currentFolderIcon}</span>
          </div>
        ) : null}
      </aside>

      {/* Right Content Area */}
      <main className="flex-1 flex flex-col h-screen min-w-0 bg-white dark:bg-zinc-950">
        {/* Top Header with Responsive Segmented Navigation and Theme Toggle */}
        <header className="h-14 border-b border-zinc-200 dark:border-zinc-800 px-3 sm:px-5 flex items-center justify-between shrink-0 bg-white/80 dark:bg-zinc-950/80 backdrop-blur-xs gap-2 min-w-0">
          {/* Segmented Tab Controls (Horizontally scrollable without scrollbars) */}
          <div className="flex items-center gap-1 p-1 bg-zinc-100 dark:bg-zinc-900 rounded-xl border border-zinc-200/80 dark:border-zinc-800 min-w-0">
            <button
              onClick={() => setCurrentTab("library")}
              aria-label={t("Icon Library")}
              aria-pressed={currentTab === "library"}
              className={`px-2.5 sm:px-3 py-1.5 text-xs font-semibold rounded-lg transition-all flex items-center gap-1.5 shrink-0 whitespace-nowrap ${
                currentTab === "library"
                  ? "bg-white dark:bg-zinc-800 text-blue-600 dark:text-blue-400 shadow-xs"
                  : "text-zinc-600 dark:text-zinc-400 hover:text-zinc-900 dark:hover:text-zinc-100"
              }`}
            >
              <Sparkles className="w-3.5 h-3.5 shrink-0" />
              <span className="hidden min-[1200px]:inline">{t("Icon Library")}</span>
              <span className="min-[1200px]:hidden">{t("Icons")}</span>
            </button>

            <button
              onClick={() => setCurrentTab("designer")}
              aria-label={t("Icon Designer")}
              aria-pressed={currentTab === "designer"}
              className={`px-2.5 sm:px-3 py-1.5 text-xs font-semibold rounded-lg transition-all flex items-center gap-1.5 shrink-0 whitespace-nowrap ${
                currentTab === "designer"
                  ? "bg-white dark:bg-zinc-800 text-blue-600 dark:text-blue-400 shadow-xs"
                  : "text-zinc-600 dark:text-zinc-400 hover:text-zinc-900 dark:hover:text-zinc-100"
              }`}
            >
              <Wand2 className="w-3.5 h-3.5 shrink-0" />
              <span className="hidden min-[1200px]:inline">{t("Icon Designer")}</span>
              <span className="min-[1200px]:hidden">{t("Designer")}</span>
            </button>

            <button
              onClick={() => setCurrentTab("import_image")}
              aria-label={t("Import Image")}
              aria-pressed={currentTab === "import_image"}
              className={`px-2.5 sm:px-3 py-1.5 text-xs font-semibold rounded-lg transition-all flex items-center gap-1.5 shrink-0 whitespace-nowrap ${
                currentTab === "import_image"
                  ? "bg-white dark:bg-zinc-800 text-blue-600 dark:text-blue-400 shadow-xs"
                  : "text-zinc-600 dark:text-zinc-400 hover:text-zinc-900 dark:hover:text-zinc-100"
              }`}
            >
              <Image className="w-3.5 h-3.5 shrink-0" />
              <span className="hidden min-[1200px]:inline">{t("Import Image")}</span>
              <span className="min-[1200px]:hidden">{t("Import")}</span>
            </button>
          </div>

          {/* Action Buttons: Repair + Updates + Theme */}
          <div className="flex items-center gap-1.5 sm:gap-2 shrink-0">
            {/* Shell Icon Repair Button */}
            <button
              onClick={handleRepairIcons}
              disabled={isRepairing || isApplying || isSelectingFolder}
              aria-label={t(isRepairing ? "Repairing..." : "Repair Icons")}
              title={t("Rebuild Windows icon cache and refresh shell")}
              className="px-2 sm:px-2.5 py-1.5 text-xs font-medium text-zinc-600 dark:text-zinc-400 hover:text-zinc-900 dark:hover:text-zinc-100 hover:bg-zinc-100 dark:hover:bg-zinc-900 rounded-lg transition-colors border border-zinc-200 dark:border-zinc-800 flex items-center gap-1.5 disabled:opacity-50"
            >
              {isRepairing ? (
                <>
                  <Loader2 className="w-3.5 h-3.5 animate-spin text-blue-500" />
                  <span className="hidden min-[1200px]:inline">{t("Repairing...")}</span>
                </>
              ) : (
                <>
                  <Wrench className="w-3.5 h-3.5 text-zinc-500" />
                  <span className="hidden min-[1200px]:inline">{t("Repair Icons")}</span>
                </>
              )}
            </button>

            <button
              onClick={() => updater.checkForUpdates(true)}
              disabled={updater.status.state === "checking" || updater.status.state === "downloading"}
              aria-label={t("Check for application updates")}
              title={t("Check for application updates")}
              className="px-2 sm:px-2.5 py-1.5 text-xs font-medium text-zinc-600 dark:text-zinc-400 hover:text-zinc-900 dark:hover:text-zinc-100 hover:bg-zinc-100 dark:hover:bg-zinc-900 rounded-lg transition-colors border border-zinc-200 dark:border-zinc-800 flex items-center gap-1.5 disabled:opacity-50"
            >
              {updater.status.state === "checking" ? (
                <>
                  <Loader2 className="w-3.5 h-3.5 animate-spin text-blue-500" />
                  <span className="hidden min-[1200px]:inline">{t("Checking...")}</span>
                </>
              ) : (
                <>
                  <ArrowDownCircle className="w-3.5 h-3.5" />
                  <span className="hidden min-[1200px]:inline">{t("Updates")}</span>
                </>
              )}
            </button>

            {/* Theme Toggle Button */}
            <button
              onClick={toggleTheme}
              className="p-1.5 sm:p-2 text-zinc-600 dark:text-zinc-400 hover:text-zinc-900 dark:hover:text-zinc-100 hover:bg-zinc-100 dark:hover:bg-zinc-900 rounded-lg transition-colors border border-zinc-200 dark:border-zinc-800"
              title={t(theme === "dark" ? "Switch to light theme" : "Switch to dark theme")}
            >
              {theme === "dark" ? (
                <Sun className="w-4 h-4 text-amber-400" />
              ) : (
                <Moon className="w-4 h-4 text-zinc-600" />
              )}
            </button>
          </div>
        </header>

        {/* Update Notification Banners */}
        {updater.status.state === "available" && (
          <div className="mx-5 mt-3 p-3 bg-blue-50 dark:bg-blue-950/50 border border-blue-200 dark:border-blue-900 rounded-xl flex items-center justify-between shadow-xs">
            <div className="flex items-center gap-2.5">
              <Download className="w-4 h-4 text-blue-600 dark:text-blue-400 shrink-0" />
              <div>
                <p className="text-xs font-semibold text-blue-900 dark:text-blue-200">
                  {t("FolderPainter v{version} is ready", { version: updater.status.version ?? "" })}
                </p>
                <p className="text-[11px] text-blue-700 dark:text-blue-300">
                  {updater.status.body || t("New features and enhancements are ready. Update now and restart?")}
                </p>
              </div>
            </div>
            <div className="flex items-center gap-2">
              <button
                onClick={updater.downloadAndInstallUpdate}
                className="px-3 py-1.5 bg-blue-600 hover:bg-blue-700 text-white text-xs font-semibold rounded-lg transition-colors shadow-xs"
              >
                {t("Update & Restart")}
              </button>
              <button
                onClick={updater.dismiss}
                className="px-2.5 py-1.5 text-xs font-medium text-zinc-600 dark:text-zinc-400 hover:text-zinc-900 dark:hover:text-zinc-100 hover:bg-zinc-200/50 dark:hover:bg-zinc-800 rounded-lg transition-colors"
              >
                {t("Later")}
              </button>
            </div>
          </div>
        )}

        {updater.status.state === "downloading" && (
          <div className="mx-5 mt-3 p-3 bg-blue-50 dark:bg-blue-950/50 border border-blue-200 dark:border-blue-900 rounded-xl flex items-center gap-3 shadow-xs">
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
            <button onClick={updater.dismiss} className="text-emerald-600 hover:text-emerald-800">
              <X className="w-3.5 h-3.5" />
            </button>
          </div>
        )}

        {updater.status.state === "error" && (
          <div className="mx-5 mt-3 p-2.5 bg-rose-50 dark:bg-rose-950/40 border border-rose-200 dark:border-rose-800 rounded-xl flex items-center justify-between text-xs text-rose-800 dark:text-rose-300">
            <div className="flex items-center gap-2">
              <AlertCircle className="w-4 h-4 text-rose-600 shrink-0" />
              <span title={updater.status.error}>{t("Update check failed.")}</span>
            </div>
            <button onClick={updater.dismiss} className="text-rose-600 hover:text-rose-800">
              <X className="w-3.5 h-3.5" />
            </button>
          </div>
        )}

        {/* Tab Content Body */}
        <section className="flex-1 overflow-hidden px-3 py-3 min-[1000px]:p-5">
          {currentTab === "library" && (
            <IconLibraryTab
              selectedCatalogId={selectedCatalogId}
              onSelectIcon={selectRemoteIcon}
            />
          )}

          <div hidden={currentTab !== "designer"} className="h-full">
            <IconDesignerTab onSelectDesignedIcon={stageDesign} onEdited={setDesignEdited}
              staged={designSelected && !designEdited} generating={isStagingDesign} onGeneratingChange={setIsStagingDesign} />
          </div>

          {currentTab === "import_image" && (
            <div className="overflow-y-auto h-full pr-2">
              <CustomIconTab selectedIconPath={selectedIconPath} onSelectIcon={selectCustomImagePath} />
            </div>
          )}
        </section>
      </main>

      {/* Visual Recent Updates History Modal */}
      <dialog ref={historyDialog} aria-labelledby="history-title" onClose={() => historyButton.current?.focus()}
        className="m-auto w-[calc(100%-2rem)] max-w-lg overflow-hidden rounded-2xl border border-zinc-200 bg-white text-zinc-900 shadow-xl backdrop:bg-black/50 backdrop:backdrop-blur-xs dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-100">
          <div className="flex max-h-[80vh] flex-col">
            <div className="p-4 border-b border-zinc-200 dark:border-zinc-800 flex items-center justify-between">
              <div>
                <h3 id="history-title" className="text-sm font-bold text-zinc-900 dark:text-zinc-100">
                  {t("Recent Icon Updates")}
                </h3>
                <p className="text-xs text-zinc-500 dark:text-zinc-400">
                  {t("Visual history of folder customization changes.")}
                </p>
              </div>
              <button
                onClick={() => historyDialog.current?.close()}
                aria-label={t("Close")}
                autoFocus
                className="p-1.5 text-zinc-500 hover:text-zinc-700 dark:text-zinc-400 dark:hover:text-zinc-200 rounded-lg"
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
                          onClick={async () => {
                            if (entry.id) {
                              await undoSpecificEntry(entry.id);
                            } else {
                              await undo();
                            }
                          }}
                          disabled={isApplying}
                          title={t("Undo icon change for {folder}", { folder: entry.folder_name || t("this folder") })}
                          className="px-2.5 py-1 text-[11px] font-medium bg-zinc-900 text-white dark:bg-zinc-100 dark:text-zinc-900 rounded-lg hover:opacity-90 disabled:opacity-40 transition-opacity flex items-center gap-1 shadow-2xs cursor-pointer"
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
                onClick={() => historyDialog.current?.close()}
                className="px-3 py-1.5 text-xs font-medium text-zinc-600 dark:text-zinc-300 hover:bg-zinc-200 dark:hover:bg-zinc-800 rounded-lg transition-colors"
              >
                {t("Close")}
              </button>
            </div>
          </div>
      </dialog>
    </div>
  );
}
