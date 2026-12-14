import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { useLanguage } from "../lib/i18n";
import {
  applyIcon,
  applyIconBatch,
  cancelCurrentOperation,
  dismissHistoryEntry,
  downloadAndConvertIcon,
  getDefaultFolderPreview,
  getFolderCurrentDesign,
  getFolderCurrentIconPreview,
  getIconPreviewDataUrl,
  getUndoState,
  recoverInterruptedOperation,
  redoLast,
  restoreIcon,
  restoreIconBatch,
  takeLaunchFolder,
  undoLast,
  undoSpecific,
} from "../lib/invoke";
import { memoryBlobCache, resolveIconUrl } from "../components/CachedIconImage";
import type {
  FolderDesignInfo,
  OperationProgressPayload,
  StagedDesignMeta,
  UndoActionOutcome,
  UndoStateInfo,
} from "../lib/types";

export interface StatusMessage {
  text: string;
  type: "success" | "error" | "info";
}

export interface ConflictPromptState {
  mode: "last" | "specific" | "redo";
  entryId?: string;
  outcome: UndoActionOutcome;
}

function dedupeFolderPaths(paths: string[]): string[] {
  const seen = new Set<string>();
  const result: string[] = [];
  for (const raw of paths) {
    const trimmed = raw.trim();
    if (!trimmed) continue;
    const key = trimmed.toLowerCase();
    if (seen.has(key)) continue;
    seen.add(key);
    result.push(trimmed);
  }
  return result;
}

