import { useEffect, useRef, useState } from "react";
import {
  applyIcon,
  downloadAndConvertIcon,
  getDefaultFolderPreview,
  getFolderCurrentIconPreview,
  getIconPreviewDataUrl,
  getUndoState,
  redoLast,
  restoreIcon,
  undoLast,
  undoSpecific,
} from "../lib/invoke";
import type { FolderIconPreview, UndoStateInfo } from "../lib/types";

export interface StatusMessage {
  text: string;
  type: "success" | "error" | "info";
  detail?: string;
  values?: Record<string, string | number>;
}

export function useFolderIcon() {
  const [selectedFolder, setSelectedFolder] = useState<string | null>(null);
  const [currentFolderIcon, setCurrentFolderIcon] = useState<string | null>(null);
  const [folderCurrentPreviewUrl, setFolderCurrentPreviewUrl] = useState<string | null>(null);
  const [showingFolderCurrentIcon, setShowingFolderCurrentIcon] = useState<boolean>(false);
  const [selectedIconPath, setSelectedIconPath] = useState<string | null>(null);
  const [previewColorHex, setPreviewColorHex] = useState<string | null>(null);
  const [previewImageUrl, setPreviewImageUrl] = useState<string | null>(null);
  const [applyToSubfolders, setApplyToSubfolders] = useState<boolean>(false);
  const [isApplying, setIsApplying] = useState(false);
  const [lastApplied, setLastApplied] = useState<{
    folder: string; selection: string; installedIcon: string | null; recursive: boolean;
  } | null>(null);
  const appliedToTarget = Boolean(lastApplied && lastApplied.folder === selectedFolder &&
    lastApplied.selection === selectedIconPath && lastApplied.installedIcon === currentFolderIcon &&
    lastApplied.recursive === applyToSubfolders);
  const [isSelectingFolder, setIsSelectingFolder] = useState(false);
  const [isPreparingIcon, setIsPreparingIcon] = useState(false);
  const [selectedCatalogId, setSelectedCatalogId] = useState<string | null>(null);
  const selectionVersion = useRef(0);
  const folderVersion = useRef(0);
  const folderSelectionVersion = useRef(0);
  const targetFolder = useRef<string | null>(null);
  const [undoInfo, setUndoInfo] = useState<UndoStateInfo>({
    can_undo: false,
    can_redo: false,
    undo_count: 0,
    redo_count: 0,
    last_undo: null,
    last_redo: null,
    undo_stack: [],
    redo_stack: [],
  });
  const [statusMessage, setStatusMessage] = useState<StatusMessage | null>(null);

  const setTargetFolder = (folder: string | null) => {
    targetFolder.current = folder;
    setSelectedFolder(folder);
  };

  const refreshUndoState = async () => {
    try {
      const state = await getUndoState();
      setUndoInfo(state);
    } catch {
      // Ignored
    }
  };

  const updateFolderPreview = (preview: FolderIconPreview, setAsActivePreview: boolean) => {
    setCurrentFolderIcon(preview.icon_path);
    setFolderCurrentPreviewUrl(preview.preview_data_url);
    if (setAsActivePreview) {
      setSelectedCatalogId(null);
      setPreviewImageUrl(preview.preview_data_url);
      setPreviewColorHex(null);
      setSelectedIconPath(null);
      setShowingFolderCurrentIcon(true);
    }
  };

  const loadFolderIcon = async (folder: string, setAsActivePreview = true) => {
    if (targetFolder.current !== folder) return null;
    const folderRequest = ++folderVersion.current;
    const selection = selectionVersion.current;
    try {
      const preview = await getFolderCurrentIconPreview(folder);
      if (folderVersion.current !== folderRequest) return null;
      updateFolderPreview(preview, setAsActivePreview && selectionVersion.current === selection);
      return preview;
    } catch {
      if (folderVersion.current === folderRequest) {
        setCurrentFolderIcon(null);
        setFolderCurrentPreviewUrl(null);
      }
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
  }, []);

  const selectFolder = async (folder: string) => {
    const request = ++folderSelectionVersion.current;
    setStatusMessage(null);
    if (!folder) {
      setIsSelectingFolder(false);
      folderVersion.current++;
      setTargetFolder(null);
      setCurrentFolderIcon(null);
      setFolderCurrentPreviewUrl(null);
      setShowingFolderCurrentIcon(false);
      if (selectedIconPath || isPreparingIcon) return;
      const selection = ++selectionVersion.current;
      const defaultPreview = await getDefaultFolderPreview().catch(() => null);
      if (defaultPreview && selectionVersion.current === selection) {
        setPreviewImageUrl(defaultPreview);
      }
      return;
    }

    setIsSelectingFolder(true);
    const selection = selectionVersion.current;
    try {
      const preview = await getFolderCurrentIconPreview(folder);
      if (folderSelectionVersion.current !== request) return;
      folderVersion.current++;
      setTargetFolder(folder);
      updateFolderPreview(preview, selectionVersion.current === selection && !selectedIconPath && !isPreparingIcon);
    } catch (error) {
      if (folderSelectionVersion.current !== request) return;
      setStatusMessage({ text: "Could not open the target folder.", detail: String(error), type: "error" });
    } finally {
      if (folderSelectionVersion.current === request) setIsSelectingFolder(false);
    }
  };

  const selectColorPreset = (iconPath: string, previewUrl: string, colorHex?: string) => {
    selectionVersion.current++;
    setIsPreparingIcon(false);
    setSelectedCatalogId(null);
    setStatusMessage(null);
    setSelectedIconPath(iconPath);
    setPreviewImageUrl(previewUrl);
    setPreviewColorHex(colorHex || null);
    setShowingFolderCurrentIcon(false);
  };

  const selectRemoteIcon = async (assetUrl: string, catalogId: string) => {
    const selection = ++selectionVersion.current;
    setStatusMessage(null);
    setSelectedCatalogId(catalogId);
    setSelectedIconPath(null);
    setPreviewImageUrl(assetUrl);
    setPreviewColorHex(null);
    setShowingFolderCurrentIcon(false);
    setIsPreparingIcon(true);

    try {
      const localIcoPath = await downloadAndConvertIcon(assetUrl);
      if (selectionVersion.current !== selection) return;
      setSelectedIconPath(localIcoPath);
      const previewDataUrl = await getIconPreviewDataUrl(localIcoPath).catch(() => null);
      if (previewDataUrl && selectionVersion.current === selection) {
        setPreviewImageUrl(previewDataUrl);
      }
    } catch (error) {
      if (selectionVersion.current !== selection) return;
      console.error(error);
      setSelectedCatalogId(null);
      setStatusMessage({
        text: "Failed to prepare icon asset.",
        type: "error",
      });
    } finally {
      if (selectionVersion.current === selection) setIsPreparingIcon(false);
    }
  };

  const resetToDefaultIcon = async () => {
    const selection = ++selectionVersion.current;
    setIsPreparingIcon(false);
    setSelectedCatalogId(null);
    setSelectedIconPath(null);
    setPreviewColorHex(null);
    setShowingFolderCurrentIcon(Boolean(selectedFolder && !currentFolderIcon));
    const defaultPreview = await getDefaultFolderPreview().catch(() => null);
    if (defaultPreview && selectionVersion.current === selection) {
      setPreviewImageUrl(defaultPreview);
    }
  };

  const selectCustomImagePath = (iconPath: string, previewUrl: string) => {
    selectColorPreset(iconPath, previewUrl);
  };

  const apply = async () => {
    if (!selectedFolder) {
      setStatusMessage({ text: "Select a target folder first.", type: "error" });
      return;
    }
    if (!selectedIconPath) {
      setStatusMessage({ text: "Select an icon or color first.", type: "error" });
      return;
    }

    setIsApplying(true);
    setStatusMessage(null);

    try {
      const count = await applyIcon(selectedFolder, selectedIconPath, applyToSubfolders);
      const preview = await loadFolderIcon(selectedFolder, false);
      if (preview) {
        setLastApplied({
          folder: selectedFolder, selection: selectedIconPath,
          installedIcon: preview.icon_path, recursive: applyToSubfolders,
        });
      }
      await refreshUndoState();
      setStatusMessage({
        text:
          count > 1
            ? "Applied custom icon to {count} folders."
            : "Custom icon applied successfully to folder.",
        values: { count },
        type: "success",
      });
    } catch (error) {
      console.error(error);
      setStatusMessage({
        text: "Failed to apply icon.",
        detail: String(error),
        type: "error",
      });
    } finally {
      setIsApplying(false);
    }
  };

  const restore = async () => {
    if (!selectedFolder) {
      setStatusMessage({ text: "Select a target folder first.", type: "error" });
      return;
    }

    setIsApplying(true);
    setStatusMessage(null);

    try {
      const count = await restoreIcon(selectedFolder, applyToSubfolders);
      await loadFolderIcon(selectedFolder, true);
      await refreshUndoState();
      setStatusMessage({
        text:
          count > 1
            ? "Default icon restored for {count} folders."
            : "Default folder icon restored successfully.",
        values: { count },
        type: "success",
      });
    } catch (error) {
      console.error(error);
      setStatusMessage({
        text: "Failed to restore default icon.",
        detail: String(error),
        type: "error",
      });
    } finally {
      setIsApplying(false);
    }
  };

  const undo = async () => {
    setIsApplying(true);
    setStatusMessage(null);

    try {
      const entry = await undoLast();
      if (entry) {
        setTargetFolder(entry.folder_path);
        await loadFolderIcon(entry.folder_path, true);
        await refreshUndoState();

        const folderName = entry.folder_name || entry.folder_path.split(/[\\/]/).pop() || entry.folder_path;
        setStatusMessage({
          text: entry.recursive
            ? "Reverted icon change for \"{folder}\" and its subfolders."
            : "Reverted icon change for \"{folder}\".",
          values: { folder: folderName },
          type: "info",
        });
      }
    } catch (error) {
      console.error(error);
      setStatusMessage({
        text: "Failed to undo action.",
        type: "error",
      });
    } finally {
      setIsApplying(false);
    }
  };

  const redo = async () => {
    setIsApplying(true);
    setStatusMessage(null);

    try {
      const entry = await redoLast();
      if (entry) {
        setTargetFolder(entry.folder_path);
        await loadFolderIcon(entry.folder_path, true);
        await refreshUndoState();

        const folderName = entry.folder_name || entry.folder_path.split(/[\\/]/).pop() || entry.folder_path;
        setStatusMessage({
          text: entry.recursive
            ? "Redid icon change for \"{folder}\" and its subfolders."
            : "Redid icon change for \"{folder}\".",
          values: { folder: folderName },
          type: "info",
        });
      }
    } catch (error) {
      console.error(error);
      setStatusMessage({
        text: "Failed to redo action.",
        type: "error",
      });
    } finally {
      setIsApplying(false);
    }
  };

  const undoSpecificEntry = async (entryId: string) => {
    setIsApplying(true);
    setStatusMessage(null);

    try {
      const entry = await undoSpecific(entryId);
      if (entry) {
        if (selectedFolder && selectedFolder.toLowerCase() === entry.folder_path.toLowerCase()) {
          await loadFolderIcon(entry.folder_path, true);
        }
        await refreshUndoState();

        const folderName = entry.folder_name || entry.folder_path.split(/[\\/]/).pop() || entry.folder_path;
        setStatusMessage({
          text: entry.recursive
            ? "Reverted icon change for \"{folder}\" and its subfolders."
            : "Reverted icon change for \"{folder}\".",
          values: { folder: folderName },
          type: "info",
        });
        return entry;
      }
    } catch (error) {
      console.error(error);
      setStatusMessage({
        text: "Failed to undo action.",
        type: "error",
      });
    } finally {
      setIsApplying(false);
    }
    return null;
  };

  return {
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
    selectColorPreset,
    selectRemoteIcon,
    selectCustomImagePath,
    apply,
    restore,
    resetToDefaultIcon,
    undo,
    redo,
    undoSpecificEntry,
    showStatus: (msg: StatusMessage) => setStatusMessage(msg),
    clearStatus: () => setStatusMessage(null),
    refreshUndoState,
  };
}
