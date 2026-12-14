import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  BookmarkPlus,
  Check,
  ChevronDown,
  Database,
  Download,
  Eye,
  EyeOff,
  FileJson,
  Globe,
  Layers,
  Loader2,
  Package,
  RefreshCw,
  Search,
  ShieldAlert,
  ShieldCheck,
  Sliders,
  Sparkles,
  Trash2,
  X,
} from "lucide-react";
import { useLanguage } from "../lib/i18n";
import { clearMemoryIconCache } from "./CachedIconImage";
import { Modal } from "./Modal";
import {
  cancelOfflinePackDownload,
  deleteOfflineIconifySet,
  downloadIconifySetOffline,
  generateDesignedIcon,
  libraryBrowseCatalog,
  libraryClearDisposableCache,
  libraryGetSettings,
  libraryListCollections,
  librarySaveCatalogItem,
  librarySaveDesignedIcon,
  librarySaveSettings,
  librarySetProviderPreferences,
  listOfflineDownloadedCollections,
  listOfflineIconifySets,
  onlineListIconSets,
  onlineSearchIcons,
  packBrowseCommunity,
  packInstallBuiltin,
  packInstallCommunity,
  packListBuiltin,
  packListInstalled,
  packSetState,
  packUninstall,
  selectCommunityIndexDialog,
} from "../lib/invoke";
import {
  FOLDER_SWATCHES,
  buildCatalogFolderDesignOptions,
  loadOfflineCatalog,
  normalizeOnlineIcon,
  renderVectorOverlayPngDataUrl,
  type FolderColorSwatch,
  type LoadedOfflineCatalog,
  type NormalizedVectorIcon,
} from "../lib/vectorIconRender";
import { WindowsFolderIcon } from "./IconGrid";
import { VectorGlyph } from "./VectorGlyph";
import { FolderGalleryView } from "./FolderGalleryView";
import { OfflineDownloadedGallery } from "./OfflineDownloadedGallery";
import type {
  BuiltinPackSummary,
  CatalogBrowseResponse,
  CatalogItemSpec,
  CommunityBrowseResponse,
  CommunityPackEntry,
  InstalledPackSummary,
  LibraryCollection,
  LibrarySettings,
  OfflineDownloadedCollection,
  OfflineIconifySetBundle,
  OnlineIconSetSpec,
  ProviderRecord,
  StagedDesignMeta,
} from "../lib/types";
import type { StatusMessage } from "../hooks/useFolderIcon";

interface IconLibraryTabProps {
  selectedIconPath?: string | null;
  selectedRemoteUrl?: string | null;
  onSelectIcon?: (
    iconPath: string,
    previewUrl: string,
    designMeta?: StagedDesignMeta | null
  ) => void;
  onSelectRemoteIcon?: (assetUrl: string, name: string) => void;
  onSavedToLibrary: (
    iconPath: string,
    previewUrl: string,
    designMeta?: StagedDesignMeta | null
  ) => void;
  onShowStatus: (msg: StatusMessage) => void;
  onSettingsUpdated?: (settings: LibrarySettings) => void;
  onPacksChanged?: () => void;
  confirmBeforeDestructive?: boolean;
  refreshToken?: number;
  gridSizePx?: number;
}

const INITIAL_BATCH = 60;

