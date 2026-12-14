import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  BookmarkPlus,
  Check,
  Database,
  Download,
  ExternalLink,
  FolderOpen,
  Globe,
  Layers,
  Loader2,
  RotateCcw,
  Search,
  Sparkles,
  WifiOff,
  X,
} from "lucide-react";
import {
  cancelOfflinePackDownload,
  clearIconCache,
  downloadGalleryCollectionOffline,
  fetchCollections,
  fetchIcons,
  librarySaveGalleryIcon,
  listOfflineDownloadedCollections,
  openOfflinePackFolder,
  selectOfflinePackRootDialog,
} from "../lib/invoke";
import { useLanguage } from "../lib/i18n";
import { CachedIconImage, clearMemoryIconCache } from "./CachedIconImage";
import { Modal } from "./Modal";
import type {
  CollectionAuthor,
  CollectionItem,
  IconItem,
  OfflineDownloadedCollection,
  OfflinePackProgressPayload,
} from "../lib/types";
import type { StatusMessage } from "../hooks/useFolderIcon";

interface FolderGalleryViewProps {
  selectedRemoteUrl?: string | null;
  tileSizePx?: number;
  onSelectRemoteIcon: (assetUrl: string, name: string) => void;
  onSavedToLibrary: (iconPath: string, previewUrl: string) => void;
  onOfflineCollectionsChanged?: () => void;
  onShowStatus: (msg: StatusMessage) => void;
  onSwitchToOffline: () => void;
  confirmBeforeDestructive?: boolean;
}

const PAGE_SIZE = 100;
const VISIBLE_CONTRIBUTORS_LIMIT = 5;

function isSafeExternalUrl(url?: string | null): url is string {
  if (!url) return false;
  return url.startsWith("https://") || url.startsWith("http://");
}

async function openExternalLink(url: string): Promise<void> {
  if (!isSafeExternalUrl(url)) return;
  try {
    await openUrl(url);
  } catch {
    window.open(url, "_blank", "noopener,noreferrer");
  }
}

