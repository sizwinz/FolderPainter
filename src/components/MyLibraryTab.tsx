import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  CheckSquare,
  EyeOff,
  FileArchive,
  HardDrive,
  Heart,
  ImagePlus,
  MoreHorizontal,
  PackageCheck,
  Search,
  SlidersHorizontal,
  Trash2,
  X,
} from "lucide-react";
import { useLanguage } from "../lib/i18n";
import { PackExportModal, PackImportModal } from "./PackModals";
import { CollectionRail } from "./library/CollectionRail";
import { LegacyDiscoveryModal } from "./library/LegacyDiscoveryModal";
import { LibraryDetailsDrawer } from "./library/LibraryDetailsDrawer";
import { LibraryGrid } from "./library/LibraryGrid";
import { LibraryImportPanel } from "./library/LibraryImportPanel";
import { type DeleteIconsModalState, LibraryModals } from "./library/LibraryModals";
import { isAutoColorLegacyItem, type SmartFilter } from "./library/libraryUtils";
import {
  libraryAddToCollection,
  libraryBulkImport,
  libraryCancelImport,
  libraryCreateCollection,
  libraryDeleteCollection,
  libraryDeleteIcons,
  libraryDiscoverLegacyIcons,
  libraryGetDeletionImpact,
  libraryGetSettings,
  libraryImportLegacyIcons,
  libraryListCollections,
  libraryMoveBetweenCollections,
  libraryPreviewImport,
  libraryQueryIcons,
  libraryRemoveFromCollection,
  libraryRenameIcon,
  libraryReorderCollections,
  librarySaveSettings,
  librarySetFavorites,
  librarySetIconPinned,
  libraryUpdateCollection,
  packDetachIcon,
  selectImportFilesDialog,
  selectImportFolderDialog,
} from "../lib/invoke";
import type {
  BulkImportReport,
  ImportPreviewResponse,
  ImportProgressPayload,
  LegacyDiscoveryReport,
  LibraryCollection,
  LibraryIconView,
  LibraryQuery,
  StagedDesignMeta,
} from "../lib/types";
import type { StatusMessage } from "../hooks/useFolderIcon";

interface MyLibraryTabProps {
  selectedIconPath: string | null;
  onSelectIcon: (
    iconPath: string,
    previewUrl: string,
    designMeta?: StagedDesignMeta | null
  ) => void;
  onShowStatus: (msg: StatusMessage) => void;
  onContextMenuPinsChanged?: () => void;
  onGoToStudio?: () => void;
  droppedImportPaths: string[];
  onConsumeDroppedPaths: () => void;
  droppedPackPath?: string | null;
  onConsumeDroppedPack?: () => void;
  isDraggingFiles?: boolean;
  dropZoneRef?: React.RefObject<HTMLDivElement | null>;
  refreshToken: number;
  openImporterToken?: number;
  defaultImportRecursive?: boolean;
  defaultSkipDuplicates?: boolean;
  confirmBeforeDestructive?: boolean;
  onEditDesignInStudio?: (icon: LibraryIconView) => void;
  gridSizePx?: number;
  externalSmartFilter?: SmartFilter;
  externalActiveCollectionId?: string | null;
  onExternalFilterChange?: (filter: SmartFilter, colId: string | null) => void;
  onSyncCollections?: (collections: LibraryCollection[]) => void;
  hideCollectionRail?: boolean;
}