export function IconLibraryTab({
  selectedIconPath = null,
  selectedRemoteUrl = null,
  onSelectIcon,
  onSelectRemoteIcon,
  onSavedToLibrary,
  onShowStatus,
  onSettingsUpdated,
  onPacksChanged,
  confirmBeforeDestructive = true,
  refreshToken = 0,
  gridSizePx = 108,
}: IconLibraryTabProps) {
  const iconBoxPx = Math.max(40, Math.round(gridSizePx * 0.52));
  const glyphPx = Math.max(18, Math.round(gridSizePx * 0.24));
  const { t } = useLanguage();
  const [sectionView, setSectionView] = useState<"gallery" | "browse" | "packs">("gallery");

  // Offline 8,000+ Open-Source Catalog state
  const [offlineCatalog, setOfflineCatalog] = useState<LoadedOfflineCatalog | null>(null);
  const [offlineError, setOfflineError] = useState<string | null>(null);
  const [isLoadingOffline, setIsLoadingOffline] = useState(true);
  const [selectedCategory, setSelectedCategory] = useState<string>("all");
  const [selectedSwatch, setSelectedSwatch] = useState<FolderColorSwatch>(FOLDER_SWATCHES[1]);
  const [iconSearchInput, setIconSearchInput] = useState("");
  const [debouncedQuery, setDebouncedQuery] = useState("");
  const [visibleCount, setVisibleCount] = useState(INITIAL_BATCH);

  // Optional Online Iconify Open-Source Catalog state
  const [onlineSets, setOnlineSets] = useState<OnlineIconSetSpec[]>([]);
  const [selectedOnlinePrefix, setSelectedOnlinePrefix] = useState<string>("all");
  const [onlineIcons, setOnlineIcons] = useState<NormalizedVectorIcon[]>([]);
  const [isSearchingOnline, setIsSearchingOnline] = useState(false);
  const [onlineNotice, setOnlineNotice] = useState<string | null>(null);
  const [activeVectorId, setActiveVectorId] = useState<string | null>(null);
  const [preparingVectorId, setPreparingVectorId] = useState<string | null>(null);
  const [savingVectorId, setSavingVectorId] = useState<string | null>(null);
  const [offlineCollections, setOfflineCollections] = useState<OfflineDownloadedCollection[]>([]);
  const [offlineIconifySets, setOfflineIconifySets] = useState<OfflineIconifySetBundle[]>([]);
  const [downloadingSetPrefix, setDownloadingSetPrefix] = useState<string | null>(null);

  // Backend Packs & Settings state
  const [catalog, setCatalog] = useState<CatalogBrowseResponse | null>(null);
  const [settings, setSettings] = useState<LibrarySettings | null>(null);
  const [collections, setCollections] = useState<LibraryCollection[]>([]);
  const [builtinPacks, setBuiltinPacks] = useState<BuiltinPackSummary[]>([]);
  const [installedPacks, setInstalledPacks] = useState<InstalledPackSummary[]>([]);
  const [communityCatalog, setCommunityCatalog] = useState<CommunityBrowseResponse | null>(null);

  const [targetCollectionId, setTargetCollectionId] = useState<string>("");
  const [search, setSearch] = useState("");
  const [communityUrlInput, setCommunityUrlInput] = useState("");
  const [communitySearch, setCommunitySearch] = useState("");
  const [communityTag, setCommunityTag] = useState("");

  const [isLoadingPacks, setIsLoadingPacks] = useState(true);
  const [savingItemId, setSavingItemId] = useState<string | null>(null);
  const [busyPackId, setBusyPackId] = useState<string | null>(null);
  const [isClearingCache, setIsClearingCache] = useState(false);
  const [confirmClearCache, setConfirmClearCache] = useState(false);
  const [isLoadingCommunity, setIsLoadingCommunity] = useState(false);
  const [showAdvanced, setShowAdvanced] = useState(false);
  const [uninstallTarget, setUninstallTarget] = useState<InstalledPackSummary | null>(null);
  const [keepCustomizedOnUninstall, setKeepCustomizedOnUninstall] = useState(true);

  const gridScrollRef = useRef<HTMLDivElement>(null);
  const loadMoreRef = useRef<HTMLDivElement>(null);
  const onlineSearchSeqRef = useRef<number>(0);

  const inkHex = selectedSwatch.lit > 0.56 ? "#1E2430" : "#FFFFFF";
  const onlineEnabled = Boolean(settings && !settings.disable_all_online_providers);

  // Load 8,000+ local offline catalog on tab mount
  useEffect(() => {
    let active = true;
    setIsLoadingOffline(true);
    setOfflineError(null);
    loadOfflineCatalog()
      .then((loaded) => {
        if (active) setOfflineCatalog(loaded);
      })
      .catch((err: unknown) => {
        if (active) {
          setOfflineError(
            err instanceof Error ? err.message : "Could not load offline icon catalog."
          );
        }
      })
      .finally(() => {
        if (active) setIsLoadingOffline(false);
      });
    return () => {
      active = false;
    };
  }, []);

  const loadOfflinePacks = useCallback(async () => {
    const [cols, iconifyBundles] = await Promise.all([
      listOfflineDownloadedCollections().catch(() => [] as OfflineDownloadedCollection[]),
      listOfflineIconifySets().catch(() => [] as OfflineIconifySetBundle[]),
    ]);
    setOfflineCollections(cols);
    setOfflineIconifySets(iconifyBundles);
  }, []);

  useEffect(() => {
    onlineListIconSets()
      .then(setOnlineSets)
      .catch(() => {});
    void loadOfflinePacks();
  }, [loadOfflinePacks]);

  useEffect(() => {
    const timer = setTimeout(() => {
      setDebouncedQuery(iconSearchInput.trim());
    }, 180);
    return () => clearTimeout(timer);
  }, [iconSearchInput]);

  useEffect(() => {
    setVisibleCount(INITIAL_BATCH);
  }, [debouncedQuery, selectedCategory, selectedOnlinePrefix, onlineEnabled]);

  const loadCommunity = useCallback(
    async (explicitSource?: string | null) => {
      setIsLoadingCommunity(true);
      try {
        const res = await packBrowseCommunity(
          explicitSource ?? (communityUrlInput.trim() || null),
          communitySearch.trim() || null,
          communityTag.trim() || null
        );
        setCommunityCatalog(res);
      } catch (err: unknown) {
        onShowStatus({
          text: typeof err === "string" ? err : "Failed loading community pack catalog.",
          type: "error",
        });
      } finally {
        setIsLoadingCommunity(false);
      }
    },
    [communityUrlInput, communitySearch, communityTag, onShowStatus]
  );

  const loadAll = useCallback(async () => {
    setIsLoadingPacks(true);
    try {
      const [catRes, cfgRes, colRes, builtRes, instRes] = await Promise.all([
        libraryBrowseCatalog(null, null, search.trim() || null),
        libraryGetSettings(),
        libraryListCollections(),
        packListBuiltin(),
        packListInstalled(),
      ]);
      setCatalog(catRes);
      setSettings(cfgRes);
      setCollections(colRes);
      setBuiltinPacks(builtRes);
      setInstalledPacks(instRes);
      if (cfgRes.community_catalog_url) {
        setCommunityUrlInput((prev) => prev || cfgRes.community_catalog_url || "");
        setShowAdvanced(true);
      }
      const commRes = await packBrowseCommunity(
        cfgRes.community_catalog_url || null,
        communitySearch.trim() || null,
        communityTag.trim() || null
      ).catch(() => null);
      if (commRes) {
        setCommunityCatalog(commRes);
      }
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : "Failed loading catalog and pack settings.",
        type: "error",
      });
    } finally {
      setIsLoadingPacks(false);
    }
  }, [onShowStatus, search, communitySearch, communityTag]);

  useEffect(() => {
    loadAll();
  }, [loadAll, refreshToken]);

  // Trigger optional Iconify online search when online sets are enabled & query is non-empty
  useEffect(() => {
    if (!onlineEnabled || !debouncedQuery) {
      setOnlineIcons([]);
      setOnlineNotice(null);
      setIsSearchingOnline(false);
      return;
    }

    const seq = ++onlineSearchSeqRef.current;
    setIsSearchingOnline(true);
    setOnlineNotice(null);

    onlineSearchIcons(
      debouncedQuery,
      selectedOnlinePrefix === "all" ? null : selectedOnlinePrefix,
      48
    )
      .then((res) => {
        if (seq !== onlineSearchSeqRef.current) return;
        setOnlineIcons(res.items.map((item) => normalizeOnlineIcon(item)));
      })
      .catch((err: unknown) => {
        if (seq !== onlineSearchSeqRef.current) return;
        setOnlineIcons([]);
        setOnlineNotice(
          typeof err === "string"
            ? err
            : "Online icon search is unavailable right now; showing offline icons."
        );
      })
      .finally(() => {
        if (seq === onlineSearchSeqRef.current) {
          setIsSearchingOnline(false);
        }
      });
  }, [onlineEnabled, debouncedQuery, selectedOnlinePrefix]);

  const allOfflineCategories = useMemo(() => {
    const set = new Set<string>(offlineCatalog?.categories ?? []);
    for (const bundle of offlineIconifySets) {
      for (const cat of bundle.categories) {
        set.add(cat);
      }
      if (bundle.categories.length === 0) {
        set.add(bundle.name);
      }
    }
    return Array.from(set);
  }, [offlineCatalog, offlineIconifySets]);

  const filteredIcons = useMemo(() => {
    const q = debouncedQuery.toLowerCase();
    const tokens = q ? q.split(/\s+/).filter(Boolean) : [];
    const downloadedSetIcons = offlineIconifySets.flatMap((bundle) =>
      bundle.items.map((item) => normalizeOnlineIcon(item, true))
    );
    const combinedOffline = [...(offlineCatalog?.icons ?? []), ...downloadedSetIcons];

    const offlineMatches = combinedOffline.filter((icon) => {
      if (selectedCategory !== "all" && icon.category !== selectedCategory) {
        return false;
      }
      if (tokens.length === 0) return true;
      const nameLower = icon.name.toLowerCase();
      const idLower = icon.id.toLowerCase();
      const catLower = icon.category.toLowerCase();
      return tokens.every(
        (tok) => nameLower.includes(tok) || idLower.includes(tok) || catLower.includes(tok)
      );
    });

    if (tokens.length > 0) {
      const firstToken = tokens[0];
      offlineMatches.sort((a, b) => {
        const aStarts = a.name.toLowerCase().startsWith(firstToken);
        const bStarts = b.name.toLowerCase().startsWith(firstToken);
        if (aStarts && !bStarts) return -1;
        if (!aStarts && bStarts) return 1;
        return a.name.localeCompare(b.name);
      });
    }

    if (onlineEnabled && onlineIcons.length > 0 && selectedCategory === "all") {
      const existingIds = new Set(offlineMatches.map((i) => i.id));
      const uniqueOnline = onlineIcons.filter((i) => !existingIds.has(i.id));
      return selectedOnlinePrefix !== "all"
        ? [...uniqueOnline, ...offlineMatches]
        : [...offlineMatches, ...uniqueOnline];
    }

    return offlineMatches;
  }, [
    offlineCatalog,
    offlineIconifySets,
    selectedCategory,
    debouncedQuery,
    onlineEnabled,
    onlineIcons,
    selectedOnlinePrefix,
  ]);

  const visibleIcons = useMemo(
    () => filteredIcons.slice(0, visibleCount),
    [filteredIcons, visibleCount]
  );

  useEffect(() => {
    const sentinel = loadMoreRef.current;
    if (!sentinel || visibleCount >= filteredIcons.length) return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries[0]?.isIntersecting) {
          setVisibleCount((prev) => Math.min(filteredIcons.length, prev + 60));
        }
      },
      { root: gridScrollRef.current, rootMargin: "220px" }
    );
    observer.observe(sentinel);
    return () => observer.disconnect();
  }, [filteredIcons.length, visibleCount]);

  const updateSettings = async (next: LibrarySettings) => {
    setSettings(next);
    try {
      await librarySaveSettings(next);
      onSettingsUpdated?.(next);
      await loadAll();
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : "Failed saving library settings.",
        type: "error",
      });
    }
  };

  const handleToggleOnlineSets = async () => {
    if (!settings) return;
    const nextOffline = !settings.disable_all_online_providers;
    await updateSettings({
      ...settings,
      disable_all_online_providers: nextOffline,
      hide_online_collections: nextOffline ? settings.hide_online_collections : false,
    });
  };

  const buildComposedDesignPayload = async (icon: NormalizedVectorIcon) => {
    const overlayDataUrl = await renderVectorOverlayPngDataUrl(icon, inkHex);
    return buildCatalogFolderDesignOptions(overlayDataUrl, selectedSwatch, inkHex);
  };

  const buildCatalogEditableDoc = (icon: NormalizedVectorIcon, stickerDataUrl?: string | null) =>
    JSON.stringify({
      version: 1,
      hue: selectedSwatch.hue,
      saturation: selectedSwatch.sat,
      lightness: selectedSwatch.lit,
      customStickerDataUrl: stickerDataUrl ?? null,
      stickerScale: 0.42,
      stickerOffsetX: 0,
      stickerOffsetY: 0,
      stickerOpacity: 0.94,
      stickerTintHex: inkHex,
      showBase: true,
      showSticker: true,
      showCover: false,
      showText: false,
      catalogSource: {
        id: icon.id,
        attribution: icon.attribution,
        license: icon.license,
      },
    });

  const handleSelectCatalogIcon = async (icon: NormalizedVectorIcon) => {
    setPreparingVectorId(icon.id);
    try {
      const options = await buildComposedDesignPayload(icon);
      const editableDoc = buildCatalogEditableDoc(icon, options.sticker_data_url);
      const res = await generateDesignedIcon(options);
      setActiveVectorId(icon.id);
      if (onSelectIcon) {
        onSelectIcon(res.icon_path, res.preview_data_url, {
          designJson: editableDoc,
          sourceIconId: null,
        });
      } else {
        onSavedToLibrary(res.icon_path, res.preview_data_url, {
          designJson: editableDoc,
          sourceIconId: null,
        });
      }
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : "Could not prepare folder icon.",
        type: "error",
      });
    } finally {
      setPreparingVectorId(null);
    }
  };

  const handleBookmarkCatalogIcon = async (icon: NormalizedVectorIcon) => {
    setSavingVectorId(icon.id);
    try {
      const options = await buildComposedDesignPayload(icon);
      const editableDoc = buildCatalogEditableDoc(icon, options.sticker_data_url);
      const outcome = await librarySaveDesignedIcon(
        `${icon.name} (${selectedSwatch.name})`,
        options,
        targetCollectionId || null,
        editableDoc
      );
      onSavedToLibrary(outcome.icon.file_path, outcome.icon.preview_data_url || "", {
        designJson: outcome.icon.design_json || editableDoc,
        sourceIconId: outcome.icon.id,
      });
      onShowStatus({
        text: t('Saved "{name}" ({license}) to My Icons.', {
          name: outcome.icon.display_name,
          license: icon.license,
        }),
        type: "success",
      });
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : t("Could not save icon to My Icons."),
        type: "error",
      });
    } finally {
      setSavingVectorId(null);
    }
  };

  const handleToggleProvider = async (
    provider: ProviderRecord,
    nextEnabled: boolean,
    nextHidden: boolean
  ) => {
    try {
      await librarySetProviderPreferences(provider.id, nextEnabled, nextHidden);
      await loadAll();
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : t("Cannot update provider settings."),
        type: "error",
      });
    }
  };

  const handleSaveCatalogItem = async (item: CatalogItemSpec) => {
    setSavingItemId(item.id);
    try {
      const outcome = await librarySaveCatalogItem(
        item.provider_id,
        item.id,
        targetCollectionId || null,
        item.name
      );
      onSavedToLibrary(
        outcome.icon.file_path,
        outcome.icon.preview_data_url || item.preview_data_url || ""
      );
      onPacksChanged?.();
      onShowStatus({
        text: t('Saved "{name}" ({license}) to My Icons.', {
          name: outcome.icon.display_name,
          license: item.license_name,
        }),
        type: "success",
      });
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : t("Failed saving catalog icon to My Icons."),
        type: "error",
      });
    } finally {
      setSavingItemId(null);
    }
  };

  const handleInstallBuiltin = async (pack: BuiltinPackSummary) => {
    setBusyPackId(pack.id);
    try {
      const report = await packInstallBuiltin(pack.id, "update");
      await loadAll();
      onPacksChanged?.();
      onShowStatus({
        text: t('Pack "{name}" v{version} {status}: {added} added, {updated} updated.', {
          name: pack.name,
          version: report.version,
          status: report.status,
          added: report.imported_count,
          updated: report.updated_count,
        }),
        type: "success",
      });
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : t('Failed installing pack "{name}".', { name: pack.name }),
        type: "error",
      });
    } finally {
      setBusyPackId(null);
    }
  };

  const handleTogglePackState = async (
    pack: InstalledPackSummary,
    nextEnabled: boolean,
    nextHidden: boolean
  ) => {
    setBusyPackId(pack.pack_id);
    try {
      await packSetState(pack.pack_id, nextEnabled, nextHidden);
      await loadAll();
      onPacksChanged?.();
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : t("Failed updating pack visibility."),
        type: "error",
      });
    } finally {
      setBusyPackId(null);
    }
  };

  const handleConfirmUninstallPack = async () => {
    if (!uninstallTarget) return;
    setBusyPackId(uninstallTarget.pack_id);
    try {
      const res = await packUninstall(uninstallTarget.pack_id, keepCustomizedOnUninstall);
      setUninstallTarget(null);
      await loadAll();
      onPacksChanged?.();
      onShowStatus({
        text: t('Removed "{id}": kept {kept} customized icon(s) and preserved all {files} .ico asset(s) used on disk.', {
          id: res.pack_id,
          kept: res.preserved_customized_count,
          files: res.preserved_asset_files_count,
        }),
        type: "info",
      });
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : t("Failed removing pack."),
        type: "error",
      });
    } finally {
      setBusyPackId(null);
    }
  };

  const handleSaveCommunityUrl = async () => {
    if (!settings) return;
    const clean = communityUrlInput.trim() || null;
    await updateSettings({ ...settings, community_catalog_url: clean });
    await loadCommunity(clean);
  };

  const handleBrowseLocalCommunityIndex = async () => {
    const picked = await selectCommunityIndexDialog();
    if (!picked) return;
    setCommunityUrlInput(picked);
    if (settings) {
      await updateSettings({ ...settings, community_catalog_url: picked });
    }
    await loadCommunity(picked);
  };

  const handleInstallCommunityPack = async (entry: CommunityPackEntry) => {
    setBusyPackId(entry.id);
    try {
      const report = await packInstallCommunity(
        entry.id,
        communityUrlInput.trim() || null,
        "update"
      );
      await loadAll();
      onPacksChanged?.();
      onShowStatus({
        text: t('Pack "{name}" v{version} verified via SHA-256 and {status} ({added} added, {updated} updated).', {
          name: entry.name,
          version: report.version,
          status: report.status,
          added: report.imported_count,
          updated: report.updated_count,
        }),
        type: "success",
      });
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : t('Failed installing pack "{name}".', { name: entry.name }),
        type: "error",
      });
    } finally {
      setBusyPackId(null);
    }
  };

  const handleClearDisposableCache = async () => {
    setIsClearingCache(true);
    setConfirmClearCache(false);
    try {
      const [res] = await Promise.all([
        libraryClearDisposableCache(),
        clearMemoryIconCache(),
      ]);
      onShowStatus({
        text: t("Cleared {removed} cache file(s). All {preserved} saved icons remain untouched.", {
          removed: res.removed_files,
          preserved: res.preserved_library_assets,
        }),
        type: "info",
      });
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : t("Failed clearing disposable cache."),
        type: "error",
      });
    } finally {
      setIsClearingCache(false);
    }
  };

  const coreProviders = (catalog?.providers ?? []).filter((p) => p.kind !== "pack");
  const totalOfflineCount =
    (offlineCatalog?.icons.length ?? 0) +
    offlineIconifySets.reduce((sum, b) => sum + b.items.length, 0);

  const offlineIconifyPrefixes = useMemo(
    () => new Set(offlineIconifySets.map((s) => s.prefix)),
    [offlineIconifySets]
  );

  const handleSaveIconifySetOffline = async (prefix: string) => {
    setDownloadingSetPrefix(prefix);
    try {
      const bundle = await downloadIconifySetOffline(prefix);
      await loadOfflinePacks();
      onShowStatus({
        text: t('Saved "{name}" ({count} icons) for offline use.', {
          name: bundle.name,
          count: bundle.icon_count,
        }),
        type: "success",
      });
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : t("Failed saving icon set offline."),
        type: "error",
      });
    } finally {
      setDownloadingSetPrefix(null);
    }
  };

  const handleRemoveOfflineIconifySet = async (prefix: string, name: string) => {
    try {
      await deleteOfflineIconifySet(prefix);
      await loadOfflinePacks();
      onShowStatus({
        text: t('Removed offline pack "{name}".', { name }),
        type: "info",
      });
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : t("Failed removing offline pack."),
        type: "error",
      });
    }
  };

  return (
    <div className="h-full flex flex-col gap-3 min-h-0 @container">
      {/* Unified Sub-Header: Switch between Community Gallery, 8,000+ Offline Icons, and Starter Packs */}
      <div className="shrink-0 flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-1 p-1 rounded-xl bg-zinc-100 dark:bg-zinc-900 border border-zinc-200/80 dark:border-zinc-800">
          <button
            type="button"
            onClick={() => setSectionView("gallery")}
            className={`px-3 py-1.5 rounded-lg text-xs font-semibold flex items-center gap-1.5 transition-all cursor-pointer ${
              sectionView === "gallery"
                ? "bg-white dark:bg-zinc-800 text-blue-600 dark:text-blue-400 shadow-xs"
                : "text-zinc-600 dark:text-zinc-400 hover:text-zinc-900 dark:hover:text-zinc-100"
            }`}
          >
            <Globe className="w-3.5 h-3.5" />
            <span>{t("Community Gallery")}</span>
          </button>

          <button
            type="button"
            onClick={() => setSectionView("browse")}
            className={`px-3 py-1.5 rounded-lg text-xs font-semibold flex items-center gap-1.5 transition-all cursor-pointer ${
              sectionView === "browse"
                ? "bg-white dark:bg-zinc-800 text-blue-600 dark:text-blue-400 shadow-xs"
                : "text-zinc-600 dark:text-zinc-400 hover:text-zinc-900 dark:hover:text-zinc-100"
            }`}
          >
            <Sparkles className="w-3.5 h-3.5" />
            <span>{t("Offline Icons")}</span>
            {totalOfflineCount > 0 && (
              <span className="text-[10px] px-1.5 py-0.2 rounded-full bg-blue-500/10 text-blue-600 dark:text-blue-400 font-bold">
                {totalOfflineCount.toLocaleString()}+
              </span>
            )}
          </button>

          <button
            type="button"
            onClick={() => setSectionView("packs")}
            className={`px-3 py-1.5 rounded-lg text-xs font-semibold flex items-center gap-1.5 transition-all cursor-pointer ${
              sectionView === "packs"
                ? "bg-white dark:bg-zinc-800 text-indigo-600 dark:text-indigo-400 shadow-xs"
                : "text-zinc-600 dark:text-zinc-400 hover:text-zinc-900 dark:hover:text-zinc-100"
            }`}
          >
            <Package className="w-3.5 h-3.5" />
            <span>{t("Starter Packs")}</span>
          </button>
        </div>

        {sectionView === "browse" && (
          <button
            type="button"
            disabled={!settings}
            onClick={handleToggleOnlineSets}
            title={
              onlineEnabled
                ? t("Online open-source icon sets active (Material, Fluent, Phosphor, Remix, Bootstrap)")
                : t("Turn on to also search 25,000+ open-source icons online")
            }
            className={`px-2.5 py-1.5 rounded-xl border text-xs font-medium flex items-center gap-1.5 transition-colors cursor-pointer ${
              onlineEnabled
                ? "border-emerald-400/60 bg-emerald-500/10 text-emerald-700 dark:text-emerald-300"
                : "border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900 text-zinc-600 dark:text-zinc-300 hover:bg-zinc-100 dark:hover:bg-zinc-800"
            }`}
          >
            <Globe className="w-3.5 h-3.5" />
            <span>{t("Online Sets")}:</span>
            <span className="font-bold">{onlineEnabled ? t("On") : t("Off")}</span>
          </button>
        )}
      </div>

      {/* VIEW 0: DIRECT UPSTREAM COMMUNITY FOLDER GALLERY */}
      {sectionView === "gallery" &&
        (onlineEnabled ? (
          <FolderGalleryView
            selectedRemoteUrl={selectedRemoteUrl}
            tileSizePx={gridSizePx}
            onSelectRemoteIcon={(url, name) => {
              if (onSelectRemoteIcon) {
                onSelectRemoteIcon(url, name);
              }
            }}
            onSavedToLibrary={onSavedToLibrary}
            onOfflineCollectionsChanged={() => {
              void loadOfflinePacks();
              onPacksChanged?.();
            }}
            onShowStatus={onShowStatus}
            onSwitchToOffline={() => setSectionView("browse")}
            confirmBeforeDestructive={confirmBeforeDestructive}
          />
        ) : offlineCollections.length > 0 ? (
          <div className="flex-1 min-h-0 overflow-y-auto space-y-4 pr-1">
            <div className="rounded-2xl border border-zinc-200 dark:border-zinc-800 bg-zinc-50/70 dark:bg-zinc-900/50 p-4 flex flex-wrap items-center justify-between gap-3">
              <div className="space-y-0.5 min-w-0">
                <h3 className="text-xs font-bold text-zinc-900 dark:text-zinc-100">
                  {t("Online Galleries Are Off")}
                </h3>
                <p className="text-[11px] text-zinc-500 dark:text-zinc-400">
                  {t("Showing your locally saved offline collections below. Turn on online galleries to download more.")}
                </p>
              </div>
              <div className="flex items-center gap-2 shrink-0">
                <button
                  type="button"
                  disabled={!settings}
                  onClick={handleToggleOnlineSets}
                  className="px-3 py-1.5 rounded-xl bg-blue-600 hover:bg-blue-700 disabled:opacity-50 text-white text-xs font-semibold cursor-pointer"
                >
                  {t("Turn On Online Galleries")}
                </button>
                <button
                  type="button"
                  onClick={() => setSectionView("browse")}
                  className="px-3 py-1.5 rounded-xl border border-zinc-200 dark:border-zinc-700 bg-white dark:bg-zinc-900 hover:bg-zinc-100 dark:hover:bg-zinc-800 text-xs font-medium text-zinc-700 dark:text-zinc-200 cursor-pointer"
                >
                  {t("Offline Icons")}
                </button>
              </div>
            </div>

            <OfflineDownloadedGallery
              collections={offlineCollections}
              selectedIconPath={selectedIconPath}
              tileSizePx={gridSizePx}
              onSelectLocalIcon={(iconPath, previewUrl) => {
                onSelectIcon?.(iconPath, previewUrl);
              }}
              onShowStatus={onShowStatus}
              onChanged={() => {
                void loadOfflinePacks();
              }}
            />
          </div>
        ) : (
          <div className="flex-1 min-h-0 flex items-center justify-center p-6">
            <div className="max-w-md w-full rounded-2xl border border-zinc-200 dark:border-zinc-800 bg-zinc-50/70 dark:bg-zinc-900/50 p-6 text-center space-y-3">
              <div className="w-10 h-10 mx-auto rounded-xl bg-blue-500/10 text-blue-600 dark:text-blue-400 flex items-center justify-center">
                <Globe className="w-5 h-5" />
              </div>
              <h3 className="text-sm font-bold text-zinc-900 dark:text-zinc-100">
                {t("Online Galleries Are Off")}
              </h3>
              <p className="text-xs text-zinc-600 dark:text-zinc-400 leading-relaxed">
                {t(
                  "Community Gallery fetches icons on demand from third-party GitHub repositories (some still pending redistribution permission). Turn on online galleries to browse them, or use the 8,000+ Offline Icons."
                )}
              </p>
              <div className="flex flex-wrap items-center justify-center gap-2 pt-1">
                <button
                  type="button"
                  disabled={!settings}
                  onClick={handleToggleOnlineSets}
                  className="px-3.5 py-2 rounded-xl bg-blue-600 hover:bg-blue-700 disabled:opacity-50 text-white text-xs font-semibold cursor-pointer"
                >
                  {t("Turn On Online Galleries")}
                </button>
                <button
                  type="button"
                  onClick={() => setSectionView("browse")}
                  className="px-3.5 py-2 rounded-xl border border-zinc-200 dark:border-zinc-700 bg-white dark:bg-zinc-900 hover:bg-zinc-100 dark:hover:bg-zinc-800 text-xs font-medium text-zinc-700 dark:text-zinc-200 cursor-pointer"
                >
                  {t("Offline Icons")}
                </button>
              </div>
            </div>
          </div>
        ))}

      {/* VIEW 1: 8,000+ OFFLINE + 25,000+ ONLINE ICON BROWSER */}
      {sectionView === "browse" && (
        <div className="flex-1 min-h-0 flex flex-col gap-2.5">
          {/* Search Input & Folder Color Swatches */}
          <div className="shrink-0 flex flex-col gap-2">
            <div className="flex flex-wrap items-center gap-2">
              <div className="relative flex-1 min-w-[200px]">
                <Search className="w-3.5 h-3.5 text-zinc-400 absolute left-3 top-1/2 -translate-y-1/2" />
                <input
                  type="text"
                  value={iconSearchInput}
                  onChange={(e) => setIconSearchInput(e.target.value)}
                  placeholder={
                    onlineEnabled
                      ? t("Search 8,000+ offline & 25,000+ online icons...")
                      : t("Search 8,000+ icons (music, code, game, star)...")
                  }
                  aria-label={t("Search icons")}
                  className="w-full pl-8 pr-8 py-2 text-xs rounded-xl bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-800 focus:outline-none focus:ring-2 focus:ring-blue-500"
                />
                {iconSearchInput && (
                  <button
                    type="button"
                    onClick={() => setIconSearchInput("")}
                    aria-label={t("Clear")}
                    className="absolute right-2.5 top-1/2 -translate-y-1/2 text-zinc-400 hover:text-zinc-600 cursor-pointer"
                  >
                    <X className="w-3.5 h-3.5" />
                  </button>
                )}
              </div>

              {/* Folder Color Dots */}
              <div className="flex items-center gap-1.5 px-2.5 py-1.5 rounded-xl bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-800">
                <span className="text-[11px] font-medium text-zinc-500 hidden @lg:inline">
                  {t("Folder color")}:
                </span>
                <div className="flex items-center gap-1">
                  {FOLDER_SWATCHES.map((sw) => {
                    const active = selectedSwatch.id === sw.id;
                    return (
                      <button
                        key={sw.id}
                        type="button"
                        onClick={() => setSelectedSwatch(sw)}
                        title={sw.name}
                        aria-label={`${t("Folder color")}: ${sw.name}`}
                        className={`w-4 h-4 rounded-full border transition-transform cursor-pointer ${
                          active
                            ? "scale-125 ring-2 ring-blue-500 border-white dark:border-zinc-950"
                            : "border-black/15 hover:scale-110"
                        }`}
                        style={{ backgroundColor: sw.hex }}
                      />
                    );
                  })}
                </div>
              </div>
            </div>

            {/* Category Filter Pills */}
            <div className="flex items-center gap-1.5 overflow-x-auto no-scrollbar pb-0.5">
              <button
                type="button"
                onClick={() => setSelectedCategory("all")}
                className={`px-2.5 py-1 rounded-lg text-[11px] font-medium shrink-0 transition-colors cursor-pointer border ${
                  selectedCategory === "all"
                    ? "bg-blue-500/15 border-blue-400/50 text-blue-700 dark:text-blue-300"
                    : "bg-white dark:bg-zinc-900 border-zinc-200 dark:border-zinc-800 text-zinc-600 dark:text-zinc-300 hover:bg-zinc-100 dark:hover:bg-zinc-800"
                }`}
              >
                {t("All")}
              </button>
              {allOfflineCategories.map((cat) => (
                <button
                  key={cat}
                  type="button"
                  onClick={() => setSelectedCategory(cat)}
                  className={`px-2.5 py-1 rounded-lg text-[11px] font-medium shrink-0 transition-colors cursor-pointer border ${
                    selectedCategory === cat
                      ? "bg-blue-500/15 border-blue-400/50 text-blue-700 dark:text-blue-300"
                      : "bg-white dark:bg-zinc-900 border-zinc-200 dark:border-zinc-800 text-zinc-600 dark:text-zinc-300 hover:bg-zinc-100 dark:hover:bg-zinc-800"
                  }`}
                >
                  {t(cat)}
                </button>
              ))}
            </div>

            {/* Optional Online Set Chips when Online Search is Enabled */}
            {onlineEnabled && onlineSets.length > 0 && (
              <div className="flex flex-wrap items-center gap-1.5 text-[11px]">
                <span className="text-zinc-500 flex items-center gap-1">
                  <Globe className="w-3 h-3 text-emerald-500" />
                  <span>{t("Online sets")}:</span>
                </span>
                <button
                  type="button"
                  onClick={() => setSelectedOnlinePrefix("all")}
                  className={`px-2 py-0.5 rounded-md border cursor-pointer ${
                    selectedOnlinePrefix === "all"
                      ? "border-emerald-500 bg-emerald-500/15 text-emerald-700 dark:text-emerald-300 font-semibold"
                      : "border-zinc-200 dark:border-zinc-800 text-zinc-600 dark:text-zinc-400"
                  }`}
                >
                  {t("All")}
                </button>
                {onlineSets.map((s) => {
                  const isCachedOffline = offlineIconifyPrefixes.has(s.prefix);
                  return (
                    <div key={s.prefix} className="inline-flex items-center gap-0.5">
                      <button
                        type="button"
                        onClick={() => setSelectedOnlinePrefix(s.prefix)}
                        title={`${s.name} (${s.license})`}
                        className={`px-2 py-0.5 rounded-md border cursor-pointer ${
                          selectedOnlinePrefix === s.prefix
                            ? "border-emerald-500 bg-emerald-500/15 text-emerald-700 dark:text-emerald-300 font-semibold"
                            : "border-zinc-200 dark:border-zinc-800 text-zinc-600 dark:text-zinc-400"
                        }`}
                      >
                        {s.name}
                        {isCachedOffline ? " ✓" : ""}
                      </button>
                      {s.prefix !== "tabler" && s.prefix !== "lucide" && (
                        isCachedOffline ? (
                          <button
                            type="button"
                            onClick={() => void handleRemoveOfflineIconifySet(s.prefix, s.name)}
                            title={t("Remove offline copy")}
                            aria-label={`${t("Remove offline copy")}: ${s.name}`}
                            className="p-0.5 rounded text-zinc-400 hover:text-rose-500 cursor-pointer"
                          >
                            <Trash2 className="w-3 h-3" />
                          </button>
                        ) : downloadingSetPrefix === s.prefix ? (
                          <button
                            type="button"
                            onClick={() => void cancelOfflinePackDownload()}
                            title={t("Cancel")}
                            aria-label={t("Cancel")}
                            className="p-0.5 rounded text-rose-500 cursor-pointer"
                          >
                            <Loader2 className="w-3 h-3 animate-spin" />
                          </button>
                        ) : (
                          <button
                            type="button"
                            disabled={Boolean(downloadingSetPrefix)}
                            onClick={() => void handleSaveIconifySetOffline(s.prefix)}
                            title={t("Save Offline")}
                            aria-label={`${t("Save Offline")}: ${s.name}`}
                            className="p-0.5 rounded text-zinc-400 hover:text-emerald-600 dark:hover:text-emerald-400 cursor-pointer disabled:opacity-40"
                          >
                            <Download className="w-3 h-3" />
                          </button>
                        )
                      )}
                    </div>
                  );
                })}
                {isSearchingOnline && <Loader2 className="w-3.5 h-3.5 animate-spin text-emerald-500" />}
              </div>
            )}

            {onlineNotice && (
              <div className="text-[11px] text-amber-700 dark:text-amber-300 bg-amber-50 dark:bg-amber-950/30 border border-amber-200 dark:border-amber-800/50 rounded-lg px-2.5 py-1.5">
                {onlineNotice}
              </div>
            )}
          </div>

          {/* Icons Grid */}
          {offlineError ? (
            <div className="p-4 rounded-xl border border-red-300 dark:border-red-500/40 bg-red-50 dark:bg-red-500/10 text-xs text-red-700 dark:text-red-300">
              {offlineError}
            </div>
          ) : isLoadingOffline ? (
            <div className="flex-1 flex flex-col items-center justify-center gap-2 text-xs text-zinc-500">
              <Loader2 className="w-6 h-6 animate-spin text-blue-500" />
              <span>{t("Loading icons...")}</span>
            </div>
          ) : filteredIcons.length === 0 ? (
            <div className="flex-1 flex flex-col items-center justify-center text-center p-6 rounded-2xl border border-dashed border-zinc-200 dark:border-zinc-800 bg-zinc-50/50 dark:bg-zinc-900/30">
              <Layers className="w-8 h-8 text-zinc-400 mb-2" />
              <p className="text-sm font-bold text-zinc-700 dark:text-zinc-200">
                {t("No matching icons")}
              </p>
              <p className="text-xs text-zinc-500 dark:text-zinc-400 mt-1">
                {t("Try a shorter word like star, code, music, book, or camera.")}
              </p>
            </div>
          ) : (
            <div
              ref={gridScrollRef}
              data-icon-grid
              className="flex-1 min-h-0 overflow-y-auto grid gap-2.5 content-start pr-1"
              style={{ gridTemplateColumns: `repeat(auto-fill,minmax(${gridSizePx}px,1fr))` }}
            >
              {visibleIcons.map((icon) => {
                const isPreparing = preparingVectorId === icon.id;
                const isSaving = savingVectorId === icon.id;
                const isActive =
                  activeVectorId === icon.id && Boolean(selectedIconPath);

                return (
                  <div
                    key={icon.id}
                    role="button"
                    tabIndex={0}
                    title={`${icon.name} - ${icon.sourceName} (${icon.license})`}
                    onClick={() => !isPreparing && handleSelectCatalogIcon(icon)}
                    onKeyDown={(e) => {
                      if ((e.key === "Enter" || e.key === " ") && !isPreparing) {
                        e.preventDefault();
                        handleSelectCatalogIcon(icon);
                      }
                    }}
                    className={`group relative rounded-2xl p-2.5 border flex flex-col items-center gap-1.5 text-center transition-all cursor-pointer select-none outline-none focus:ring-2 focus:ring-blue-500 ${
                      isActive
                        ? "border-blue-500 bg-blue-50/70 dark:bg-blue-950/30 ring-2 ring-blue-500/20 shadow-xs"
                        : "border-zinc-200/80 dark:border-zinc-800 bg-white dark:bg-zinc-900/70 hover:border-zinc-300 dark:hover:border-zinc-700 hover:-translate-y-0.5"
                    }`}
                  >
                    {/* Live Composite 3D Folder Preview */}
                    <div
                      className="relative flex items-center justify-center"
                      style={{ width: iconBoxPx, height: iconBoxPx }}
                    >
                      {isPreparing ? (
                        <Loader2 className="w-6 h-6 animate-spin text-blue-500" />
                      ) : (
                        <>
                          <WindowsFolderIcon
                            color={selectedSwatch.hex}
                            style={{ width: iconBoxPx, height: iconBoxPx }}
                            className="drop-shadow-xs"
                          />
                          <div className="absolute inset-0 flex items-center justify-center pt-2.5 pointer-events-none">
                            <VectorGlyph
                              icon={icon}
                              color={inkHex}
                              style={{ width: glyphPx, height: glyphPx }}
                              className="opacity-95"
                            />
                          </div>
                        </>
                      )}
                    </div>

                    <div className="w-full px-0.5">
                      <div className="text-[11px] font-semibold text-zinc-800 dark:text-zinc-100 truncate">
                        {icon.name}
                      </div>
                    </div>

                    {/* Bookmark to My Icons */}
                    <button
                      type="button"
                      disabled={isSaving}
                      onClick={(e) => {
                        e.stopPropagation();
                        handleBookmarkCatalogIcon(icon);
                      }}
                      title={t("Save to My Icons")}
                      aria-label={`${t("Save to My Icons")}: ${icon.name}`}
                      className={`absolute top-2 left-2 p-1 rounded-lg transition-opacity cursor-pointer ${
                        isSaving
                          ? "opacity-100 text-indigo-500"
                          : "opacity-0 group-hover:opacity-100 focus:opacity-100 text-zinc-400 hover:text-indigo-500 hover:bg-indigo-500/10"
                      }`}
                    >
                      {isSaving ? (
                        <Loader2 className="w-3.5 h-3.5 animate-spin" />
                      ) : (
                        <BookmarkPlus className="w-3.5 h-3.5" />
                      )}
                    </button>

                    {icon.isOnline && (
                      <span
                        title={`${icon.sourceName} (${icon.license})`}
                        className="absolute top-2 right-2 w-2 h-2 rounded-full bg-emerald-500"
                      />
                    )}

                    {isActive && !icon.isOnline && (
                      <div className="absolute top-2 right-2 w-4 h-4 rounded-full bg-blue-600 text-white flex items-center justify-center shadow-xs pointer-events-none">
                        <Check className="w-2.5 h-2.5 stroke-[3]" />
                      </div>
                    )}
                  </div>
                );
              })}

              {visibleIcons.length < filteredIcons.length && (
                <div
                  ref={loadMoreRef}
                  className="col-span-full flex items-center justify-between gap-2 py-2 px-3 rounded-xl bg-zinc-50 dark:bg-zinc-900/50 border border-zinc-200 dark:border-zinc-800 text-xs text-zinc-500"
                >
                  <span>
                    {t("Showing {shown} of {total} icons", {
                      shown: visibleIcons.length,
                      total: filteredIcons.length,
                    })}
                  </span>
                  <button
                    type="button"
                    onClick={() =>
                      setVisibleCount((prev) => Math.min(filteredIcons.length, prev + 60))
                    }
                    className="px-3 py-1 rounded-lg bg-blue-600 hover:bg-blue-700 text-white font-medium cursor-pointer"
                  >
                    {t("Show more")}
                  </button>
                </div>
              )}
            </div>
          )}

          {/* Tiny License Attribution Footer */}
          <div className="shrink-0 flex flex-wrap items-center justify-between gap-2 text-[10px] text-zinc-400 px-1">
            <span>
              {t("Click any folder icon to preview, then click Paint Folder. Built-in sets: Tabler Icons (MIT) & Lucide Icons (ISC).")}
            </span>
            <span>
              {filteredIcons.length.toLocaleString()} {t("icons")}
            </span>
          </div>
        </div>
      )}

      {/* VIEW 2: STARTER PACKS, INSTALLED PACKS & ADVANCED CATALOG OPTIONS */}
      {sectionView === "packs" && (
        <div className="flex-1 min-h-0 flex flex-col gap-4 overflow-y-auto pr-1">
          {/* Ready-to-Use Icon Packs */}
          <section className="rounded-2xl bg-white dark:bg-zinc-900/70 border border-zinc-200 dark:border-zinc-800 p-4 space-y-3 text-xs shrink-0">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div>
                <h2 className="text-base font-bold text-zinc-900 dark:text-zinc-100">
                  {t("Ready-to-Use Icon Packs")}
                </h2>
                <p className="text-xs text-zinc-500 dark:text-zinc-400">
                  {t("Add whole sets of icons to My Icons with one click. Works 100% offline.")}
                </p>
              </div>
            </div>

            <div className="grid grid-cols-[repeat(auto-fill,minmax(210px,1fr))] gap-3">
              {builtinPacks.map((pack) => (
                <div
                  key={pack.id}
                  className="rounded-2xl p-3 border border-zinc-200 dark:border-zinc-800 bg-zinc-50/70 dark:bg-zinc-950/60 flex flex-col gap-2.5"
                >
                  <img
                    src={pack.preview_data_url}
                    alt={pack.name}
                    className="w-full h-24 rounded-xl object-contain bg-zinc-900/90 border border-zinc-200 dark:border-zinc-800"
                  />
                  <div className="flex-1 min-w-0 space-y-1">
                    <div className="flex items-center justify-between gap-2">
                      <span className="font-bold text-zinc-900 dark:text-zinc-100 truncate">
                        {pack.name}
                      </span>
                      <span className="text-[10px] px-1.5 py-0.5 rounded-full bg-zinc-200/70 dark:bg-zinc-800 text-zinc-600 dark:text-zinc-300 shrink-0">
                        {pack.icon_count} {t("icons")}
                      </span>
                    </div>
                    <p className="text-[11px] text-zinc-500 dark:text-zinc-400 line-clamp-2">
                      {pack.description}
                    </p>
                  </div>
                  <button
                    type="button"
                    disabled={busyPackId === pack.id}
                    onClick={() => handleInstallBuiltin(pack)}
                    className="w-full py-2 px-3 rounded-xl bg-indigo-500 hover:bg-indigo-600 disabled:opacity-50 text-white font-semibold flex items-center justify-center gap-1.5 cursor-pointer"
                  >
                    {busyPackId === pack.id ? (
                      <Loader2 className="w-3.5 h-3.5 animate-spin" />
                    ) : (
                      <Download className="w-3.5 h-3.5" />
                    )}
                    <span>
                      {pack.update_available
                        ? t("Update to v{version}", { version: pack.version })
                        : pack.installed_version
                          ? t("Added (Re-sync)")
                          : t("Add Pack")}
                    </span>
                  </button>
                </div>
              ))}
            </div>
          </section>

          {/* Installed Packs Manager */}
          {installedPacks.length > 0 && (
            <section className="rounded-2xl bg-white dark:bg-zinc-900/70 border border-zinc-200 dark:border-zinc-800 p-4 space-y-2.5 text-xs shrink-0">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2 font-bold text-zinc-800 dark:text-zinc-100">
                  <Package className="w-4 h-4 text-blue-500" />
                  <span>
                    {t("My Installed Packs")} ({installedPacks.length})
                  </span>
                </div>
                <span className="text-[11px] text-zinc-500">
                  {t("Removing a pack never breaks folders already using its icons.")}
                </span>
              </div>

              <div className="space-y-2">
                {installedPacks.map((pack) => (
                  <div
                    key={pack.pack_id}
                    className="p-2.5 rounded-xl border border-zinc-200 dark:border-zinc-800 bg-zinc-50/70 dark:bg-zinc-950/60 flex flex-wrap items-center justify-between gap-2"
                  >
                    <div className="flex items-center gap-2.5 min-w-0">
                      {pack.preview_data_url ? (
                        <img
                          src={pack.preview_data_url}
                          alt={pack.name}
                          className="w-10 h-10 rounded-lg object-contain bg-zinc-900/80 border border-zinc-200 dark:border-zinc-800 shrink-0"
                        />
                      ) : (
                        <div className="w-10 h-10 rounded-lg bg-zinc-200 dark:bg-zinc-800 flex items-center justify-center shrink-0">
                          <Package className="w-4 h-4 text-zinc-400" />
                        </div>
                      )}
                      <div className="min-w-0">
                        <div className="flex items-center gap-1.5 font-semibold text-zinc-900 dark:text-zinc-100">
                          <span className="truncate">{pack.name}</span>
                          <span className="text-[10px] px-1.5 py-0.5 rounded bg-zinc-200 dark:bg-zinc-800">
                            v{pack.version}
                          </span>
                        </div>
                        <div className="text-[11px] text-zinc-500 truncate">
                          {pack.author_name} | {pack.installed_icon_count} {t("icons")}
                          {pack.user_customized_count > 0
                            ? ` (${pack.user_customized_count} customized)`
                            : ""}
                        </div>
                      </div>
                    </div>

                    <div className="flex items-center gap-1.5 shrink-0">
                      <button
                        type="button"
                        disabled={busyPackId === pack.pack_id}
                        onClick={() => handleTogglePackState(pack, !pack.enabled, pack.hidden)}
                        className={`px-2 py-1 rounded-lg text-[11px] font-medium cursor-pointer ${
                          pack.enabled
                            ? "bg-emerald-500/15 text-emerald-700 dark:text-emerald-300"
                            : "bg-zinc-200 dark:bg-zinc-800 text-zinc-600 dark:text-zinc-400"
                        }`}
                      >
                        {pack.enabled ? t("Enabled") : t("Disabled")}
                      </button>
                      <button
                        type="button"
                        disabled={busyPackId === pack.pack_id}
                        onClick={() => handleTogglePackState(pack, pack.enabled, !pack.hidden)}
                        title={pack.hidden ? "Hidden from My Icons" : "Visible in My Icons"}
                        className="p-1.5 rounded-lg border border-zinc-200 dark:border-zinc-700 text-zinc-500 hover:text-zinc-800 dark:hover:text-zinc-200 cursor-pointer"
                      >
                        {pack.hidden ? <EyeOff className="w-3.5 h-3.5" /> : <Eye className="w-3.5 h-3.5" />}
                      </button>
                      <button
                        type="button"
                        disabled={busyPackId === pack.pack_id}
                        onClick={() => {
                          setKeepCustomizedOnUninstall(true);
                          setUninstallTarget(pack);
                        }}
                        className="px-2 py-1 rounded-lg border border-red-300 dark:border-red-500/30 text-red-600 dark:text-red-400 hover:bg-red-50 dark:hover:bg-red-500/10 text-[11px] cursor-pointer"
                      >
                        {t("Remove...")}
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            </section>
          )}

          {/* Collapsible Custom Catalogs, Sources & Advanced Options */}
          <section className="rounded-2xl bg-white dark:bg-zinc-900/70 border border-zinc-200 dark:border-zinc-800 p-3.5 space-y-3 text-xs shrink-0">
            <button
              type="button"
              onClick={() => setShowAdvanced((v) => !v)}
              className="w-full flex items-center justify-between gap-2 text-left font-semibold text-zinc-700 dark:text-zinc-200 cursor-pointer"
            >
              <span className="flex items-center gap-2">
                <Sliders className="w-4 h-4 text-zinc-500" />
                <span>{t("Custom Catalogs, Sources & Advanced Options")}</span>
              </span>
              <ChevronDown
                className={`w-4 h-4 text-zinc-500 transition-transform ${
                  showAdvanced ? "rotate-180" : ""
                }`}
              />
            </button>

            {showAdvanced && (
              <div className="space-y-4 pt-2 border-t border-zinc-200 dark:border-zinc-800">
                <div className="grid grid-cols-1 @3xl:grid-cols-2 gap-3">
                  {/* Workspace & Offline Policy Settings */}
                  <div className="rounded-xl bg-zinc-50/70 dark:bg-zinc-950/60 border border-zinc-200 dark:border-zinc-800 p-3.5 space-y-2.5 text-xs">
                    <div className="flex items-center gap-2 font-semibold text-zinc-800 dark:text-zinc-100">
                      <Sliders className="w-4 h-4 text-indigo-500" />
                      <span>{t("Workspace & Offline Controls")}</span>
                    </div>

                    {settings && (
                      <div className="space-y-2">
                        <div className="flex items-center justify-between gap-2">
                          <span>{t("Startup tab")}</span>
                          <select
                            value={settings.default_workspace}
                            onChange={(e) =>
                              updateSettings({ ...settings, default_workspace: e.target.value })
                            }
                            aria-label={t("Default workspace")}
                            className="px-2 py-1 rounded bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-700 text-xs"
                          >
                            <option value="presets">{t("Colors")}</option>
                            <option value="designer">{t("Create")}</option>
                            <option value="my_library">{t("My Icons")}</option>
                            <option value="catalog">{t("Icons & Packs")}</option>
                          </select>
                        </div>

                        <label className="flex items-center justify-between gap-2 cursor-pointer">
                          <span className="flex items-center gap-1.5">
                            <Globe className="w-3.5 h-3.5 text-zinc-400" />
                            {t("Disable online galleries and community icon providers")}
                          </span>
                          <input
                            type="checkbox"
                            checked={settings.disable_all_online_providers}
                            onChange={(e) =>
                              updateSettings({
                                ...settings,
                                disable_all_online_providers: e.target.checked,
                              })
                            }
                            className="accent-indigo-500"
                          />
                        </label>

                        <label className="flex items-center justify-between gap-2 cursor-pointer">
                          <span>{t("Hide built-in collections in Catalog")}</span>
                          <input
                            type="checkbox"
                            checked={settings.hide_builtin_collections}
                            onChange={(e) =>
                              updateSettings({
                                ...settings,
                                hide_builtin_collections: e.target.checked,
                              })
                            }
                            className="accent-indigo-500"
                          />
                        </label>

                        <label className="flex items-center justify-between gap-2 cursor-pointer">
                          <span>{t("Hide online provider collections")}</span>
                          <input
                            type="checkbox"
                            checked={settings.hide_online_collections}
                            onChange={(e) =>
                              updateSettings({
                                ...settings,
                                hide_online_collections: e.target.checked,
                              })
                            }
                            className="accent-indigo-500"
                          />
                        </label>
                      </div>
                    )}

                    {confirmClearCache ? (
                      <div className="pt-2 border-t border-zinc-200 dark:border-zinc-800 flex flex-wrap items-center gap-2 text-xs">
                        <span className="text-amber-800 dark:text-amber-300 flex-1">
                          {t("Clear disposable cache files now? Saved library icons will stay untouched.")}
                        </span>
                        <button
                          type="button"
                          onClick={() => setConfirmClearCache(false)}
                          className="px-2.5 py-1 rounded-lg border border-zinc-200 dark:border-zinc-700 hover:bg-zinc-100 dark:hover:bg-zinc-800 cursor-pointer"
                        >
                          {t("Cancel")}
                        </button>
                        <button
                          type="button"
                          disabled={isClearingCache}
                          onClick={() => void handleClearDisposableCache()}
                          className="px-2.5 py-1 rounded-lg bg-amber-600 hover:bg-amber-700 text-white font-semibold cursor-pointer disabled:opacity-50"
                        >
                          {t("Confirm Clear")}
                        </button>
                      </div>
                    ) : (
                      <div className="pt-2 border-t border-zinc-200 dark:border-zinc-800 flex items-center justify-between gap-2">
                        <div className="text-[11px] text-zinc-500 dark:text-zinc-400">
                          {t("Purges temporary caches only. Saved icons remain untouched.")}
                        </div>
                        <button
                          type="button"
                          disabled={isClearingCache}
                          onClick={() => {
                            if (confirmBeforeDestructive) {
                              setConfirmClearCache(true);
                            } else {
                              void handleClearDisposableCache();
                            }
                          }}
                          className="shrink-0 px-2.5 py-1.5 rounded-lg border border-zinc-200 dark:border-zinc-700 hover:bg-zinc-100 dark:hover:bg-zinc-800 flex items-center gap-1.5 cursor-pointer"
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                          {isClearingCache ? t("Clearing...") : t("Clear Cache")}
                        </button>
                      </div>
                    )}
                  </div>

                  {/* Registered Core Providers & Licensing */}
                  <div className="rounded-xl bg-zinc-50/70 dark:bg-zinc-950/60 border border-zinc-200 dark:border-zinc-800 p-3.5 space-y-2.5 text-xs">
                    <div className="flex items-center justify-between">
                      <div className="flex items-center gap-2 font-semibold text-zinc-800 dark:text-zinc-100">
                        <Database className="w-4 h-4 text-emerald-500" />
                        <span>{t("Icon Providers & Licensing")}</span>
                      </div>
                      <button
                        type="button"
                        onClick={loadAll}
                        aria-label={t("Refresh providers")}
                        className="p-1 rounded hover:bg-zinc-100 dark:hover:bg-zinc-800 text-zinc-500 cursor-pointer"
                      >
                        <RefreshCw className="w-3.5 h-3.5" />
                      </button>
                    </div>

                    <div className="space-y-2 max-h-40 overflow-y-auto pr-1">
                      {coreProviders.map((p) => (
                        <div
                          key={p.id}
                          className="flex items-start justify-between gap-2 p-2 rounded-lg bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-800"
                        >
                          <div className="min-w-0">
                            <div className="flex items-center gap-1.5 font-medium text-zinc-800 dark:text-zinc-100">
                              {p.is_verified ? (
                                <ShieldCheck className="w-3.5 h-3.5 text-emerald-500 shrink-0" />
                              ) : (
                                <ShieldAlert className="w-3.5 h-3.5 text-amber-500 shrink-0" />
                              )}
                              <span className="truncate">{p.name}</span>
                              <span className="text-[10px] px-1.5 py-0.5 rounded bg-zinc-200/70 dark:bg-zinc-800 text-zinc-600 dark:text-zinc-300">
                                {p.license_name}
                              </span>
                            </div>
                            {p.attribution_text && (
                              <div className="text-[11px] text-zinc-500 dark:text-zinc-400 mt-0.5">
                                {p.attribution_text}
                              </div>
                            )}
                          </div>

                          <div className="flex items-center gap-1.5 shrink-0">
                            <button
                              type="button"
                              disabled={!p.is_verified}
                              onClick={() => handleToggleProvider(p, !p.enabled, p.hidden)}
                              className={`px-2 py-1 rounded text-[11px] font-medium cursor-pointer ${
                                !p.is_verified
                                  ? "bg-zinc-200 dark:bg-zinc-800 text-zinc-400 cursor-not-allowed"
                                  : p.enabled
                                    ? "bg-emerald-500/15 text-emerald-700 dark:text-emerald-300"
                                    : "bg-zinc-200 dark:bg-zinc-800 text-zinc-600 dark:text-zinc-400"
                              }`}
                            >
                              {p.is_verified ? (p.enabled ? t("Enabled") : t("Disabled")) : t("Blocked")}
                            </button>
                            {p.is_verified && (
                              <button
                                type="button"
                                onClick={() => handleToggleProvider(p, p.enabled, !p.hidden)}
                                title={p.hidden ? t("Hidden from catalog") : t("Visible in catalog")}
                                className="p-1 rounded border border-zinc-200 dark:border-zinc-700 text-zinc-500 hover:text-zinc-800 dark:hover:text-zinc-200 cursor-pointer"
                              >
                                {p.hidden ? (
                                  <EyeOff className="w-3.5 h-3.5" />
                                ) : (
                                  <Eye className="w-3.5 h-3.5" />
                                )}
                              </button>
                            )}
                          </div>
                        </div>
                      ))}
                    </div>
                  </div>
                </div>

                {/* Community Catalog Index */}
                <div className="rounded-xl bg-zinc-50/70 dark:bg-zinc-950/60 border border-zinc-200 dark:border-zinc-800 p-3.5 space-y-2.5 text-xs">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="flex items-center gap-2 font-semibold text-zinc-800 dark:text-zinc-100">
                      <Globe className="w-4 h-4 text-sky-500" />
                      <span>{t("Community Catalog Index")}</span>
                    </div>
                    {communityCatalog?.from_cache && (
                      <span className="text-[10px] px-2 py-0.5 rounded bg-amber-100 dark:bg-amber-950 text-amber-700 dark:text-amber-300">
                        {t("Cached Copy (Offline)")}
                      </span>
                    )}
                  </div>

                  <div className="flex flex-wrap items-center gap-2">
                    <input
                      type="text"
                      value={communityUrlInput}
                      onChange={(e) => setCommunityUrlInput(e.target.value)}
                      placeholder={t("Optional static community index https://... URL or local .json path")}
                      aria-label={t("Community catalog index URL or path")}
                      className="flex-1 min-w-[220px] px-2.5 py-1.5 rounded-lg bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-700 text-xs"
                    />
                    <button
                      type="button"
                      onClick={handleSaveCommunityUrl}
                      disabled={isLoadingCommunity}
                      className="px-2.5 py-1.5 rounded-lg bg-indigo-500 hover:bg-indigo-600 text-white font-medium cursor-pointer disabled:opacity-50"
                    >
                      {t("Load Index")}
                    </button>
                    <button
                      type="button"
                      onClick={handleBrowseLocalCommunityIndex}
                      className="px-2.5 py-1.5 rounded-lg border border-zinc-200 dark:border-zinc-700 bg-white dark:bg-zinc-900 hover:bg-zinc-100 dark:hover:bg-zinc-800 flex items-center gap-1 cursor-pointer"
                    >
                      <FileJson className="w-3.5 h-3.5" />
                      {t("Browse JSON...")}
                    </button>
                  </div>

                  {communityCatalog && (
                    <div className="space-y-2">
                      <div className="p-2 rounded-lg bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-800 text-[11px] text-zinc-500">
                        {communityCatalog.trust_notice}
                      </div>
                      {communityCatalog.packs.length > 0 && (
                        <div className="flex flex-wrap gap-2">
                          <input
                            type="text"
                            value={communitySearch}
                            onChange={(e) => setCommunitySearch(e.target.value)}
                            placeholder={t("Filter community packs...")}
                            className="flex-1 min-w-[160px] px-2.5 py-1 rounded bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-700 text-xs"
                          />
                          <input
                            type="text"
                            value={communityTag}
                            onChange={(e) => setCommunityTag(e.target.value)}
                            placeholder={t("Tag filter...")}
                            className="w-36 px-2.5 py-1 rounded bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-700 text-xs"
                          />
                        </div>
                      )}
                      {communityCatalog.warnings.map((w, i) => (
                        <div key={i} className="text-[11px] text-amber-600 dark:text-amber-400">
                          {w}
                        </div>
                      ))}
                      {communityCatalog.packs.length > 0 && (
                        <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
                          {communityCatalog.packs.map((cp) => (
                            <div
                              key={cp.id}
                              className="p-2.5 rounded-xl border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900 flex items-start justify-between gap-2.5"
                            >
                              <div className="min-w-0 space-y-0.5">
                                <div className="flex items-center gap-1.5 font-semibold text-zinc-900 dark:text-zinc-100">
                                  <span className="truncate">{cp.name}</span>
                                  <span className="text-[10px] px-1.5 py-0.5 rounded bg-zinc-200 dark:bg-zinc-800">
                                    v{cp.version}
                                  </span>
                                  {cp.update_available && (
                                    <span className="text-[10px] px-1.5 py-0.5 rounded bg-blue-500/15 text-blue-600 dark:text-blue-300">
                                      {t("Update")}
                                    </span>
                                  )}
                                </div>
                                <div className="text-[11px] text-zinc-500 line-clamp-2">{cp.description}</div>
                                <div className="text-[10px] text-zinc-500 truncate" title={cp.sha256}>
                                  {cp.author_name} | {cp.license_id} | SHA-256: {cp.sha256.slice(0, 12)}...
                                </div>
                              </div>
                              <button
                                type="button"
                                disabled={busyPackId === cp.id || settings?.disable_all_online_providers}
                                onClick={() => handleInstallCommunityPack(cp)}
                                className="px-2.5 py-1.5 rounded-lg bg-sky-600 hover:bg-sky-700 disabled:opacity-40 text-white text-[11px] font-medium shrink-0 cursor-pointer"
                              >
                                {cp.update_available
                                  ? t("Update")
                                  : cp.installed_version
                                    ? t("Re-install")
                                    : t("Install")}
                              </button>
                            </div>
                          ))}
                        </div>
                      )}
                    </div>
                  )}
                </div>

                {/* Individual Presets Browser */}
                <div className="space-y-2.5">
                  <div className="flex flex-wrap items-center gap-2">
                    <div className="relative flex-1 min-w-[200px]">
                      <Search className="w-3.5 h-3.5 text-zinc-400 absolute left-3 top-1/2 -translate-y-1/2" />
                      <input
                        type="text"
                        value={search}
                        onChange={(e) => setSearch(e.target.value)}
                        placeholder={t("Search individual built-in presets...")}
                        aria-label={t("Search catalog icons")}
                        className="w-full pl-8 pr-3 py-1.5 text-xs rounded-lg bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-700"
                      />
                    </div>
                    {collections.length > 0 && (
                      <select
                        value={targetCollectionId}
                        onChange={(e) => setTargetCollectionId(e.target.value)}
                        aria-label={t("Destination collection when saving")}
                        className="px-2.5 py-1.5 text-xs rounded-lg bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-700"
                      >
                        <option value="">{t("Save preset into: All Icons")}</option>
                        {collections.map((c) => (
                          <option key={c.id} value={c.id}>
                            {t("Save preset into: {name}", { name: c.name })}
                          </option>
                        ))}
                      </select>
                    )}
                  </div>

                  {isLoadingPacks ? (
                    <div className="grid grid-cols-[repeat(auto-fill,minmax(120px,1fr))] gap-2.5">
                      {Array.from({ length: 5 }).map((_, i) => (
                        <div
                          key={i}
                          className="h-24 rounded-xl bg-zinc-200/60 dark:bg-zinc-800/50 animate-pulse"
                        />
                      ))}
                    </div>
                  ) : !catalog || catalog.items.length === 0 ? (
                    <div className="p-4 rounded-xl border border-dashed border-zinc-200 dark:border-zinc-800 text-center text-xs text-zinc-500">
                      {t("No preset items are visible with the current filters.")}
                    </div>
                  ) : (
                    <div className="grid grid-cols-[repeat(auto-fill,minmax(120px,1fr))] gap-2.5">
                      {catalog.items.map((item) => (
                        <div
                          key={`${item.provider_id}-${item.id}`}
                          className="rounded-xl p-2.5 border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900/70 flex flex-col items-center gap-2 text-center"
                        >
                          {item.preview_data_url ? (
                            <img
                              src={item.preview_data_url}
                              alt={item.name}
                              className="w-10 h-10 object-contain"
                            />
                          ) : (
                            <div className="w-10 h-10 rounded bg-zinc-100 dark:bg-zinc-800" />
                          )}
                          <div className="w-full min-w-0">
                            <div className="text-xs font-medium text-zinc-800 dark:text-zinc-100 truncate">
                              {item.name}
                            </div>
                            <div className="text-[10px] text-zinc-500 truncate">
                              {item.license_name}
                            </div>
                          </div>
                          <button
                            type="button"
                            disabled={savingItemId === item.id}
                            onClick={() => handleSaveCatalogItem(item)}
                            className="w-full py-1 px-2 rounded-lg bg-indigo-500/15 hover:bg-indigo-500 hover:text-white text-indigo-700 dark:text-indigo-300 text-[11px] font-medium flex items-center justify-center gap-1 transition-colors cursor-pointer"
                          >
                            <BookmarkPlus className="w-3 h-3" />
                            {savingItemId === item.id ? t("Saving...") : t("Save to My Icons")}
                          </button>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              </div>
            )}
          </section>
        </div>
      )}

      {/* Safe Pack Uninstall Confirmation Modal */}
      <Modal
        isOpen={Boolean(uninstallTarget)}
        onClose={() => setUninstallTarget(null)}
        canClose={!uninstallTarget || busyPackId !== uninstallTarget.pack_id}
        labelledBy="uninstall-pack-modal-title"
        maxWidthClass="max-w-md"
        panelClassName="p-4 space-y-3 text-xs"
      >
        {uninstallTarget && (
          <>
            <h3 id="uninstall-pack-modal-title" className="text-sm font-semibold text-zinc-900 dark:text-zinc-100">
              {t('Remove "{name}"?', { name: uninstallTarget.name })}
            </h3>
            <p className="text-zinc-600 dark:text-zinc-400 leading-relaxed">
              {t("Removing the pack clears its listing while keeping icon files on disk so folders already customized never break.")}
            </p>
            <label className="flex items-start gap-2 p-2.5 rounded-lg bg-zinc-50 dark:bg-zinc-950 border border-zinc-200 dark:border-zinc-800 cursor-pointer">
              <input
                type="checkbox"
                checked={keepCustomizedOnUninstall}
                onChange={(e) => setKeepCustomizedOnUninstall(e.target.checked)}
                className="mt-0.5 accent-indigo-500"
              />
              <span>
                {t("Keep favorited, menu-pinned, and customized icons ({count}) inside My Icons", {
                  count: uninstallTarget.user_customized_count,
                })}
              </span>
            </label>
            <div className="flex justify-end gap-2 pt-1">
              <button
                type="button"
                disabled={busyPackId === uninstallTarget.pack_id}
                onClick={() => setUninstallTarget(null)}
                className="px-3 py-1.5 rounded-lg border border-zinc-200 dark:border-zinc-700 cursor-pointer"
              >
                {t("Cancel")}
              </button>
              <button
                type="button"
                disabled={busyPackId === uninstallTarget.pack_id}
                onClick={handleConfirmUninstallPack}
                className="px-3 py-1.5 rounded-lg bg-red-600 hover:bg-red-700 text-white font-semibold cursor-pointer"
              >
                {t("Remove Pack")}
              </button>
            </div>
          </>
        )}
      </Modal>
    </div>
  );
}