export const FolderGalleryView: React.FC<FolderGalleryViewProps> = ({
  selectedRemoteUrl = null,
  tileSizePx = 98,
  onSelectRemoteIcon,
  onSavedToLibrary,
  onOfflineCollectionsChanged,
  onShowStatus,
  onSwitchToOffline,
  confirmBeforeDestructive = true,
}) => {
  const { t } = useLanguage();
  const [collections, setCollections] = useState<CollectionItem[]>([]);
  const [selectedCollectionId, setSelectedCollectionId] = useState<string>("all");
  const [searchQuery, setSearchQuery] = useState("");
  const [debouncedQuery, setDebouncedQuery] = useState("");
  const [items, setItems] = useState<IconItem[]>([]);
  const [isLoading, setIsLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [inlineError, setInlineError] = useState<string | null>(null);
  const [isSearchingRemote, setIsSearchingRemote] = useState(false);
  const [isLoadingMore, setIsLoadingMore] = useState(false);
  const [isRefreshingCache, setIsRefreshingCache] = useState(false);
  const [showClearConfirm, setShowClearConfirm] = useState(false);
  const [savingIconId, setSavingIconId] = useState<string | null>(null);
  const [offlineCollections, setOfflineCollections] = useState<OfflineDownloadedCollection[]>([]);
  const [downloadingCollectionId, setDownloadingCollectionId] = useState<string | null>(null);
  const [downloadProgress, setDownloadProgress] = useState<OfflinePackProgressPayload | null>(null);
  const [offset, setOffset] = useState(0);
  const [totalCount, setTotalCount] = useState(0);
  const [expandedCreditIds, setExpandedCreditIds] = useState<Record<string, boolean>>({});

  const requestIdRef = useRef<number>(0);
  const initialLoadedRef = useRef<boolean>(false);
  const containerRef = useRef<HTMLDivElement | null>(null);
  const sentinelRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    const handler = setTimeout(() => {
      setDebouncedQuery(searchQuery.trim());
    }, 200);
    return () => clearTimeout(handler);
  }, [searchQuery]);

  const loadInitialCatalog = useCallback(() => {
    const reqId = ++requestIdRef.current;
    setIsLoading(true);
    setLoadError(null);
    setInlineError(null);
    Promise.all([fetchCollections(), fetchIcons(0, PAGE_SIZE)])
      .then(([colRes, iconRes]) => {
        if (reqId !== requestIdRef.current) return;
        initialLoadedRef.current = true;
        setCollections(colRes.collections);
        setItems(iconRes.items);
        setTotalCount(iconRes.total);
        setOffset(0);
      })
      .catch((err: unknown) => {
        if (reqId !== requestIdRef.current) return;
        setLoadError(
          typeof err === "string"
            ? err
            : "Could not reach the online icon gallery right now."
        );
      })
      .finally(() => {
        if (reqId === requestIdRef.current) {
          setIsLoading(false);
        }
      });
  }, []);

  const refreshOfflineList = useCallback(() => {
    listOfflineDownloadedCollections()
      .then(setOfflineCollections)
      .catch(() => {});
  }, []);

  useEffect(() => {
    loadInitialCatalog();
    refreshOfflineList();
  }, [loadInitialCatalog, refreshOfflineList]);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    listen<OfflinePackProgressPayload>("offline-pack-progress", (ev) => {
      if (active) setDownloadProgress(ev.payload);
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

  useEffect(() => {
    if (!initialLoadedRef.current) return;
    const reqId = ++requestIdRef.current;
    const colArg = selectedCollectionId === "all" ? undefined : selectedCollectionId;
    const queryArg = debouncedQuery || undefined;

    setIsSearchingRemote(true);
    setInlineError(null);
    setOffset(0);

    fetchIcons(0, PAGE_SIZE, queryArg, colArg)
      .then((res) => {
        if (reqId !== requestIdRef.current) return;
        if (res.collections && res.collections.length > 0) {
          setCollections(res.collections);
        }
        setItems(res.items);
        setTotalCount(res.total);
      })
      .catch((err: unknown) => {
        if (reqId === requestIdRef.current) {
          setInlineError(typeof err === "string" ? err : t("Search request failed."));
        }
      })
      .finally(() => {
        if (reqId === requestIdRef.current) {
          setIsSearchingRemote(false);
        }
      });
  }, [debouncedQuery, selectedCollectionId, t]);

  const handleClearSearch = () => {
    setSearchQuery("");
    setDebouncedQuery("");
  };

  const handleLoadMore = useCallback(async () => {
    if (isLoading || isLoadingMore || isSearchingRemote || items.length >= totalCount || items.length === 0) {
      return;
    }
    const reqId = requestIdRef.current;
    const nextOffset = offset + PAGE_SIZE;
    const colArg = selectedCollectionId === "all" ? undefined : selectedCollectionId;
    setIsLoadingMore(true);
    setInlineError(null);

    try {
      const res = await fetchIcons(nextOffset, PAGE_SIZE, debouncedQuery || undefined, colArg);
      if (reqId !== requestIdRef.current) return;
      setItems((prev) => {
        const existingIds = new Set(prev.map((i) => i.id));
        const newItems = res.items.filter((i) => !existingIds.has(i.id));
        return [...prev, ...newItems];
      });
      setOffset(nextOffset);
      if (res.total !== undefined) {
        setTotalCount(res.total);
      }
    } catch (err: unknown) {
      if (reqId === requestIdRef.current) {
        setInlineError(
          typeof err === "string" ? err : t("Failed loading more gallery icons.")
        );
      }
    } finally {
      if (reqId === requestIdRef.current) {
        setIsLoadingMore(false);
      }
    }
  }, [isLoading, isLoadingMore, isSearchingRemote, items.length, totalCount, offset, debouncedQuery, selectedCollectionId, t]);

  useEffect(() => {
    const sentinel = sentinelRef.current;
    if (!sentinel) return;

    const observer = new IntersectionObserver(
      (entries) => {
        if (entries[0]?.isIntersecting) {
          void handleLoadMore();
        }
      },
      {
        root: containerRef.current,
        rootMargin: "350px",
        threshold: 0.1,
      }
    );
    observer.observe(sentinel);
    return () => observer.disconnect();
  }, [handleLoadMore]);

  const handleContainerScroll = (e: React.UIEvent<HTMLDivElement>) => {
    const target = e.currentTarget;
    if (isLoading || isLoadingMore || isSearchingRemote || items.length >= totalCount || items.length === 0) {
      return;
    }
    if (target.scrollHeight - target.scrollTop - target.clientHeight < 300) {
      void handleLoadMore();
    }
  };

  const handleRefreshCache = async () => {
    const reqId = ++requestIdRef.current;
    setIsRefreshingCache(true);
    setInlineError(null);
    setIsLoading(true);
    try {
      await Promise.all([clearIconCache(), clearMemoryIconCache()]);
      const colArg = selectedCollectionId === "all" ? undefined : selectedCollectionId;
      const [colRes, iconRes] = await Promise.all([
        fetchCollections(),
        fetchIcons(0, PAGE_SIZE, debouncedQuery || undefined, colArg),
      ]);
      if (reqId !== requestIdRef.current) return;
      initialLoadedRef.current = true;
      setCollections(colRes.collections);
      setItems(iconRes.items);
      setTotalCount(iconRes.total);
      setOffset(0);
      setLoadError(null);
    } catch (err: unknown) {
      if (reqId === requestIdRef.current) {
        onShowStatus({
          text: typeof err === "string" ? err : "Failed refreshing gallery cache.",
          type: "error",
        });
      }
    } finally {
      if (reqId === requestIdRef.current) {
        setIsLoading(false);
        setIsRefreshingCache(false);
      }
    }
  };

  const handleSaveToMyIcons = async (
    item: IconItem,
    assetUrl: string,
    previewUrl: string,
    fallbackAuthor?: string,
    fallbackSource?: string
  ) => {
    setSavingIconId(item.id);
    const authorName = item.author?.name || fallbackAuthor;
    const sourceName = item.source_name || fallbackSource;
    const attribution = authorName
      ? sourceName
        ? `By ${authorName} (${sourceName})`
        : `By ${authorName}`
      : sourceName || "Community Gallery";

    try {
      const outcome = await librarySaveGalleryIcon(assetUrl, item.name, attribution, null);
      onSavedToLibrary(outcome.icon.file_path, outcome.icon.preview_data_url || previewUrl);
      onShowStatus({
        text: `Saved "${outcome.icon.display_name}" to My Icons.`,
        type: "success",
      });
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : "Could not save icon to My Icons.",
        type: "error",
      });
    } finally {
      setSavingIconId(null);
    }
  };

  const groupedCollections = useMemo(() => {
    const map = new Map<string, IconItem[]>();
    for (const item of items) {
      const collId = item.collectionId;
      if (!map.has(collId)) map.set(collId, []);
      map.get(collId)!.push(item);
    }

    const collMetaMap = new Map<string, CollectionItem>();
    for (const c of collections) {
      collMetaMap.set(c.id, c);
    }

    const result: {
      id: string;
      title: string;
      author?: CollectionAuthor;
      contributors: CollectionAuthor[];
      sourceName?: string;
      sourceUrl?: string;
      licenseNote?: string;
      totalInCollection?: number;
      items: IconItem[];
    }[] = [];

    for (const [collId, groupItems] of map.entries()) {
      const meta = collMetaMap.get(collId);
      const contributors =
        meta?.contributors && meta.contributors.length > 0
          ? meta.contributors
          : meta?.author
            ? [meta.author]
            : [];
      result.push({
        id: collId,
        title: meta?.title || groupItems[0]?.library || collId,
        author: meta?.author,
        contributors,
        sourceName: meta?.source_name || groupItems[0]?.source_name,
        sourceUrl: meta?.source_url,
        licenseNote: meta?.license_note || groupItems[0]?.license_note,
        totalInCollection: meta?.icon_count,
        items: groupItems,
      });
    }
    return result;
  }, [items, collections]);

  const toggleExpandCredits = (collectionId: string) => {
    setExpandedCreditIds((prev) => ({
      ...prev,
      [collectionId]: !prev[collectionId],
    }));
  };

  const offlineMap = useMemo(() => {
    const map = new Map<string, OfflineDownloadedCollection>();
    for (const c of offlineCollections) {
      map.set(c.collection_id, c);
    }
    return map;
  }, [offlineCollections]);

  const handleDownloadCollectionOffline = async (
    collectionId: string,
    title: string,
    pickCustomFolder = false
  ) => {
    let destRoot: string | null = null;
    if (pickCustomFolder) {
      destRoot = await selectOfflinePackRootDialog();
      if (!destRoot) return;
    }
    setDownloadingCollectionId(collectionId);
    setDownloadProgress({
      collection_id: collectionId,
      title,
      processed: 0,
      total: 0,
      current_icon: "",
    });
    try {
      const report = await downloadGalleryCollectionOffline(collectionId, destRoot, true);
      refreshOfflineList();
      onOfflineCollectionsChanged?.();
      if (report.cancelled) {
        onShowStatus({
          text: t('Offline download cancelled for "{name}".', { name: report.title }),
          type: "info",
        });
      } else {
        onShowStatus({
          text: t('Saved "{name}" offline ({count} downloaded, {skipped} existing).', {
            name: report.title,
            count: report.downloaded_count,
            skipped: report.skipped_existing_count,
          }),
          type: "success",
        });
      }
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : t("Failed downloading collection offline."),
        type: "error",
      });
    } finally {
      setDownloadingCollectionId(null);
      setDownloadProgress(null);
    }
  };

  return (
    <div className="flex-1 min-h-0 flex flex-col gap-3">
      {/* Category Selector & Search Bar */}
      <div className="shrink-0 flex flex-wrap items-center gap-2">
        <div className="relative w-full @lg:w-60 shrink-0">
          <select
            value={selectedCollectionId}
            onChange={(e) => setSelectedCollectionId(e.target.value)}
            aria-label={t("All Categories")}
            className="w-full appearance-none px-3 py-2 text-xs font-medium bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-800 rounded-xl text-zinc-900 dark:text-zinc-100 pr-8 cursor-pointer focus:outline-none focus:ring-2 focus:ring-blue-500"
          >
            <option value="all">
              {t("All Categories")}
              {collections.length > 0 ? ` (${collections.length})` : ""}
            </option>
            {collections.map((c) => (
              <option key={c.id} value={c.id}>
                {c.title}
                {c.icon_count ? ` (${c.icon_count})` : c.author?.name ? ` (${c.author.name})` : ""}
              </option>
            ))}
          </select>
          <div className="absolute right-2.5 top-1/2 -translate-y-1/2 pointer-events-none text-zinc-400">
            <Layers className="w-3.5 h-3.5" />
          </div>
        </div>

        <div className="relative flex-1 min-w-[180px]">
          <Search className="w-3.5 h-3.5 absolute left-3 top-1/2 -translate-y-1/2 text-zinc-400" />
          <input
            type="text"
            placeholder={t("Search community folder icons (Adobe, Games, Minecraft)...")}
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            aria-label={t("Search community folder icons")}
            className="w-full pl-8 pr-14 py-2 text-xs bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-800 rounded-xl text-zinc-900 dark:text-zinc-100 placeholder:text-zinc-400 focus:outline-none focus:ring-2 focus:ring-blue-500"
          />

          <div className="absolute right-2.5 top-1/2 -translate-y-1/2 flex items-center gap-1">
            {isSearchingRemote && (
              <Loader2 className="w-3.5 h-3.5 animate-spin text-blue-500" />
            )}
            {searchQuery && (
              <button
                type="button"
                onClick={handleClearSearch}
                title={t("Clear")}
                aria-label={t("Clear")}
                className="p-0.5 rounded text-zinc-400 hover:text-zinc-600 dark:hover:text-zinc-200 cursor-pointer"
              >
                <X className="w-3.5 h-3.5" />
              </button>
            )}
          </div>
        </div>

        <button
          type="button"
          onClick={() => {
            if (confirmBeforeDestructive) {
              setShowClearConfirm(true);
            } else {
              void handleRefreshCache();
            }
          }}
          disabled={isRefreshingCache || isLoading}
          title={t("Refresh gallery cache")}
          className="px-2.5 py-2 text-xs font-medium text-zinc-600 dark:text-zinc-300 hover:text-zinc-900 dark:hover:text-zinc-100 hover:bg-zinc-100 dark:hover:bg-zinc-800 bg-white dark:bg-zinc-900 rounded-xl border border-zinc-200 dark:border-zinc-800 transition-colors flex items-center gap-1.5 shrink-0 disabled:opacity-50 cursor-pointer"
        >
          {isRefreshingCache ? (
            <Loader2 className="w-3.5 h-3.5 animate-spin text-blue-500" />
          ) : (
            <RotateCcw className="w-3.5 h-3.5 text-zinc-500" />
          )}
          <span className="hidden @xl:inline">{t("Refresh")}</span>
        </button>
      </div>

      {searchQuery && (
        <div className="shrink-0 flex items-center justify-between text-xs text-zinc-500 dark:text-zinc-400 px-1">
          <span>
            {t("Found {count} matching icons", { count: totalCount })}
          </span>
          <button
            type="button"
            onClick={handleClearSearch}
            className="text-[11px] text-blue-600 dark:text-blue-400 hover:underline cursor-pointer"
          >
            {t("Clear filter")}
          </button>
        </div>
      )}

      {inlineError && items.length > 0 && (
        <div className="shrink-0 flex items-center justify-between gap-2 px-3 py-2 rounded-xl bg-rose-50 dark:bg-rose-950/30 border border-rose-200 dark:border-rose-800/60 text-xs text-rose-700 dark:text-rose-300">
          <span className="truncate">{inlineError}</span>
          <button
            type="button"
            onClick={() => void handleLoadMore()}
            className="px-2.5 py-1 rounded-lg bg-rose-600 hover:bg-rose-700 text-white font-semibold shrink-0 cursor-pointer"
          >
            {t("Retry")}
          </button>
        </div>
      )}

      {/* Content Area */}
      {isLoading ? (
        <div className="flex-1 flex flex-col items-center justify-center gap-2 text-xs text-zinc-500">
          <Loader2 className="w-6 h-6 animate-spin text-blue-500" />
          <span>{t("Loading community icon gallery...")}</span>
        </div>
      ) : loadError && items.length === 0 ? (
        <div className="flex-1 flex flex-col items-center justify-center text-center p-6 rounded-2xl border border-dashed border-zinc-200 dark:border-zinc-800 bg-zinc-50/50 dark:bg-zinc-900/30 gap-3">
          <WifiOff className="w-9 h-9 text-zinc-400" />
          <div className="space-y-1 max-w-sm">
            <p className="text-sm font-bold text-zinc-800 dark:text-zinc-100">
              {t("Online Gallery Unavailable")}
            </p>
            <p className="text-xs text-zinc-500 dark:text-zinc-400">
              {loadError}
            </p>
          </div>
          <div className="flex flex-wrap items-center justify-center gap-2">
            <button
              type="button"
              onClick={loadInitialCatalog}
              className="px-3 py-1.5 rounded-xl bg-blue-600 hover:bg-blue-700 text-white text-xs font-semibold cursor-pointer"
            >
              {t("Retry")}
            </button>
            <button
              type="button"
              onClick={onSwitchToOffline}
              className="px-3 py-1.5 rounded-xl border border-zinc-200 dark:border-zinc-700 bg-white dark:bg-zinc-800 text-xs font-semibold flex items-center gap-1.5 cursor-pointer hover:bg-zinc-100 dark:hover:bg-zinc-700"
            >
              <Sparkles className="w-3.5 h-3.5 text-indigo-500" />
              <span>{t("Use 8,000+ Offline Icons")}</span>
            </button>
          </div>
        </div>
      ) : groupedCollections.length === 0 ? (
        <div className="flex-1 flex flex-col items-center justify-center text-center p-6 rounded-2xl border border-dashed border-zinc-200 dark:border-zinc-800 bg-zinc-50/50 dark:bg-zinc-900/30">
          <Search className="w-8 h-8 text-zinc-400 mb-2" />
          <p className="text-sm font-bold text-zinc-700 dark:text-zinc-200">
            {t("No matching icons")}
          </p>
          <p className="text-xs text-zinc-500 dark:text-zinc-400 mt-1">
            {t("Try clearing the category filter or searching another keyword.")}
          </p>
        </div>
      ) : (
        <div
          ref={containerRef}
          onScroll={handleContainerScroll}
          className="flex-1 min-h-0 overflow-y-auto space-y-6 pr-1"
        >
          {groupedCollections.map((group) => {
            const isExpanded = Boolean(expandedCreditIds[group.id]);
            const visibleContributors = isExpanded
              ? group.contributors
              : group.contributors.slice(0, VISIBLE_CONTRIBUTORS_LIMIT);
            const hiddenCount = Math.max(0, group.contributors.length - VISIBLE_CONTRIBUTORS_LIMIT);
            const offlineCopy = offlineMap.get(group.id);
            const isDownloadingThis = downloadingCollectionId === group.id;

            return (
              <section key={group.id} aria-label={group.title} className="space-y-2.5">
                <div className="flex flex-wrap items-center justify-between gap-2 border-b border-zinc-200/80 dark:border-zinc-800 pb-1.5">
                  <div className="flex items-center gap-2 min-w-0">
                    <Globe className="w-3.5 h-3.5 text-blue-500 shrink-0" />
                    <span className="text-xs font-bold text-zinc-800 dark:text-zinc-200 truncate">
                      {group.title}
                    </span>
                    {offlineCopy && (
                      <span className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded-full bg-emerald-500/10 text-emerald-700 dark:text-emerald-300 text-[10px] font-semibold shrink-0">
                        <Check className="w-2.5 h-2.5" />
                        <span>{t("Offline Ready")}</span>
                      </span>
                    )}
                  </div>
                  <div className="flex flex-wrap items-center gap-1.5 shrink-0">
                    <span className="text-[10px] text-zinc-500 dark:text-zinc-400 font-medium">
                      {group.items.length}
                      {group.totalInCollection && group.totalInCollection > group.items.length
                        ? ` / ${group.totalInCollection}`
                        : ""}{" "}
                      {t("icons")}
                    </span>

                    {offlineCopy && (
                      <button
                        type="button"
                        onClick={() => void openOfflinePackFolder(group.id)}
                        title={t("Open local pack folder")}
                        className="px-2 py-1 rounded-lg border border-zinc-200 dark:border-zinc-700 bg-white dark:bg-zinc-900 hover:bg-zinc-100 dark:hover:bg-zinc-800 text-[11px] font-medium flex items-center gap-1 cursor-pointer"
                      >
                        <FolderOpen className="w-3 h-3 text-blue-500" />
                        <span>{t("Open Folder")}</span>
                      </button>
                    )}

                    {isDownloadingThis ? (
                      <button
                        type="button"
                        onClick={() => void cancelOfflinePackDownload()}
                        className="px-2 py-1 rounded-lg bg-rose-600 hover:bg-rose-700 text-white text-[11px] font-semibold flex items-center gap-1 cursor-pointer"
                      >
                        <Loader2 className="w-3 h-3 animate-spin" />
                        <span>
                          {downloadProgress && downloadProgress.total > 0
                            ? `${downloadProgress.processed}/${downloadProgress.total} · ${t("Cancel")}`
                            : t("Cancel")}
                        </span>
                      </button>
                    ) : (
                      <>
                        <button
                          type="button"
                          disabled={Boolean(downloadingCollectionId)}
                          onClick={() => void handleDownloadCollectionOffline(group.id, group.title, false)}
                          className="px-2 py-1 rounded-lg border border-emerald-500/40 bg-emerald-50/70 dark:bg-emerald-950/30 hover:bg-emerald-100 dark:hover:bg-emerald-900/40 text-emerald-700 dark:text-emerald-300 text-[11px] font-semibold flex items-center gap-1 cursor-pointer disabled:opacity-40"
                        >
                          <Download className="w-3 h-3" />
                          <span>{offlineCopy ? t("Sync Offline") : t("Save Offline")}</span>
                        </button>
                        <button
                          type="button"
                          disabled={Boolean(downloadingCollectionId)}
                          onClick={() => void handleDownloadCollectionOffline(group.id, group.title, true)}
                          title={t("Save Offline to Custom Folder...")}
                          aria-label={`${t("Save Offline to Custom Folder...")}: ${group.title}`}
                          className="p-1 rounded-lg border border-zinc-200 dark:border-zinc-700 bg-white dark:bg-zinc-900 hover:bg-zinc-100 dark:hover:bg-zinc-800 text-zinc-500 hover:text-zinc-800 dark:hover:text-zinc-200 cursor-pointer disabled:opacity-40"
                        >
                          <FolderOpen className="w-3 h-3" />
                        </button>
                      </>
                    )}
                  </div>
                </div>

                <div
                  className="grid gap-2.5"
                  style={{
                    gridTemplateColumns: `repeat(auto-fill, minmax(${tileSizePx}px, 1fr))`,
                  }}
                >
                  {group.items.map((item) => {
                    const asset256 =
                      item.assets.find((a) => a.size === 256) || item.assets[0];
                    const previewUrl = item.preview_url || asset256?.url || "";
                    const isSelected = Boolean(
                      asset256 && selectedRemoteUrl === asset256.url
                    );
                    const isSaving = savingIconId === item.id;
                    const tooltip = item.author?.name
                      ? `${item.name} - by ${item.author.name}`
                      : item.name;

                    return (
                      <div
                        key={item.id}
                        role="button"
                        tabIndex={0}
                        title={tooltip}
                        onClick={() => asset256 && onSelectRemoteIcon(asset256.url, item.name)}
                        onKeyDown={(e) => {
                          if ((e.key === "Enter" || e.key === " ") && asset256) {
                            e.preventDefault();
                            onSelectRemoteIcon(asset256.url, item.name);
                          }
                        }}
                        className={`group relative flex flex-col items-center justify-center p-2.5 rounded-2xl border transition-all cursor-pointer select-none outline-none focus:ring-2 focus:ring-blue-500 ${
                          isSelected
                            ? "border-blue-500 bg-blue-50/70 dark:bg-blue-950/30 ring-2 ring-blue-500/25 shadow-xs"
                            : "border-zinc-200/80 dark:border-zinc-800 hover:border-zinc-300 dark:hover:border-zinc-700 hover:bg-zinc-100/70 dark:hover:bg-zinc-800/50 bg-white dark:bg-zinc-900/50 hover:-translate-y-0.5"
                        }`}
                      >
                        <div
                          className="flex items-center justify-center transition-transform group-hover:scale-105"
                          style={{
                            width: Math.max(36, Math.round(tileSizePx * 0.48)),
                            height: Math.max(36, Math.round(tileSizePx * 0.48)),
                          }}
                        >
                          {previewUrl ? (
                            <CachedIconImage
                              src={previewUrl}
                              alt={item.name}
                              style={{
                                width: Math.max(32, Math.round(tileSizePx * 0.44)),
                                height: Math.max(32, Math.round(tileSizePx * 0.44)),
                              }}
                              className="object-contain drop-shadow-xs"
                            />
                          ) : (
                            <div
                              style={{
                                width: Math.max(32, Math.round(tileSizePx * 0.44)),
                                height: Math.max(32, Math.round(tileSizePx * 0.44)),
                              }}
                              className="bg-zinc-200 dark:bg-zinc-800 rounded-md"
                            />
                          )}
                        </div>
                        <span className="text-[11px] text-zinc-700 dark:text-zinc-300 truncate w-full text-center mt-1.5 font-medium">
                          {item.name}
                        </span>

                        {asset256 && (
                          <button
                            type="button"
                            disabled={isSaving}
                            onClick={(e) => {
                              e.stopPropagation();
                              void handleSaveToMyIcons(
                                item,
                                asset256.url,
                                previewUrl,
                                group.author?.name,
                                group.sourceName
                              );
                            }}
                            title={t("Save to My Icons")}
                            aria-label={`${t("Save to My Icons")}: ${item.name}`}
                            className={`absolute top-1.5 left-1.5 p-1 rounded-lg transition-opacity cursor-pointer ${
                              isSaving
                                ? "opacity-100 text-indigo-500"
                                : "opacity-0 group-hover:opacity-100 focus:opacity-100 text-zinc-400 hover:text-indigo-500 hover:bg-indigo-500/10"
                            }`}
                          >
                            {isSaving ? (
                              <Loader2 className="w-3 h-3 animate-spin" />
                            ) : (
                              <BookmarkPlus className="w-3 h-3" />
                            )}
                          </button>
                        )}
                      </div>
                    );
                  })}
                </div>

                {(group.contributors.length > 0 || group.sourceName || group.licenseNote) && (
                  <footer
                    data-testid={`collection-credits-${group.id}`}
                    className="flex flex-wrap items-center justify-between gap-x-3 gap-y-1.5 px-3 py-2 rounded-xl bg-zinc-50/90 dark:bg-zinc-900/60 border border-zinc-200/70 dark:border-zinc-800/80 text-[11px] text-zinc-600 dark:text-zinc-400"
                  >
                    <div className="flex flex-wrap items-center gap-x-1.5 gap-y-1 min-w-0">
                      {visibleContributors.length > 0 && (
                        <>
                          <span className="font-semibold text-zinc-700 dark:text-zinc-300">
                            {t("Credits")}:
                          </span>
                          {visibleContributors.map((creator, idx) => (
                            <React.Fragment key={`${creator.name}-${idx}`}>
                              {isSafeExternalUrl(creator.url) ? (
                                <a
                                  href={creator.url}
                                  target="_blank"
                                  rel="noopener noreferrer"
                                  onClick={(e) => {
                                    e.preventDefault();
                                    void openExternalLink(creator.url!);
                                  }}
                                  className="text-blue-600 dark:text-blue-400 hover:underline font-medium inline-flex items-center gap-0.5"
                                >
                                  <span>{creator.name}</span>
                                </a>
                              ) : (
                                <span className="font-medium text-zinc-700 dark:text-zinc-300">
                                  {creator.name}
                                </span>
                              )}
                              {idx < visibleContributors.length - 1 && (
                                <span aria-hidden="true">,</span>
                              )}
                            </React.Fragment>
                          ))}
                          {hiddenCount > 0 && (
                            <button
                              type="button"
                              onClick={() => toggleExpandCredits(group.id)}
                              className="text-[11px] text-blue-600 dark:text-blue-400 hover:underline font-medium cursor-pointer"
                            >
                              {isExpanded
                                ? t("Show less")
                                : t("+{count} more", { count: hiddenCount })}
                            </button>
                          )}
                        </>
                      )}
                    </div>

                    <div className="flex flex-wrap items-center gap-x-2.5 gap-y-1 shrink-0">
                      {group.sourceName && (
                        <span className="inline-flex items-center gap-1">
                          <span className="text-zinc-500 dark:text-zinc-500">{t("Source")}:</span>
                          {isSafeExternalUrl(group.sourceUrl) ? (
                            <a
                              href={group.sourceUrl}
                              target="_blank"
                              rel="noopener noreferrer"
                              onClick={(e) => {
                                e.preventDefault();
                                void openExternalLink(group.sourceUrl!);
                              }}
                              className="text-zinc-700 dark:text-zinc-300 hover:text-blue-600 dark:hover:text-blue-400 hover:underline inline-flex items-center gap-0.5 font-medium"
                            >
                              <span>{group.sourceName}</span>
                              <ExternalLink className="w-2.5 h-2.5 shrink-0" />
                            </a>
                          ) : (
                            <span className="font-medium text-zinc-700 dark:text-zinc-300">
                              {group.sourceName}
                            </span>
                          )}
                        </span>
                      )}
                      {group.licenseNote && (
                        <span className="px-1.5 py-0.5 rounded-md bg-zinc-200/70 dark:bg-zinc-800 text-zinc-600 dark:text-zinc-300 text-[10px] font-medium">
                          {group.licenseNote}
                        </span>
                      )}
                    </div>
                  </footer>
                )}
              </section>
            );
          })}

          {items.length < totalCount && (
            <div
              ref={sentinelRef}
              className="flex items-center justify-between gap-2 py-2.5 px-3 rounded-xl bg-zinc-50 dark:bg-zinc-900/50 border border-zinc-200 dark:border-zinc-800 text-xs text-zinc-500"
            >
              <span>
                {t("Showing {shown} of {total} icons", {
                  shown: items.length,
                  total: totalCount,
                })}
              </span>
              <button
                type="button"
                disabled={isLoadingMore}
                onClick={() => void handleLoadMore()}
                className="px-3 py-1 rounded-lg bg-blue-600 hover:bg-blue-700 disabled:opacity-50 text-white font-medium flex items-center gap-1.5 cursor-pointer"
              >
                {isLoadingMore && <Loader2 className="w-3 h-3 animate-spin" />}
                <span>{t("Show more")}</span>
              </button>
            </div>
          )}
        </div>
      )}

      {/* Clear Cache Confirmation Modal */}
      <Modal
        isOpen={showClearConfirm}
        onClose={() => setShowClearConfirm(false)}
        labelledBy="gallery-clear-cache-title"
        maxWidthClass="max-w-sm"
        panelClassName="p-5 space-y-4 text-xs"
      >
        <div className="flex items-start gap-3">
          <div className="p-2.5 rounded-xl bg-amber-50 dark:bg-amber-950/50 text-amber-600 dark:text-amber-400 border border-amber-200/60 dark:border-amber-800/40 shrink-0">
            <Database className="w-5 h-5" />
          </div>
          <div className="space-y-1">
            <h3 id="gallery-clear-cache-title" className="text-sm font-semibold text-zinc-900 dark:text-zinc-100">
              {t("Refresh Icon Gallery Cache?")}
            </h3>
            <p className="text-zinc-500 dark:text-zinc-400 leading-relaxed">
              {t("This clears cached catalog lists and thumbnails so fresh icon sets download cleanly. Saved icons in My Icons stay untouched.")}
            </p>
          </div>
        </div>
        <div className="flex items-center justify-end gap-2">
          <button
            type="button"
            onClick={() => setShowClearConfirm(false)}
            className="px-3 py-1.5 rounded-lg border border-zinc-200 dark:border-zinc-700 cursor-pointer"
          >
            {t("Cancel")}
          </button>
          <button
            type="button"
            onClick={async () => {
              setShowClearConfirm(false);
              await handleRefreshCache();
            }}
            className="px-3 py-1.5 rounded-lg bg-blue-600 hover:bg-blue-700 text-white font-semibold cursor-pointer"
          >
            {t("Refresh")}
          </button>
        </div>
      </Modal>
    </div>
  );
};