export function MyLibraryTab({
  selectedIconPath,
  onSelectIcon,
  onShowStatus,
  onContextMenuPinsChanged,
  onGoToStudio,
  droppedImportPaths,
  onConsumeDroppedPaths,
  droppedPackPath,
  onConsumeDroppedPack,
  isDraggingFiles,
  dropZoneRef,
  refreshToken,
  openImporterToken,
  defaultImportRecursive = false,
  defaultSkipDuplicates = true,
  confirmBeforeDestructive = true,
  onEditDesignInStudio,
  gridSizePx = 112,
  externalSmartFilter,
  externalActiveCollectionId,
  onExternalFilterChange,
  onSyncCollections,
  hideCollectionRail = false,
}: MyLibraryTabProps) {
  const { t } = useLanguage();
  const [icons, setIcons] = useState<LibraryIconView[]>([]);
  const [collections, setCollections] = useState<LibraryCollection[]>([]);
  const [isLoading, setIsLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);

  // Navigation & filtering
  const [smartFilter, setSmartFilter] = useState<SmartFilter>(externalSmartFilter ?? "all");
  const [activeCollectionId, setActiveCollectionId] = useState<string | null>(
    externalActiveCollectionId ?? null
  );
  const [searchText, setSearchText] = useState("");
  const [debouncedSearch, setDebouncedSearch] = useState("");
  const [sourceFilter, setSourceFilter] = useState<string>("all");
  const [sortBy, setSortBy] = useState<string>("created_desc");
  const [visibleCount, setVisibleCount] = useState<number>(80);

  // Selection & inspector
  const [focusedIconId, setFocusedIconId] = useState<string | null>(null);
  const [selectionAnchorId, setSelectionAnchorId] = useState<string | null>(null);
  const [showDetailsDrawer, setShowDetailsDrawer] = useState(false);
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [renameValue, setRenameValue] = useState("");
  const [isRenaming, setIsRenaming] = useState(false);

  // Collections CRUD modal state
  const [showNewCollection, setShowNewCollection] = useState(false);
  const [newColName, setNewColName] = useState("");
  const [newColDesc, setNewColDesc] = useState("");
  const [editingCol, setEditingCol] = useState<LibraryCollection | null>(null);
  const [editColName, setEditColName] = useState("");
  const [editColDesc, setEditColDesc] = useState("");
  const [deleteColTarget, setDeleteColTarget] = useState<LibraryCollection | null>(null);
  const [bulkMoveTargetId, setBulkMoveTargetId] = useState<string>("");

  // Safe Deletion Impact modal
  const [deleteModal, setDeleteModal] = useState<DeleteIconsModalState | null>(null);
  const [isDeleting, setIsDeleting] = useState(false);

  // Import Drawer / Modal
  const [showImportPanel, setShowImportPanel] = useState(false);
  const [candidatePaths, setCandidatePaths] = useState<string[]>([]);
  const [importRecursive, setImportRecursive] = useState(defaultImportRecursive);
  const [preserveFoldersAsCollections, setPreserveFoldersAsCollections] = useState(false);
  const [skipDuplicates, setSkipDuplicates] = useState(defaultSkipDuplicates);
  const [importTargetCollectionId, setImportTargetCollectionId] = useState<string>(
    externalSmartFilter === "collection" && externalActiveCollectionId
      ? externalActiveCollectionId
      : ""
  );

  useEffect(() => {
    if (externalSmartFilter !== undefined) {
      setSmartFilter(externalSmartFilter);
    }
    if (externalActiveCollectionId !== undefined) {
      setActiveCollectionId(externalActiveCollectionId);
    }
  }, [externalSmartFilter, externalActiveCollectionId]);

  const applyFilterNavigation = useCallback(
    (filter: SmartFilter, colId: string | null) => {
      setSmartFilter(filter);
      setActiveCollectionId(colId);
      onExternalFilterChange?.(filter, colId);
    },
    [onExternalFilterChange]
  );

  useEffect(() => {
    if (!showImportPanel) {
      setImportTargetCollectionId(
        smartFilter === "collection" && activeCollectionId ? activeCollectionId : ""
      );
    }
  }, [smartFilter, activeCollectionId, showImportPanel]);
  const [importPreview, setImportPreview] = useState<ImportPreviewResponse | null>(null);
  const [isPreviewLoading, setIsPreviewLoading] = useState(false);
  const [isImporting, setIsImporting] = useState(false);
  const [importProgress, setImportProgress] = useState<ImportProgressPayload | null>(null);
  const [importReport, setImportReport] = useState<BulkImportReport | null>(null);

  // Legacy Discovery modal
  const [legacyDiscovery, setLegacyDiscovery] = useState<LegacyDiscoveryReport | null>(null);
  const [showLegacyModal, setShowLegacyModal] = useState(false);
  const [isImportingLegacy, setIsImportingLegacy] = useState(false);
  const [selectedLegacyPaths, setSelectedLegacyPaths] = useState<Set<string>>(new Set());
  const [legacySearch, setLegacySearch] = useState("");
  const [hideAutoColorLegacy, setHideAutoColorLegacy] = useState(false);

  // Icon Pack Import / Export modals & streamlined toolbar disclosures
  const [showPackImportModal, setShowPackImportModal] = useState(false);
  const [packImportInitialPath, setPackImportInitialPath] = useState<string | null>(null);
  const [showPackExportModal, setShowPackExportModal] = useState(false);
  const [showFilterBar, setShowFilterBar] = useState(false);
  const [showMoreMenu, setShowMoreMenu] = useState(false);
  const [brokenPreviewIds, setBrokenPreviewIds] = useState<Set<string>>(() => new Set());

  const gridRef = useRef<HTMLDivElement>(null);
  const loadMoreRef = useRef<HTMLDivElement>(null);
  const fetchSeqRef = useRef<number>(0);
  const moreMenuRef = useRef<HTMLDivElement>(null);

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

  useEffect(() => {
    setImportRecursive(defaultImportRecursive);
  }, [defaultImportRecursive]);

  useEffect(() => {
    setSkipDuplicates(defaultSkipDuplicates);
  }, [defaultSkipDuplicates]);

  useEffect(() => {
    const trimmed = searchText.trim();
    if (!trimmed) {
      setDebouncedSearch("");
      return;
    }
    const timer = setTimeout(() => {
      setDebouncedSearch(trimmed);
    }, 180);
    return () => clearTimeout(timer);
  }, [searchText]);

  useEffect(() => {
    setVisibleCount(80);
  }, [smartFilter, activeCollectionId, debouncedSearch, sourceFilter, sortBy]);

  const buildQuery = useCallback((): LibraryQuery => {
    let sourceType: string | null = sourceFilter !== "all" ? sourceFilter : null;
    if (!sourceType && smartFilter === "imported") {
      sourceType = "imported_group";
    } else if (!sourceType && smartFilter === "studio") {
      sourceType = "studio_group";
    }
    return {
      search: debouncedSearch || null,
      collection_id: smartFilter === "collection" ? activeCollectionId : null,
      favorites_only: smartFilter === "favorites",
      recent_only: smartFilter === "recent",
      pinned_only: smartFilter === "pinned",
      source_type: sourceType,
      sort_by: smartFilter === "recent" && sortBy === "created_desc" ? "recent" : sortBy,
    };
  }, [activeCollectionId, debouncedSearch, smartFilter, sortBy, sourceFilter]);

  const refreshLibrary = useCallback(async () => {
    const seq = ++fetchSeqRef.current;
    setIsLoading(true);
    setLoadError(null);
    try {
      const q = buildQuery();
      const [cols, rawIcons] = await Promise.all([
        libraryListCollections(),
        libraryQueryIcons({
          ...q,
          source_type:
            q.source_type === "imported_group" || q.source_type === "studio_group"
              ? null
              : q.source_type,
        }),
      ]);

      if (seq !== fetchSeqRef.current) {
        return;
      }

      const groupFiltered = rawIcons.filter((icon) => {
        if (smartFilter === "imported" && sourceFilter === "all") {
          return (
            icon.source_type === "imported_ico" ||
            icon.source_type === "imported_image" ||
            icon.source_type === "legacy_imported"
          );
        }
        if (smartFilter === "studio" && sourceFilter === "all") {
          return (
            icon.source_type === "designed" ||
            icon.source_type === "generated_color" ||
            icon.source_type === "generated_preset" ||
            icon.source_type === "legacy_generated" ||
            icon.source_type === "legacy_designed"
          );
        }
        return true;
      });

      const safeCols = Array.isArray(cols) ? cols : [];
      setCollections(safeCols);
      onSyncCollections?.(safeCols);
      setIcons(groupFiltered);

      setFocusedIconId((prev) =>
        prev && groupFiltered.some((i) => i.id === prev) ? prev : null
      );
      setSelectedIds((prev) => {
        const next = new Set<string>();
        const visible = new Set(groupFiltered.map((i) => i.id));
        for (const id of prev) {
          if (visible.has(id)) next.add(id);
        }
        return next;
      });
    } catch (err: unknown) {
      if (seq !== fetchSeqRef.current) return;
      const msg = typeof err === "string" ? err : t("Failed loading My Icons.");
      setLoadError(msg);
    } finally {
      if (seq === fetchSeqRef.current) {
        setIsLoading(false);
      }
    }
  }, [buildQuery, smartFilter, sourceFilter, t]);

  const visibleIcons = useMemo(() => icons.slice(0, visibleCount), [icons, visibleCount]);

  useEffect(() => {
    const sentinel = loadMoreRef.current;
    if (!sentinel || visibleCount >= icons.length) return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries[0]?.isIntersecting) {
          setVisibleCount((prev) => Math.min(icons.length, prev + 80));
        }
      },
      { root: gridRef.current, rootMargin: "240px" }
    );
    observer.observe(sentinel);
    return () => observer.disconnect();
  }, [icons.length, visibleCount]);

  useEffect(() => {
    refreshLibrary();
  }, [refreshLibrary, refreshToken]);

  // Keep My Icons synchronized with background CLI or Explorer context-menu edits
  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    listen("history-updated", () => {
      if (active) {
        void refreshLibrary();
      }
    })
      .then((fn) => {
        if (active) unlisten = fn;
        else fn();
      })
      .catch(() => {});
    return () => {
      active = false;
      unlisten?.();
    };
  }, [refreshLibrary]);

  // Check legacy icons quietly on initial mount unless user permanently hid the banner
  useEffect(() => {
    let active = true;
    libraryGetSettings()
      .then((settings) => {
        if (!active || settings.hide_legacy_discovery_banner) return;
        return libraryDiscoverLegacyIcons().then((res) => {
          if (active && res.eligible_new_count > 0) {
            setLegacyDiscovery(res);
          }
        });
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [refreshToken]);

  // Progress listener for bulk imports
  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    listen<ImportProgressPayload>("import-progress", (ev) => {
      if (active) setImportProgress(ev.payload);
    })
      .then((fn) => {
        if (active) unlisten = fn;
        else fn();
      })
      .catch(() => {});
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  // Consume native drag-and-drop paths staged from App.tsx
  useEffect(() => {
    if (droppedImportPaths.length === 0) return;
    setCandidatePaths((prev) => Array.from(new Set([...prev, ...droppedImportPaths])));
    setImportTargetCollectionId(
      smartFilter === "collection" && activeCollectionId ? activeCollectionId : ""
    );
    setImportReport(null);
    setShowImportPanel(true);
    onConsumeDroppedPaths();
  }, [droppedImportPaths, onConsumeDroppedPaths, smartFilter, activeCollectionId]);

  // Open import panel when launched via --import-folder or prominent import actions
  useEffect(() => {
    if (!openImporterToken) return;
    setImportTargetCollectionId(
      smartFilter === "collection" && activeCollectionId ? activeCollectionId : ""
    );
    setImportReport(null);
    setShowImportPanel(true);
  }, [openImporterToken, smartFilter, activeCollectionId]);

  // Open .folderpack import wizard when dropped onto app window
  useEffect(() => {
    if (!droppedPackPath) return;
    setPackImportInitialPath(droppedPackPath);
    setShowPackImportModal(true);
    onConsumeDroppedPack?.();
  }, [droppedPackPath, onConsumeDroppedPack]);

  // Refresh pre-import preview whenever candidates or scan flags change inside import panel
  useEffect(() => {
    if (!showImportPanel || candidatePaths.length === 0) {
      setImportPreview(null);
      return;
    }
    let cancelled = false;
    setIsPreviewLoading(true);
    libraryPreviewImport(candidatePaths, importRecursive, preserveFoldersAsCollections)
      .then((res) => {
        if (!cancelled) setImportPreview(res);
      })
      .catch((err) => {
        if (!cancelled) {
          onShowStatus({
            text: typeof err === "string" ? err : "Failed inspecting import files.",
            type: "error",
          });
        }
      })
      .finally(() => {
        if (!cancelled) setIsPreviewLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [
    showImportPanel,
    candidatePaths,
    importRecursive,
    preserveFoldersAsCollections,
    onShowStatus,
  ]);

  const focusedIcon = useMemo(
    () => icons.find((i) => i.id === focusedIconId) ?? null,
    [icons, focusedIconId]
  );

  useEffect(() => {
    if (!focusedIcon) {
      setShowDetailsDrawer(false);
    }
  }, [focusedIcon]);

  useEffect(() => {
    setRenameValue(focusedIcon?.display_name ?? "");
  }, [focusedIcon?.id, focusedIcon?.display_name]);

  const activeCollection = useMemo(
    () => collections.find((c) => c.id === activeCollectionId) ?? null,
    [collections, activeCollectionId]
  );

  const activeCollectionIndex = useMemo(
    () => (activeCollectionId ? collections.findIndex((c) => c.id === activeCollectionId) : -1),
    [collections, activeCollectionId]
  );

  const markPreviewBroken = useCallback((iconId: string) => {
    setBrokenPreviewIds((prev) => {
      const next = new Set(prev);
      next.add(iconId);
      return next;
    });
  }, []);

  const handleActivateIcon = (icon: LibraryIconView) => {
    setFocusedIconId(icon.id);
    if (icon.file_exists === false || brokenPreviewIds.has(icon.id)) {
      setShowDetailsDrawer(true);
      onShowStatus({
        text: t('Icon file for "{name}" is missing on disk.', {
          name: icon.display_name,
        }),
        type: "info",
      });
      return;
    }
    if (icon.design_json) {
      onSelectIcon(icon.file_path, icon.preview_data_url || "", {
        designJson: icon.design_json,
        sourceIconId: icon.id,
      });
    } else {
      onSelectIcon(icon.file_path, icon.preview_data_url || "");
    }
  };

  const toggleSelectId = (id: string) => {
    setSelectionAnchorId(id);
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const handleCardClick = (icon: LibraryIconView, idx: number, e: React.MouseEvent) => {
    const isCtrlOrMeta = e.ctrlKey || e.metaKey;
    if (e.shiftKey) {
      e.preventDefault();
      const anchorKey = selectionAnchorId || focusedIconId;
      const foundAnchorIdx = anchorKey ? icons.findIndex((i) => i.id === anchorKey) : -1;
      const anchorIdx = foundAnchorIdx >= 0 ? foundAnchorIdx : 0;
      const start = Math.min(anchorIdx, idx);
      const end = Math.max(anchorIdx, idx);
      const rangeIds = icons.slice(start, end + 1).map((i) => i.id);
      setSelectedIds((prev) => {
        if (!isCtrlOrMeta) return new Set(rangeIds);
        const next = new Set(prev);
        for (const id of rangeIds) next.add(id);
        return next;
      });
      setFocusedIconId(icon.id);
      if (!selectionAnchorId && icons[anchorIdx]) {
        setSelectionAnchorId(icons[anchorIdx].id);
      }
      return;
    }

    if (isCtrlOrMeta) {
      e.preventDefault();
      toggleSelectId(icon.id);
      setFocusedIconId(icon.id);
      return;
    }

    if (selectedIds.size > 0) {
      setSelectedIds(new Set());
    }
    setSelectionAnchorId(icon.id);
    handleActivateIcon(icon);
  };

  const handleSelectAllVisible = () => {
    if (selectedIds.size === icons.length && icons.length > 0) {
      setSelectedIds(new Set());
    } else {
      setSelectedIds(new Set(icons.map((i) => i.id)));
    }
  };

  const handleToggleFavorite = async (ids: string[], nextFav: boolean) => {
    try {
      await librarySetFavorites(ids, nextFav);
      await refreshLibrary();
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : t("Failed updating favorites."),
        type: "error",
      });
    }
  };

  const handleTogglePinned = async (icon: LibraryIconView) => {
    try {
      const nextPinned = icon.pinned_order == null;
      await librarySetIconPinned(icon.id, nextPinned);
      onContextMenuPinsChanged?.();
      await refreshLibrary();
      onShowStatus({
        text: nextPinned
          ? t('Pinned "{name}" to Windows context menu.', { name: icon.display_name })
          : t('Unpinned "{name}" from Windows context menu.', { name: icon.display_name }),
        type: "info",
      });
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : t("Failed updating pinned context menu icon."),
        type: "error",
      });
    }
  };

  const handleRenameSubmit = async () => {
    if (!focusedIcon) return;
    const trimmed = renameValue.trim();
    if (!trimmed || trimmed === focusedIcon.display_name) return;
    setIsRenaming(true);
    try {
      await libraryRenameIcon(focusedIcon.id, trimmed);
      await refreshLibrary();
      if (focusedIcon.pinned_order != null) {
        onContextMenuPinsChanged?.();
      }
      onShowStatus({ text: t('Renamed icon to "{name}".', { name: trimmed }), type: "success" });
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : t("Failed renaming icon."),
        type: "error",
      });
    } finally {
      setIsRenaming(false);
    }
  };

  const handleCreateCollection = async () => {
    const trimmed = newColName.trim();
    if (!trimmed) return;
    try {
      const created = await libraryCreateCollection(trimmed, newColDesc.trim() || null);
      setNewColName("");
      setNewColDesc("");
      setShowNewCollection(false);
      applyFilterNavigation("collection", created.id);
      await refreshLibrary();
      onShowStatus({ text: t('Created collection "{name}".', { name: created.name }), type: "success" });
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : t("Failed creating collection."),
        type: "error",
      });
    }
  };

  const handleCreateInlineImportCollection = async (
    name: string
  ): Promise<LibraryCollection | null> => {
    const trimmed = name.trim();
    if (!trimmed) return null;
    try {
      const created = await libraryCreateCollection(trimmed, null);
      setImportTargetCollectionId(created.id);
      await refreshLibrary();
      onShowStatus({
        text: t('Created collection "{name}".', { name: created.name }),
        type: "success",
      });
      return created;
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : t("Failed creating collection."),
        type: "error",
      });
      return null;
    }
  };

  const handleOpenImportForActiveCollection = () => {
    if (smartFilter === "collection" && activeCollectionId) {
      setImportTargetCollectionId(activeCollectionId);
    }
    setShowImportPanel(true);
  };

  const handleSaveEditCollection = async () => {
    if (!editingCol) return;
    const trimmed = editColName.trim();
    if (!trimmed) return;
    try {
      await libraryUpdateCollection(editingCol.id, trimmed, editColDesc.trim() || null);
      setEditingCol(null);
      await refreshLibrary();
      onShowStatus({ text: t('Updated collection "{name}".', { name: trimmed }), type: "success" });
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : t("Failed updating collection."),
        type: "error",
      });
    }
  };

  const handleMoveCollectionOrder = async (idx: number, delta: -1 | 1) => {
    const targetIdx = idx + delta;
    if (targetIdx < 0 || targetIdx >= collections.length) return;
    const reordered = [...collections];
    const [moved] = reordered.splice(idx, 1);
    reordered.splice(targetIdx, 0, moved);
    setCollections(reordered);
    onSyncCollections?.(reordered);
    try {
      await libraryReorderCollections(reordered.map((c) => c.id));
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : t("Failed reordering collections."),
        type: "error",
      });
      await refreshLibrary();
    }
  };

  const deleteCollectionNow = async (col: LibraryCollection) => {
    try {
      await libraryDeleteCollection(col.id);
      if (activeCollectionId === col.id) {
        applyFilterNavigation("all", null);
      }
      onShowStatus({
        text: t('Deleted collection "{name}". Your saved icons and files remain in All Icons.', {
          name: col.name,
        }),
        type: "info",
      });
      setDeleteColTarget(null);
      await refreshLibrary();
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : t("Failed deleting collection."),
        type: "error",
      });
    }
  };

  const handleRequestDeleteCollection = (col: LibraryCollection) => {
    if (confirmBeforeDestructive) {
      setDeleteColTarget(col);
    } else {
      void deleteCollectionNow(col);
    }
  };

  const handleToggleMembership = async (icon: LibraryIconView, collectionId: string) => {
    const has = icon.collection_ids.includes(collectionId);
    try {
      if (has) {
        await libraryRemoveFromCollection([icon.id], collectionId);
      } else {
        await libraryAddToCollection([icon.id], collectionId);
      }
      await refreshLibrary();
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : "Failed updating collection membership.",
        type: "error",
      });
    }
  };

  const handleBulkCollectionAction = async (mode: "add" | "move") => {
    const ids = Array.from(selectedIds);
    if (ids.length === 0 || !bulkMoveTargetId) return;
    try {
      if (mode === "move" && smartFilter === "collection" && activeCollectionId) {
        await libraryMoveBetweenCollections(ids, activeCollectionId, bulkMoveTargetId);
      } else {
        await libraryAddToCollection(ids, bulkMoveTargetId);
      }
      setBulkMoveTargetId("");
      await refreshLibrary();
      onShowStatus({
        text:
          mode === "move"
            ? ids.length === 1
              ? t("Moved 1 icon.")
              : t("Moved {count} icons.", { count: ids.length })
            : ids.length === 1
            ? t("Added 1 icon.")
            : t("Added {count} icons.", { count: ids.length }),
        type: "success",
      });
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : t("Collection update failed."),
        type: "error",
      });
    }
  };

  const handleBulkRemoveFromCurrentCollection = async () => {
    const ids = Array.from(selectedIds);
    if (ids.length === 0 || smartFilter !== "collection" || !activeCollectionId) return;
    try {
      await libraryRemoveFromCollection(ids, activeCollectionId);
      setSelectedIds(new Set());
      await refreshLibrary();
      onShowStatus({
        text:
          ids.length === 1
            ? t("Removed 1 icon from collection (icons kept in My Icons).")
            : t("Removed {count} icons from collection (icons kept in My Icons).", {
                count: ids.length,
              }),
        type: "info",
      });
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : t("Failed removing icons from collection."),
        type: "error",
      });
    }
  };

  const executeDeleteIcons = async (ids: string[], purgeFiles: boolean) => {
    if (ids.length === 0) return;
    setIsDeleting(true);
    try {
      const res = await libraryDeleteIcons(ids, purgeFiles);
      setDeleteModal(null);
      setSelectedIds(new Set());
      onContextMenuPinsChanged?.();
      await refreshLibrary();
      onShowStatus({
        text: t(
          "Removed {removed} library entry(ies) ({preserved} physical file(s) preserved, {purged} unreferenced file(s) removed).",
          {
            removed: res.deleted_metadata_count,
            preserved: res.preserved_files_count,
            purged: res.purged_files_count,
          }
        ),
        type: "info",
      });
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : t("Failed removing icons from library."),
        type: "error",
      });
    } finally {
      setIsDeleting(false);
    }
  };

  const handleRequestDeleteIcons = async (ids: string[]) => {
    if (ids.length === 0) return;
    if (!confirmBeforeDestructive) {
      await executeDeleteIcons(ids, false);
      return;
    }
    try {
      const impact = await libraryGetDeletionImpact(ids);
      setDeleteModal({ ids, impact, purgeFiles: false });
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : "Failed checking icon deletion safety impact.",
        type: "error",
      });
    }
  };

  const handlePickImportFiles = async () => {
    const picked = await selectImportFilesDialog();
    if (picked.length > 0) {
      setCandidatePaths((prev) => Array.from(new Set([...prev, ...picked])));
      setImportReport(null);
      setShowImportPanel(true);
    }
  };

  const handlePickImportFolders = async () => {
    const picked = await selectImportFolderDialog();
    if (picked.length > 0) {
      setCandidatePaths((prev) => Array.from(new Set([...prev, ...picked])));
      setImportReport(null);
      setShowImportPanel(true);
    }
  };

  const handleRunBulkImport = async () => {
    if (candidatePaths.length === 0) return;
    setIsImporting(true);
    setImportReport(null);
    setImportProgress({
      processed: 0,
      total: importPreview?.items.length ?? candidatePaths.length,
      current_file: "",
      phase: "starting",
    });
    try {
      const report = await libraryBulkImport({
        paths: candidatePaths,
        recursive: importRecursive,
        preserve_folder_collections: preserveFoldersAsCollections,
        target_collection_id: importTargetCollectionId || null,
        skip_duplicates: skipDuplicates,
      });
      setImportReport(report);
      await refreshLibrary();

      // Auto-select the first newly imported icon so user can apply right away
      const firstImported = report.items.find((i) => i.status === "imported" && i.icon_id);
      if (firstImported?.icon_id) {
        setFocusedIconId(firstImported.icon_id);
      }

      onShowStatus({
        text: report.cancelled
          ? `Import cancelled (${report.imported_count} imported before cancel).`
          : `Import complete: ${report.imported_count} imported, ${report.duplicate_count} duplicate skipped, ${report.failed_count} failed.`,
        type: report.failed_count > 0 && report.imported_count === 0 ? "error" : "success",
      });
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : "Bulk import failed.",
        type: "error",
      });
    } finally {
      setIsImporting(false);
      setImportProgress(null);
    }
  };

  const handleOpenLegacyDiscovery = async () => {
    try {
      const report = await libraryDiscoverLegacyIcons();
      const customEligible = report.items.filter(
        (it) => !it.already_in_library && it.license_verified && !isAutoColorLegacyItem(it)
      );
      setLegacyDiscovery(report);
      setLegacySearch("");
      setHideAutoColorLegacy(customEligible.length > 0);
      setSelectedLegacyPaths(new Set(customEligible.map((it) => it.file_path)));
      setShowLegacyModal(true);
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : "Failed scanning legacy icons.",
        type: "error",
      });
    }
  };

  const handleIgnoreLegacyDiscovery = async () => {
    setShowLegacyModal(false);
    setLegacyDiscovery(null);
    try {
      const current = await libraryGetSettings();
      await librarySaveSettings({
        ...current,
        hide_legacy_discovery_banner: true,
      });
      onShowStatus({
        text: t(
          "Older icons banner hidden. You can still review them anytime from More -> Find Older Icons."
        ),
        type: "info",
      });
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : "Failed saving preference.",
        type: "error",
      });
    }
  };

  const handleRegisterLegacyIcons = async () => {
    const chosen = Array.from(selectedLegacyPaths);
    if (chosen.length === 0) return;
    setIsImportingLegacy(true);
    try {
      const res = await libraryImportLegacyIcons(chosen);
      setShowLegacyModal(false);
      setLegacyDiscovery(null);
      setSelectedLegacyPaths(new Set());
      await refreshLibrary();
      onShowStatus({
        text:
          res.imported_count === 1
            ? t("Added 1 existing icon to My Icons without moving files or altering desktop.ini paths.")
            : t(
                "Added {count} existing icons to My Icons without moving files or altering desktop.ini paths.",
                { count: res.imported_count }
              ),
        type: "success",
      });
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : t("Failed importing legacy icons."),
        type: "error",
      });
    } finally {
      setIsImportingLegacy(false);
    }
  };

  const legacyFilteredItems = useMemo(() => {
    if (!legacyDiscovery) return [];
    const q = legacySearch.trim().toLowerCase();
    return legacyDiscovery.items.filter((item) => {
      if (hideAutoColorLegacy && isAutoColorLegacyItem(item)) return false;
      if (
        q &&
        !item.display_name.toLowerCase().includes(q) &&
        !item.file_name.toLowerCase().includes(q)
      ) {
        return false;
      }
      return true;
    });
  }, [legacyDiscovery, legacySearch, hideAutoColorLegacy]);

  const legacyAutoColorCount = useMemo(() => {
    if (!legacyDiscovery) return 0;
    return legacyDiscovery.items.filter(isAutoColorLegacyItem).length;
  }, [legacyDiscovery]);

  const focusCardAt = (nextIdx: number) => {
    if (nextIdx < 0 || nextIdx >= icons.length) return;
    if (nextIdx >= visibleCount) {
      setVisibleCount((prev) => Math.min(icons.length, Math.max(prev + 80, nextIdx + 1)));
    }
    setSelectionAnchorId(icons[nextIdx].id);
    handleActivateIcon(icons[nextIdx]);
    requestAnimationFrame(() => {
      gridRef.current?.querySelectorAll<HTMLElement>("[data-icon-card]")[nextIdx]?.focus();
    });
  };

  const getGridColumnStep = () => {
    const grid = gridRef.current;
    if (!grid) return 1;
    const cards = Array.from(grid.querySelectorAll<HTMLElement>("[data-icon-card]"));
    if (cards.length > 1) {
      const firstTop = cards[0].offsetTop;
      const firstRowCount = cards.filter((c) => Math.abs(c.offsetTop - firstTop) < 6).length;
      const hasRowBreak = cards.some((c) => Math.abs(c.offsetTop - firstTop) >= 6);
      if (hasRowBreak && firstRowCount >= 1) {
        return firstRowCount;
      }
    }
    const cols =
      typeof window !== "undefined"
        ? window
            .getComputedStyle(grid)
            .gridTemplateColumns.trim()
            .split(/\s+/)
            .filter(Boolean).length
        : 0;
    return cols >= 1 ? cols : 1;
  };

  const handleGridKeyDown = (e: React.KeyboardEvent, idx: number) => {
    if (e.target !== e.currentTarget || icons.length === 0) return;
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "a") {
      e.preventDefault();
      setSelectedIds(new Set(icons.map((i) => i.id)));
      return;
    }
    if (e.key === "Escape") {
      if (selectedIds.size > 0) {
        e.preventDefault();
        setSelectedIds(new Set());
      }
      return;
    }
    if (e.key === "ArrowRight") {
      e.preventDefault();
      focusCardAt(Math.min(icons.length - 1, idx + 1));
    } else if (e.key === "ArrowLeft") {
      e.preventDefault();
      focusCardAt(Math.max(0, idx - 1));
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      focusCardAt(Math.min(icons.length - 1, idx + getGridColumnStep()));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      focusCardAt(Math.max(0, idx - getGridColumnStep()));
    } else if (e.key === "Home") {
      e.preventDefault();
      focusCardAt(0);
    } else if (e.key === "End") {
      e.preventDefault();
      focusCardAt(icons.length - 1);
    } else if (e.key === "Enter") {
      e.preventDefault();
      handleActivateIcon(icons[idx]);
    } else if (e.key === " ") {
      e.preventDefault();
      toggleSelectId(icons[idx].id);
    }
  };

  const handleDetachFromPack = async (icon: LibraryIconView) => {
    try {
      await packDetachIcon(icon.id);
      await refreshLibrary();
      onShowStatus({
        text: t(
          '"{name}" detached from pack into your personal library so pack updates or uninstalls never remove it.',
          { name: icon.display_name }
        ),
        type: "info",
      });
    } catch (err) {
      onShowStatus({
        text: typeof err === "string" ? err : t("Failed detaching icon from pack."),
        type: "error",
      });
    }
  };

  return (
    <div ref={dropZoneRef} className="h-full flex flex-col gap-2.5 min-h-0 @container relative">
      {/* Compact Legacy Discovery Banner */}
      {legacyDiscovery && legacyDiscovery.eligible_new_count > 0 && (
        <div className="shrink-0 flex flex-wrap items-center justify-between gap-2 px-3 py-1.5 rounded-xl bg-amber-50 dark:bg-amber-500/10 border border-amber-300/60 dark:border-amber-500/30 text-xs">
          <div className="flex items-center gap-2 text-amber-900 dark:text-amber-200 min-w-0">
            <HardDrive className="w-3.5 h-3.5 shrink-0" />
            <span className="truncate">
              {t("Found {count} older icons from earlier folders.", {
                count: legacyDiscovery.eligible_new_count,
              })}
            </span>
          </div>
          <div className="flex items-center gap-1.5 shrink-0">
            <button
              type="button"
              onClick={handleOpenLegacyDiscovery}
              className="px-2.5 py-1 rounded-lg bg-amber-600 hover:bg-amber-700 text-white font-medium whitespace-nowrap cursor-pointer"
            >
              {t("Review")}
            </button>
            <button
              type="button"
              onClick={handleIgnoreLegacyDiscovery}
              className="px-2.5 py-1 rounded-lg border border-amber-400/70 dark:border-amber-500/40 text-amber-900 dark:text-amber-200 hover:bg-amber-200/50 dark:hover:bg-amber-500/20 font-medium whitespace-nowrap inline-flex items-center gap-1 cursor-pointer"
            >
              <EyeOff className="w-3 h-3" />
              <span>{t("Never show")}</span>
            </button>
            <button
              type="button"
              onClick={() => setLegacyDiscovery(null)}
              aria-label={t("Dismiss")}
              title={t("Dismiss")}
              className="p-1 text-amber-700 dark:text-amber-300 hover:bg-amber-200/50 dark:hover:bg-amber-500/20 rounded-lg cursor-pointer"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>
      )}

      {/* Streamlined Top Toolbar */}
      <div className="relative z-20 shrink-0 flex flex-wrap items-center gap-2">
        <div className="relative flex-1 min-w-[180px]">
          <Search className="w-3.5 h-3.5 text-zinc-400 absolute left-3 top-1/2 -translate-y-1/2" />
          <input
            type="text"
            value={searchText}
            onChange={(e) => setSearchText(e.target.value)}
            placeholder={t("Search saved icons...")}
            aria-label={t("Search saved icons...")}
            className="w-full pl-8 pr-8 py-1.5 text-xs rounded-xl bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-700 focus:outline-none focus:ring-2 focus:ring-indigo-500"
          />
          {searchText && (
            <button
              type="button"
              onClick={() => setSearchText("")}
              aria-label={t("Clear")}
              className="absolute right-2 top-1/2 -translate-y-1/2 text-zinc-400 hover:text-zinc-600 cursor-pointer"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          )}
        </div>

        <button
          type="button"
          onClick={() => setShowFilterBar((v) => !v)}
          className={`px-2.5 py-1.5 text-xs font-medium rounded-xl border flex items-center gap-1.5 cursor-pointer transition-colors ${
            showFilterBar || sourceFilter !== "all" || sortBy !== "created_desc"
              ? "border-indigo-400/60 bg-indigo-50/70 dark:bg-indigo-500/15 text-indigo-700 dark:text-indigo-300"
              : "border-zinc-200 dark:border-zinc-700 bg-white dark:bg-zinc-900 hover:bg-zinc-100 dark:hover:bg-zinc-800 text-zinc-700 dark:text-zinc-200"
          }`}
        >
          <SlidersHorizontal className="w-3.5 h-3.5" />
          <span>{t("Filter")}</span>
        </button>

        <div className="relative" ref={moreMenuRef}>
          <button
            type="button"
            onClick={() => setShowMoreMenu((v) => !v)}
            aria-expanded={showMoreMenu}
            aria-label={t("More options")}
            title={t("More options")}
            className="p-1.5 rounded-xl border border-zinc-200 dark:border-zinc-700 bg-white dark:bg-zinc-900 hover:bg-zinc-100 dark:hover:bg-zinc-800 text-zinc-700 dark:text-zinc-200 cursor-pointer"
          >
            <MoreHorizontal className="w-4 h-4" />
          </button>

          {showMoreMenu && (
            <div className="absolute right-0 mt-1.5 w-56 rounded-xl border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900 shadow-lg py-1.5 z-40 text-xs">
              <button
                type="button"
                onClick={() => {
                  setShowMoreMenu(false);
                  setPackImportInitialPath(null);
                  setShowPackImportModal(true);
                }}
                className="w-full px-3 py-2 text-left flex items-center gap-2 text-zinc-700 dark:text-zinc-200 hover:bg-zinc-100 dark:hover:bg-zinc-800 cursor-pointer"
              >
                <FileArchive className="w-3.5 h-3.5 text-indigo-500" />
                <span>{t("Import Pack")}</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  setShowMoreMenu(false);
                  setShowPackExportModal(true);
                }}
                className="w-full px-3 py-2 text-left flex items-center gap-2 text-zinc-700 dark:text-zinc-200 hover:bg-zinc-100 dark:hover:bg-zinc-800 cursor-pointer"
              >
                <PackageCheck className="w-3.5 h-3.5 text-emerald-500" />
                <span>{t("Export Pack")}</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  setShowMoreMenu(false);
                  handleOpenLegacyDiscovery();
                }}
                className="w-full px-3 py-2 text-left flex items-center gap-2 text-zinc-700 dark:text-zinc-200 hover:bg-zinc-100 dark:hover:bg-zinc-800 cursor-pointer"
              >
                <HardDrive className="w-3.5 h-3.5 text-zinc-500" />
                <span>{t("Find Older Icons")}</span>
              </button>
            </div>
          )}
        </div>

        <button
          type="button"
          onClick={() => setShowImportPanel((v) => !v)}
          className="px-3 py-1.5 text-xs font-semibold rounded-xl bg-indigo-500 hover:bg-indigo-600 text-white flex items-center gap-1.5 shadow-xs cursor-pointer"
        >
          <ImagePlus className="w-3.5 h-3.5" />
          {showImportPanel ? t("Done Adding") : t("Add Icons")}
        </button>
      </div>

      {/* Expandable Filter & Sort Bar */}
      {showFilterBar && (
        <div className="shrink-0 flex flex-wrap items-center gap-2 p-2.5 rounded-xl border border-zinc-200 dark:border-zinc-800 bg-zinc-50/70 dark:bg-zinc-900/60 text-xs">
          <select
            value={sourceFilter}
            onChange={(e) => setSourceFilter(e.target.value)}
            aria-label={t("All Sources")}
            className="px-2.5 py-1.5 rounded-lg bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-700"
          >
            <option value="all">{t("All Sources")}</option>
            <option value="imported_ico">ICO</option>
            <option value="imported_image">{t("Converted Images")}</option>
            <option value="generated_preset">{t("Colors")}</option>
            <option value="generated_color">{t("Custom Colors")}</option>
            <option value="designed">{t("Created Designs")}</option>
            <option value="pack">{t("Packs")}</option>
            <option value="online">{t("Online")}</option>
            <option value="legacy_imported">{t("Older Icons")}</option>
          </select>

          <select
            value={sortBy}
            onChange={(e) => setSortBy(e.target.value)}
            aria-label={t("Sort icons")}
            className="px-2.5 py-1.5 rounded-lg bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-700"
          >
            <option value="created_desc">{t("Sort: Newest")}</option>
            <option value="recent">{t("Sort: Recently Used")}</option>
            <option value="most_used">{t("Sort: Most Used")}</option>
            <option value="favorites">{t("Sort: Favorites")}</option>
            <option value="name">{t("Sort: Name (A-Z)")}</option>
          </select>

          {(sourceFilter !== "all" || sortBy !== "created_desc") && (
            <button
              type="button"
              onClick={() => {
                setSourceFilter("all");
                setSortBy("created_desc");
              }}
              className="px-2 py-1 text-[11px] font-medium text-indigo-600 dark:text-indigo-400 hover:underline cursor-pointer"
            >
              {t("Reset")}
            </button>
          )}
        </div>
      )}

      {/* Bulk Selection Bar */}
      {selectedIds.size > 0 && (
        <div className="shrink-0 flex flex-wrap items-center justify-between gap-2 px-3 py-2 rounded-lg bg-indigo-50 dark:bg-indigo-500/10 border border-indigo-200 dark:border-indigo-500/30 text-xs">
          <div className="flex items-center gap-2 font-medium text-indigo-800 dark:text-indigo-200">
            <CheckSquare className="w-4 h-4" />
            <span>{t("{count} selected", { count: selectedIds.size })}</span>
            <button
              type="button"
              onClick={handleSelectAllVisible}
              className="underline hover:no-underline cursor-pointer"
            >
              {selectedIds.size === icons.length ? t("Deselect all") : t("Select all shown")}
            </button>
          </div>
          <div className="flex flex-wrap items-center gap-1.5">
            <button
              type="button"
              onClick={() => handleToggleFavorite(Array.from(selectedIds), true)}
              className="px-2 py-1 rounded bg-white dark:bg-zinc-800 border border-zinc-200 dark:border-zinc-700 hover:bg-zinc-50 dark:hover:bg-zinc-700 flex items-center gap-1 cursor-pointer"
            >
              <Heart className="w-3 h-3 text-rose-500" /> {t("Favorite")}
            </button>
            <button
              type="button"
              onClick={() => handleToggleFavorite(Array.from(selectedIds), false)}
              className="px-2 py-1 rounded bg-white dark:bg-zinc-800 border border-zinc-200 dark:border-zinc-700 hover:bg-zinc-50 dark:hover:bg-zinc-700 cursor-pointer"
            >
              {t("Unfavorite")}
            </button>

            {collections.length > 0 && (
              <div className="flex items-center gap-1">
                <select
                  value={bulkMoveTargetId}
                  onChange={(e) => setBulkMoveTargetId(e.target.value)}
                  aria-label={t("Target collection for bulk action")}
                  className="px-2 py-1 rounded bg-white dark:bg-zinc-800 border border-zinc-200 dark:border-zinc-700 text-xs"
                >
                  <option value="">{t("Choose collection...")}</option>
                  {collections.map((c) => (
                    <option key={c.id} value={c.id}>
                      {c.name}
                    </option>
                  ))}
                </select>
                <button
                  type="button"
                  disabled={!bulkMoveTargetId}
                  onClick={() => handleBulkCollectionAction("add")}
                  className="px-2 py-1 rounded bg-indigo-500 disabled:opacity-40 text-white font-medium cursor-pointer"
                >
                  {t("Add")}
                </button>
                {smartFilter === "collection" && activeCollectionId && (
                  <button
                    type="button"
                    disabled={!bulkMoveTargetId || bulkMoveTargetId === activeCollectionId}
                    onClick={() => handleBulkCollectionAction("move")}
                    className="px-2 py-1 rounded bg-zinc-700 disabled:opacity-40 text-white font-medium cursor-pointer"
                  >
                    {t("Move")}
                  </button>
                )}
              </div>
            )}

            {smartFilter === "collection" && activeCollectionId && (
              <button
                type="button"
                onClick={handleBulkRemoveFromCurrentCollection}
                className="px-2 py-1 rounded bg-amber-500/15 text-amber-700 dark:text-amber-300 border border-amber-400/30 hover:bg-amber-500/25 cursor-pointer"
              >
                {t("Remove from Collection")}
              </button>
            )}

            <button
              type="button"
              onClick={() => setShowPackExportModal(true)}
              className="px-2 py-1 rounded bg-emerald-600/15 text-emerald-700 dark:text-emerald-300 border border-emerald-500/30 hover:bg-emerald-600/25 flex items-center gap-1 cursor-pointer"
            >
              <PackageCheck className="w-3 h-3" /> {t("Export Pack")}
            </button>

            <button
              type="button"
              onClick={() => handleRequestDeleteIcons(Array.from(selectedIds))}
              className="px-2 py-1 rounded bg-red-500/15 text-red-700 dark:text-red-300 border border-red-400/30 hover:bg-red-500/25 flex items-center gap-1 cursor-pointer"
            >
              <Trash2 className="w-3 h-3" /> Delete Icons
            </button>
          </div>
        </div>
      )}

      {showImportPanel && (
        <LibraryImportPanel
          candidatePaths={candidatePaths}
          collections={collections}
          importRecursive={importRecursive}
          preserveFoldersAsCollections={preserveFoldersAsCollections}
          skipDuplicates={skipDuplicates}
          importTargetCollectionId={importTargetCollectionId}
          importPreview={importPreview}
          isPreviewLoading={isPreviewLoading}
          isImporting={isImporting}
          isDraggingFiles={isDraggingFiles}
          importProgress={importProgress}
          importReport={importReport}
          onPickFiles={handlePickImportFiles}
          onPickFolders={handlePickImportFolders}
          onClearCandidates={() => {
            setCandidatePaths([]);
            setImportPreview(null);
            setImportReport(null);
          }}
          onRemoveCandidate={(p) =>
            setCandidatePaths((prev) => prev.filter((item) => item !== p))
          }
          onChangeImportRecursive={setImportRecursive}
          onChangePreserveFolders={setPreserveFoldersAsCollections}
          onChangeSkipDuplicates={setSkipDuplicates}
          onChangeTargetCollectionId={setImportTargetCollectionId}
          onCreateCollection={handleCreateInlineImportCollection}
          onRunBulkImport={handleRunBulkImport}
          onCancelImport={() => {
            void libraryCancelImport();
          }}
        />
      )}

      {/* Main Split Body: Responsive Collections + Grid + Slide-over/Docked Inspector */}
      <div className="relative flex-1 min-h-0 flex flex-col @xl:flex-row gap-3">
        {!hideCollectionRail && (
          <CollectionRail
            smartFilter={smartFilter}
            activeCollectionId={activeCollectionId}
            collections={collections}
            showNewCollection={showNewCollection}
            newColName={newColName}
            newColDesc={newColDesc}
            onSelectSmartFilter={(filter) => {
              applyFilterNavigation(filter, null);
            }}
            onSelectCollection={(collectionId) => {
              applyFilterNavigation("collection", collectionId);
            }}
            onToggleShowNewCollection={() => setShowNewCollection((v) => !v)}
            onCancelNewCollection={() => setShowNewCollection(false)}
            onChangeNewColName={setNewColName}
            onChangeNewColDesc={setNewColDesc}
            onCreateCollection={handleCreateCollection}
            onMoveCollectionOrder={handleMoveCollectionOrder}
            onRequestDeleteCollection={handleRequestDeleteCollection}
          />
        )}

        <LibraryGrid
          smartFilter={smartFilter}
          activeCollection={activeCollection}
          activeCollectionIndex={activeCollectionIndex}
          collectionsCount={collections.length}
          focusedIcon={focusedIcon}
          showDetailsDrawer={showDetailsDrawer}
          loadError={loadError}
          isLoading={isLoading}
          searchText={searchText}
          icons={icons}
          visibleIcons={visibleIcons}
          selectedIds={selectedIds}
          selectedIconPath={selectedIconPath}
          focusedIconId={focusedIconId}
          brokenPreviewIds={brokenPreviewIds}
          gridRef={gridRef}
          loadMoreRef={loadMoreRef}
          onMoveCollectionOrder={handleMoveCollectionOrder}
          onRequestDeleteCollection={handleRequestDeleteCollection}
          onStartEditCollection={(col) => {
            setEditingCol(col);
            setEditColName(col.name);
            setEditColDesc(col.description || "");
          }}
          onOpenDetails={() => setShowDetailsDrawer(true)}
          onOpenImportPanel={() => setShowImportPanel(true)}
          onImportToCollection={handleOpenImportForActiveCollection}
          onGoToStudio={onGoToStudio}
          onGridKeyDown={handleGridKeyDown}
          onCardClick={handleCardClick}
          onToggleSelectId={toggleSelectId}
          onInspectIcon={(iconId) => {
            setFocusedIconId(iconId);
            setShowDetailsDrawer(true);
          }}
          onTogglePinned={handleTogglePinned}
          onToggleFavorite={handleToggleFavorite}
          onMarkPreviewBroken={markPreviewBroken}
          onShowMore={() => setVisibleCount((prev) => Math.min(icons.length, prev + 80))}
          gridSizePx={gridSizePx}
        />

        {focusedIcon && showDetailsDrawer && (
          <LibraryDetailsDrawer
            focusedIcon={focusedIcon}
            collections={collections}
            brokenPreviewIds={brokenPreviewIds}
            renameValue={renameValue}
            isRenaming={isRenaming}
            isDeleting={isDeleting}
            onClose={() => setShowDetailsDrawer(false)}
            onMarkPreviewBroken={markPreviewBroken}
            onRemoveMissingEntry={(iconId) => {
              void executeDeleteIcons([iconId], false);
            }}
            onChangeRenameValue={setRenameValue}
            onSubmitRename={handleRenameSubmit}
            onToggleMembership={handleToggleMembership}
            onActivateIcon={handleActivateIcon}
            onEditDesignInStudio={onEditDesignInStudio}
            onDetachFromPack={handleDetachFromPack}
            onRequestDeleteIcon={(iconId) => handleRequestDeleteIcons([iconId])}
          />
        )}
      </div>

      <LibraryModals
        editingCol={editingCol}
        editColName={editColName}
        editColDesc={editColDesc}
        deleteColTarget={deleteColTarget}
        deleteModal={deleteModal}
        isDeleting={isDeleting}
        onChangeEditColName={setEditColName}
        onChangeEditColDesc={setEditColDesc}
        onCloseEditCol={() => setEditingCol(null)}
        onSaveEditCol={handleSaveEditCollection}
        onCloseDeleteCol={() => setDeleteColTarget(null)}
        onConfirmDeleteCol={() => {
          if (deleteColTarget) void deleteCollectionNow(deleteColTarget);
        }}
        onCloseDeleteIcons={() => setDeleteModal(null)}
        onChangePurgeFiles={(checked) =>
          setDeleteModal((prev) => (prev ? { ...prev, purgeFiles: checked } : prev))
        }
        onConfirmDeleteIcons={() => {
          if (deleteModal) void executeDeleteIcons(deleteModal.ids, deleteModal.purgeFiles);
        }}
      />

      <LegacyDiscoveryModal
        isOpen={Boolean(showLegacyModal && legacyDiscovery)}
        legacyDiscovery={legacyDiscovery}
        legacyFilteredItems={legacyFilteredItems}
        legacyAutoColorCount={legacyAutoColorCount}
        legacySearch={legacySearch}
        hideAutoColorLegacy={hideAutoColorLegacy}
        selectedLegacyPaths={selectedLegacyPaths}
        isImportingLegacy={isImportingLegacy}
        onClose={() => setShowLegacyModal(false)}
        onChangeLegacySearch={setLegacySearch}
        onChangeHideAutoColorLegacy={setHideAutoColorLegacy}
        onSelectAllFiltered={() => {
          const next = new Set(selectedLegacyPaths);
          for (const item of legacyFilteredItems) {
            if (!item.already_in_library) next.add(item.file_path);
          }
          setSelectedLegacyPaths(next);
        }}
        onClearSelection={() => setSelectedLegacyPaths(new Set())}
        onTogglePath={(path) => {
          const item = legacyDiscovery?.items.find((it) => it.file_path === path);
          if (item?.already_in_library) return;
          setSelectedLegacyPaths((prev) => {
            const next = new Set(prev);
            if (next.has(path)) next.delete(path);
            else next.add(path);
            return next;
          });
        }}
        onIgnoreLegacyDiscovery={handleIgnoreLegacyDiscovery}
        onRegisterLegacyIcons={handleRegisterLegacyIcons}
      />

      <PackImportModal
        isOpen={showPackImportModal}
        initialArchivePath={packImportInitialPath}
        collections={collections}
        onClose={() => {
          setShowPackImportModal(false);
          setPackImportInitialPath(null);
        }}
        onInstalled={async () => {
          await refreshLibrary();
          onContextMenuPinsChanged?.();
        }}
        onShowStatus={onShowStatus}
      />

      <PackExportModal
        isOpen={showPackExportModal}
        collections={collections}
        selectedIconIds={Array.from(selectedIds)}
        initialCollectionId={smartFilter === "collection" ? activeCollectionId : null}
        onClose={() => setShowPackExportModal(false)}
        onShowStatus={onShowStatus}
      />
    </div>
  );
}