export function useFolderIcon() {
  const { t } = useLanguage();
  const [selectedFolders, setSelectedFolders] = useState<string[]>([]);
  const [selectedFolder, setSelectedFolder] = useState<string | null>(null);
  const [currentFolderIcon, setCurrentFolderIcon] = useState<string | null>(null);
  const [folderCurrentPreviewUrl, setFolderCurrentPreviewUrl] = useState<string | null>(null);
  const [folderDesignInfo, setFolderDesignInfo] = useState<FolderDesignInfo | null>(null);
  const [showingFolderCurrentIcon, setShowingFolderCurrentIcon] = useState<boolean>(false);
  const [selectedIconPath, setSelectedIconPath] = useState<string | null>(null);
  const [stagedDesign, setStagedDesign] = useState<StagedDesignMeta | null>(null);
  const [previewColorHex, setPreviewColorHex] = useState<string | null>(null);
  const [previewImageUrl, setPreviewImageUrl] = useState<string | null>(null);
  const [applyToSubfolders, setApplyToSubfolders] = useState<boolean>(false);
  const [portableMode, setPortableMode] = useState<boolean>(false);
  const [libraryRefreshToken, setLibraryRefreshToken] = useState<number>(0);
  const [isApplying, setIsApplying] = useState(false);
  const [isPreparingIcon, setIsPreparingIcon] = useState(false);
  const [progressInfo, setProgressInfo] = useState<OperationProgressPayload | null>(null);
  const [pendingConflict, setPendingConflict] = useState<ConflictPromptState | null>(null);
  const [undoInfo, setUndoInfo] = useState<UndoStateInfo>({
    can_undo: false,
    can_redo: false,
    undo_count: 0,
    redo_count: 0,
    last_undo: null,
    last_redo: null,
    undo_stack: [],
    redo_stack: [],
    interrupted_operations: [],
    storage_warning: null,
  });
  const [statusMessage, setStatusMessage] = useState<StatusMessage | null>(null);
  const selectedFolderRef = useRef<string | null>(selectedFolder);
  const selectedFoldersRef = useRef<string[]>(selectedFolders);
  const selectedIconPathRef = useRef<string | null>(selectedIconPath);
  const folderLoadSeqRef = useRef<number>(0);
  const remoteSelectSeqRef = useRef<number>(0);

  useEffect(() => {
    selectedFolderRef.current = selectedFolder;
  }, [selectedFolder]);

  useEffect(() => {
    selectedFoldersRef.current = selectedFolders;
  }, [selectedFolders]);

  useEffect(() => {
    selectedIconPathRef.current = selectedIconPath;
  }, [selectedIconPath]);

  const refreshUndoState = async () => {
    try {
      const state = await getUndoState();
      setUndoInfo(state);
    } catch {
      // Handled when commands explicitly run
    }
  };

  const loadFolderIcon = async (
    folder: string,
    setAsActivePreview = true,
    clearIfMissing = false
  ) => {
    const reqId = ++folderLoadSeqRef.current;
    try {
      let designInfo: FolderDesignInfo | undefined;
      try {
        designInfo = await getFolderCurrentDesign(folder);
      } catch (innerErr: unknown) {
        if (typeof innerErr === "string" && innerErr.includes("Folder does not exist:")) {
          throw innerErr;
        }
      }
      const preview =
        designInfo && typeof designInfo.has_custom_icon === "boolean"
          ? designInfo
          : await getFolderCurrentIconPreview(folder).then((basic) => ({
              ...basic,
              resolved_icon_path: null,
              ico_sha256: null,
              has_editable_design: false,
              design_json: null,
              source_icon_id: null,
              source_icon_name: null,
              is_library_icon_current: false,
            }));
      if (reqId !== folderLoadSeqRef.current) {
        return null;
      }
      setCurrentFolderIcon(preview.icon_path);
      setFolderCurrentPreviewUrl(preview.preview_data_url);
      setFolderDesignInfo(preview);
      if (setAsActivePreview) {
        setPreviewImageUrl(preview.preview_data_url);
        setPreviewColorHex(null);
        setSelectedIconPath(null);
        setStagedDesign(null);
        setShowingFolderCurrentIcon(true);
      }
      return preview;
    } catch (err: unknown) {
      if (reqId !== folderLoadSeqRef.current) {
        return null;
      }
      const errText =
        typeof err === "string" ? err : t("Cannot inspect folder: {folder}", { folder });
      const missingFolder =
        typeof err === "string" && err.includes("Folder does not exist:");
      if (clearIfMissing && missingFolder) {
        setSelectedFolder(null);
        setCurrentFolderIcon(null);
        setFolderCurrentPreviewUrl(null);
        setFolderDesignInfo(null);
        setSelectedIconPath(null);
        setStagedDesign(null);
        setPreviewColorHex(null);
        setShowingFolderCurrentIcon(false);
        setStatusMessage({
          text: t('Selected folder "{folder}" no longer exists.', { folder }),
          type: "info",
        });
        return null;
      }
      setCurrentFolderIcon(null);
      setFolderCurrentPreviewUrl(null);
      setFolderDesignInfo(null);
      setStatusMessage({
        text: errText,
        type: "error",
      });
      return null;
    }
  };

  useEffect(() => {
    refreshUndoState();
    getDefaultFolderPreview()
      .then((url) => {
        setPreviewImageUrl((prev) => prev || url);
      })
      .catch(() => {});

    takeLaunchFolder()
      .then((folder) => {
        if (folder) {
          selectFolder(folder);
        }
      })
      .catch(() => {});

    let disposed = false;
    let unlistenOpen: (() => void) | undefined;
    let unlistenHistory: (() => void) | undefined;
    let unlistenProgress: (() => void) | undefined;

    listen<string>("open-folder-request", (event) => {
      if (event.payload) {
        selectFolder(event.payload);
      }
    })
      .then((fn) => {
        if (disposed) fn();
        else unlistenOpen = fn;
      })
      .catch(() => {});

    listen("history-updated", () => {
      refreshUndoState();
      if (selectedFolderRef.current) {
        loadFolderIcon(selectedFolderRef.current, !selectedIconPathRef.current, true);
      }
    })
      .then((fn) => {
        if (disposed) fn();
        else unlistenHistory = fn;
      })
      .catch(() => {});

    listen<OperationProgressPayload>("operation-progress", (event) => {
      setProgressInfo(event.payload);
    })
      .then((fn) => {
        if (disposed) fn();
        else unlistenProgress = fn;
      })
      .catch(() => {});

    return () => {
      disposed = true;
      unlistenOpen?.();
      unlistenHistory?.();
      unlistenProgress?.();
    };
  }, []);

  const clearFolders = async () => {
    folderLoadSeqRef.current += 1;
    selectedFoldersRef.current = [];
    setSelectedFolders([]);
    selectedFolderRef.current = null;
    setSelectedFolder(null);
    setCurrentFolderIcon(null);
    setFolderCurrentPreviewUrl(null);
    setFolderDesignInfo(null);
    setSelectedIconPath(null);
    setStagedDesign(null);
    setPreviewColorHex(null);
    setShowingFolderCurrentIcon(false);
    const defaultPreview = await getDefaultFolderPreview().catch(() => null);
    if (defaultPreview) {
      setPreviewImageUrl(defaultPreview);
    }
  };

  const selectFolders = async (folders: string[], append = false) => {
    setStatusMessage(null);
    const cleaned = dedupeFolderPaths(folders);
    if (!append) {
      if (cleaned.length === 0) {
        await clearFolders();
        return;
      }
      selectedFoldersRef.current = cleaned;
      setSelectedFolders(cleaned);
      selectedFolderRef.current = cleaned[0];
      setSelectedFolder(cleaned[0]);
      await loadFolderIcon(cleaned[0], !selectedIconPathRef.current);
      return;
    }

    if (cleaned.length === 0) return;
    const merged = dedupeFolderPaths([...selectedFoldersRef.current, ...cleaned]);
    selectedFoldersRef.current = merged;
    setSelectedFolders(merged);
    if (!selectedFolderRef.current) {
      selectedFolderRef.current = merged[0];
      setSelectedFolder(merged[0]);
      await loadFolderIcon(merged[0], !selectedIconPathRef.current);
    }
  };

  const addFolders = async (folders: string[]) => {
    await selectFolders(folders, true);
  };

  const removeFolder = async (folder: string) => {
    setStatusMessage(null);
    const key = folder.trim().toLowerCase();
    const next = selectedFoldersRef.current.filter((item) => item.toLowerCase() !== key);
    if (next.length === 0) {
      await clearFolders();
      return;
    }
    selectedFoldersRef.current = next;
    setSelectedFolders(next);
    if (selectedFolderRef.current?.toLowerCase() === key) {
      selectedFolderRef.current = next[0];
      setSelectedFolder(next[0]);
      await loadFolderIcon(next[0], !selectedIconPathRef.current);
    }
  };

  const previewFolder = async (folder: string) => {
    selectedFolderRef.current = folder;
    setSelectedFolder(folder);
    await loadFolderIcon(folder, !selectedIconPathRef.current);
  };

  const selectFolder = async (folder: string) => {
    if (!folder) {
      await clearFolders();
      return;
    }
    await selectFolders([folder], false);
  };

  const selectColorPreset = (
    iconPath: string,
    previewUrl: string,
    colorHex?: string,
    designMeta?: StagedDesignMeta | null
  ) => {
    remoteSelectSeqRef.current += 1;
    setSelectedIconPath(iconPath);
    setStagedDesign(designMeta ?? null);
    setPreviewImageUrl(previewUrl);
    setPreviewColorHex(colorHex || null);
    setShowingFolderCurrentIcon(false);
    setIsPreparingIcon(false);
  };

  const selectRemoteIcon = async (assetUrl: string) => {
    const reqId = ++remoteSelectSeqRef.current;
    const prevPreviewUrl = previewImageUrl;
    const prevColorHex = previewColorHex;
    const prevShowingCurrent = showingFolderCurrentIcon;
    const cachedBlob = memoryBlobCache.get(assetUrl);

    setStagedDesign(null);
    setPreviewImageUrl(cachedBlob || assetUrl);
    setPreviewColorHex(null);
    setShowingFolderCurrentIcon(false);
    setIsPreparingIcon(true);

    if (!cachedBlob) {
      resolveIconUrl(assetUrl).then((resolved) => {
        if (reqId === remoteSelectSeqRef.current) {
          setPreviewImageUrl((prev) => (prev === assetUrl ? resolved : prev));
        }
      });
    }

    try {
      const localIcoPath = await downloadAndConvertIcon(assetUrl);
      if (reqId !== remoteSelectSeqRef.current) return;
      setSelectedIconPath(localIcoPath);
      const previewDataUrl = await getIconPreviewDataUrl(localIcoPath).catch(() => null);
      if (reqId !== remoteSelectSeqRef.current) return;
      if (previewDataUrl) {
        setPreviewImageUrl(previewDataUrl);
      }
    } catch (err: unknown) {
      if (reqId !== remoteSelectSeqRef.current) return;
      setPreviewImageUrl(prevPreviewUrl);
      setPreviewColorHex(prevColorHex);
      setShowingFolderCurrentIcon(prevShowingCurrent);
      setStatusMessage({
        text: typeof err === "string" ? err : "Failed to prepare icon asset.",
        type: "error",
      });
    } finally {
      if (reqId === remoteSelectSeqRef.current) {
        setIsPreparingIcon(false);
      }
    }
  };

  const resetToDefaultIcon = async () => {
    const reqId = ++remoteSelectSeqRef.current;
    setIsPreparingIcon(false);
    setSelectedIconPath(null);
    setStagedDesign(null);
    setPreviewColorHex(null);
    if (selectedFolder && currentFolderIcon) {
      setShowingFolderCurrentIcon(true);
      if (folderCurrentPreviewUrl) {
        setPreviewImageUrl(folderCurrentPreviewUrl);
        return;
      }
    } else {
      setShowingFolderCurrentIcon(Boolean(selectedFolder && !currentFolderIcon));
    }
    const defaultPreview = await getDefaultFolderPreview().catch(() => null);
    if (reqId !== remoteSelectSeqRef.current) return;
    if (defaultPreview) {
      setPreviewImageUrl(defaultPreview);
    }
  };

  const selectCustomImagePath = (
    iconPath: string,
    previewUrl: string,
    designMeta?: StagedDesignMeta | null
  ) => {
    remoteSelectSeqRef.current += 1;
    setSelectedIconPath(iconPath);
    setStagedDesign(designMeta ?? null);
    setPreviewImageUrl(previewUrl);
    setPreviewColorHex(null);
    setShowingFolderCurrentIcon(false);
    setIsPreparingIcon(false);
  };

  const formatBatchOutcome = (
    res: Awaited<ReturnType<typeof applyIcon>>,
    actionVerb: "applied" | "restored"
  ): StatusMessage => {
    if (res.status === "completed") {
      if (actionVerb === "applied") {
        if (res.skipped > 0) {
          return {
            text:
              res.succeeded === 1
                ? t("Applied icon to 1 folder ({skipped} reparse/junction skipped).", {
                    skipped: res.skipped,
                  })
                : t("Applied icon to {count} folders ({skipped} reparse/junction skipped).", {
                    count: res.succeeded,
                    skipped: res.skipped,
                  }),
            type: "success",
          };
        }
        return {
          text:
            res.succeeded === 1
              ? t("Applied icon to 1 folder.")
              : t("Applied icon to {count} folders.", { count: res.succeeded }),
          type: "success",
        };
      }
      if (res.skipped > 0) {
        return {
          text:
            res.succeeded === 1
              ? t("Restored default icon for 1 folder ({skipped} reparse/junction skipped).", {
                  skipped: res.skipped,
                })
              : t(
                  "Restored default icon for {count} folders ({skipped} reparse/junction skipped).",
                  { count: res.succeeded, skipped: res.skipped }
                ),
          type: "success",
        };
      }
      return {
        text:
          res.succeeded === 1
            ? t("Restored default icon for 1 folder.")
            : t("Restored default icon for {count} folders.", { count: res.succeeded }),
        type: "success",
      };
    }
    if (res.status === "cancelled") {
      return {
        text:
          res.rolled_back === 1
            ? t("Operation cancelled and rolled back across 1 folder.")
            : t("Operation cancelled and rolled back across {count} folders.", {
                count: res.rolled_back,
              }),
        type: "info",
      };
    }
    if (res.status === "rolled_back") {
      const errorText = res.error_summary || t("error");
      return {
        text:
          res.rolled_back === 1
            ? t("Failed ({error}). Cleanly rolled back 1 folder.", { error: errorText })
            : t("Failed ({error}). Cleanly rolled back {count} folders.", {
                error: errorText,
                count: res.rolled_back,
              }),
        type: "error",
      };
    }
    return {
      text: t("Partial failure: {succeeded} modified, {rolled_back} rolled back, {failed} failed. {error}", {
        succeeded: res.succeeded,
        rolled_back: res.rolled_back,
        failed: res.failed,
        error: res.error_summary || "",
      }),
      type: "error",
    };
  };

  const apply = async () => {
    const targets =
      selectedFoldersRef.current.length > 0
        ? selectedFoldersRef.current
        : selectedFolder
          ? [selectedFolder]
          : [];
    if (targets.length === 0) {
      setStatusMessage({ text: t("Select a target folder first."), type: "error" });
      return;
    }
    if (!selectedIconPath) {
      setStatusMessage({ text: t("Select an icon or color first."), type: "error" });
      return;
    }

    setIsApplying(true);
    setProgressInfo(null);
    setStatusMessage(null);

    try {
      const res =
        targets.length === 1
          ? await applyIcon(
              targets[0],
              selectedIconPath,
              applyToSubfolders,
              portableMode,
              stagedDesign?.designJson ?? null,
              stagedDesign?.sourceIconId ?? null
            )
          : await applyIconBatch(
              targets,
              selectedIconPath,
              applyToSubfolders,
              portableMode,
              stagedDesign?.designJson ?? null,
              stagedDesign?.sourceIconId ?? null
            );
      await loadFolderIcon(selectedFolderRef.current || targets[0], true);
      await refreshUndoState();
      if (res.status === "completed") {
        setLibraryRefreshToken((prev) => prev + 1);
      }
      setStatusMessage(formatBatchOutcome(res, "applied"));
    } catch (err: unknown) {
      setStatusMessage({
        text: typeof err === "string" ? err : t("Failed to apply icon."),
        type: "error",
      });
    } finally {
      setIsApplying(false);
      setProgressInfo(null);
    }
  };

  const restore = async () => {
    const targets =
      selectedFoldersRef.current.length > 0
        ? selectedFoldersRef.current
        : selectedFolder
          ? [selectedFolder]
          : [];
    if (targets.length === 0) {
      setStatusMessage({ text: t("Select a target folder first."), type: "error" });
      return;
    }

    setIsApplying(true);
    setProgressInfo(null);
    setStatusMessage(null);

    try {
      const res =
        targets.length === 1
          ? await restoreIcon(targets[0], applyToSubfolders)
          : await restoreIconBatch(targets, applyToSubfolders);
      if (res.status === "completed") {
        setSelectedIconPath(null);
        setStagedDesign(null);
        setPreviewColorHex(null);
      }
      await loadFolderIcon(selectedFolderRef.current || targets[0], true);
      await refreshUndoState();
      setStatusMessage(formatBatchOutcome(res, "restored"));
    } catch (err: unknown) {
      setStatusMessage({
        text: typeof err === "string" ? err : t("Failed to restore default icon."),
        type: "error",
      });
    } finally {
      setIsApplying(false);
      setProgressInfo(null);
    }
  };

  const cancelOperation = async () => {
    await cancelCurrentOperation().catch(() => {});
  };

  const handleUndoOutcome = async (
    outcome: UndoActionOutcome,
    mode: "last" | "specific" | "redo",
    entryId?: string,
    pastTense?: "Reverted" | "Redid"
  ) => {
    if (outcome.status === "conflict" || outcome.status === "legacy_unrecoverable") {
      setPendingConflict({ mode, entryId, outcome });
      return outcome.entry;
    }
    if (outcome.status === "completed" && outcome.entry) {
      if (mode !== "specific" || (selectedFolder && selectedFolder.toLowerCase() === outcome.entry.folder_path.toLowerCase())) {
        setSelectedFolder(outcome.entry.folder_path);
        await loadFolderIcon(outcome.entry.folder_path, true);
      }
      await refreshUndoState();
      const folderName =
        outcome.entry.folder_name ||
        outcome.entry.folder_path.split(/[\\/]/).filter(Boolean).pop() ||
        outcome.entry.folder_path;
      const countNote =
        outcome.entry.affected_count && outcome.entry.affected_count > 1
          ? ` (${t("{count} folders", { count: outcome.entry.affected_count })})`
          : outcome.entry.recursive
          ? ` (${t("Subfolders included")})`
          : "";
      setStatusMessage({
        text:
          pastTense === "Redid"
            ? t('Redid icon change for "{folder}".{note}', {
                folder: folderName,
                note: countNote,
              })
            : t('Reverted icon change for "{folder}".{note}', {
                folder: folderName,
                note: countNote,
              }),
        type: "info",
      });
      return outcome.entry;
    }
    return null;
  };

  const undo = async (force = false) => {
    setIsApplying(true);
    setStatusMessage(null);
    try {
      const outcome = await undoLast(force);
      return await handleUndoOutcome(outcome, "last", undefined, "Reverted");
    } catch (err: unknown) {
      setStatusMessage({
        text: typeof err === "string" ? err : t("Failed to undo action."),
        type: "error",
      });
      return null;
    } finally {
      setIsApplying(false);
    }
  };

  const redo = async (force = false) => {
    setIsApplying(true);
    setStatusMessage(null);
    try {
      const outcome = await redoLast(force);
      return await handleUndoOutcome(outcome, "redo", undefined, "Redid");
    } catch (err: unknown) {
      setStatusMessage({
        text: typeof err === "string" ? err : t("Failed to redo action."),
        type: "error",
      });
      return null;
    } finally {
      setIsApplying(false);
    }
  };

  const undoSpecificEntry = async (entryId: string, force = false) => {
    setIsApplying(true);
    setStatusMessage(null);
    try {
      const outcome = await undoSpecific(entryId, force);
      return await handleUndoOutcome(outcome, "specific", entryId, "Reverted");
    } catch (err: unknown) {
      setStatusMessage({
        text: typeof err === "string" ? err : t("Failed to undo action."),
        type: "error",
      });
      return null;
    } finally {
      setIsApplying(false);
    }
  };

  const resolveConflictPrompt = async (action: "force" | "dismiss" | "cancel") => {
    const prompt = pendingConflict;
    setPendingConflict(null);
    if (!prompt || action === "cancel") return;

    if (action === "dismiss" && prompt.outcome.entry?.id) {
      await dismissHistoryEntry(prompt.outcome.entry.id);
      await refreshUndoState();
      setStatusMessage({ text: t("Legacy or conflicted history entry dismissed."), type: "info" });
      return;
    }

    if (action === "force") {
      if (prompt.mode === "last") await undo(true);
      else if (prompt.mode === "redo") await redo(true);
      else if (prompt.mode === "specific" && prompt.entryId) {
        await undoSpecificEntry(prompt.entryId, true);
      }
    }
  };

  const recoverInterrupted = async (
    operationId: string,
    strategy: "rollback" | "keep" | "dismiss"
  ) => {
    setIsApplying(true);
    try {
      const res = await recoverInterruptedOperation(operationId, strategy);
      await refreshUndoState();
      if (selectedFolderRef.current) {
        await loadFolderIcon(selectedFolderRef.current, true);
      }
      setStatusMessage({
        text:
          strategy === "rollback"
            ? res.rolled_back === 1
              ? t("Rolled back 1 folder from interrupted operation.")
              : t("Rolled back {count} folders from interrupted operation.", {
                  count: res.rolled_back,
                })
            : strategy === "keep"
            ? t("Recovered {count} partial changes onto undo history.", {
                count: res.succeeded,
              })
            : t("Dismissed interrupted operation record."),
        type: res.failed > 0 ? "error" : "info",
      });
    } catch (err: unknown) {
      setStatusMessage({
        text: typeof err === "string" ? err : t("Failed recovering interrupted operation."),
        type: "error",
      });
    } finally {
      setIsApplying(false);
    }
  };

  const bumpLibraryRefresh = useCallback(() => {
    setLibraryRefreshToken((prev) => prev + 1);
  }, []);

  const showStatus = useCallback((msg: StatusMessage) => {
    setStatusMessage(msg);
  }, []);

  const clearStatus = useCallback(() => {
    setStatusMessage(null);
  }, []);

  return {
    selectedFolders,
    selectedFolder,
    currentFolderIcon,
    folderCurrentPreviewUrl,
    folderDesignInfo,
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
    selectFolder,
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
    refreshUndoState,
  };
}
