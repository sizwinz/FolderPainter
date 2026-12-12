import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  BookmarkPlus,
  Database,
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
  clearIconCache,
  fetchCollections,
  fetchIcons,
  librarySaveGalleryIcon,
} from "../lib/invoke";
import { useLanguage } from "../lib/i18n";
import { CachedIconImage, clearMemoryIconCache } from "./CachedIconImage";
import { Modal } from "./Modal";
import type { CollectionItem, IconItem } from "../lib/types";
import type { StatusMessage } from "../hooks/useFolderIcon";

interface FolderGalleryViewProps {
  selectedRemoteUrl?: string | null;
  onSelectRemoteIcon: (assetUrl: string, name: string) => void;
  onSavedToLibrary: (iconPath: string, previewUrl: string) => void;
  onShowStatus: (msg: StatusMessage) => void;
  onSwitchToOffline: () => void;
  confirmBeforeDestructive?: boolean;
}

function filterGalleryIcons(
  iconList: IconItem[],
  query: string,
  collectionId: string
): IconItem[] {
  let list = iconList;
  if (collectionId !== "all") {
    list = list.filter((item) => item.collectionId === collectionId);
  }

  const cleanQuery = query.trim().toLowerCase();
  if (!cleanQuery) {
    return list;
  }

  const tokens = cleanQuery.split(/\s+/).filter(Boolean);
  const matched = list.filter((item) => {
    const name = item.name.toLowerCase();
    const lib = (item.library || "").toLowerCase();
    const coll = item.collectionId.toLowerCase();
    const tags = item.tags ? item.tags.map((t) => t.toLowerCase()) : [];

    return tokens.every(
      (token) =>
        name.includes(token) ||
        lib.includes(token) ||
        coll.includes(token) ||
        tags.some((t) => t.includes(token))
    );
  });

  const primaryToken = tokens[0];
  matched.sort((a, b) => {
    const aStarts = a.name.toLowerCase().startsWith(primaryToken);
    const bStarts = b.name.toLowerCase().startsWith(primaryToken);
    if (aStarts && !bStarts) return -1;
    if (!aStarts && bStarts) return 1;
    return a.name.localeCompare(b.name);
  });

  return matched;
}

export const FolderGalleryView: React.FC<FolderGalleryViewProps> = ({
  selectedRemoteUrl = null,
  onSelectRemoteIcon,
  onSavedToLibrary,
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
  const [offset, setOffset] = useState(0);
  const [totalCount, setTotalCount] = useState(0);

  const allKnownIconsMap = useRef<Map<string, IconItem>>(new Map());
  const defaultCatalogItems = useRef<IconItem[]>([]);
  const searchRequestIdRef = useRef<number>(0);

  const containerRef = useRef<HTMLDivElement | null>(null);
  const sentinelRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    const handler = setTimeout(() => {
      setDebouncedQuery(searchQuery.trim());
    }, 200);
    return () => clearTimeout(handler);
  }, [searchQuery]);

  const loadInitialCatalog = useCallback(() => {
    setIsLoading(true);
    setLoadError(null);
    Promise.all([fetchCollections(), fetchIcons(0, 100)])
      .then(([colRes, iconRes]) => {
        setCollections(colRes.collections);
        for (const item of iconRes.items) {
          allKnownIconsMap.current.set(item.id, item);
        }
        defaultCatalogItems.current = iconRes.items;
        setItems(iconRes.items);
        setTotalCount(iconRes.total);
        setOffset(0);
      })
      .catch((err: unknown) => {
        setLoadError(
          typeof err === "string"
            ? err
            : "Could not reach the online icon gallery right now."
        );
      })
      .finally(() => {
        setIsLoading(false);
      });
  }, []);

  useEffect(() => {
    loadInitialCatalog();
  }, [loadInitialCatalog]);

  const handleSearchChange = (val: string) => {
    setSearchQuery(val);
    const clean = val.trim();
    if (!clean) {
      const base =
        selectedCollectionId === "all"
          ? defaultCatalogItems.current
          : defaultCatalogItems.current.filter((i) => i.collectionId === selectedCollectionId);
      setItems(base);
      return;
    }

    const localMatches = filterGalleryIcons(
      Array.from(allKnownIconsMap.current.values()),
      clean,
      selectedCollectionId
    );
    setItems(localMatches);
  };

  const handleClearSearch = () => {
    setSearchQuery("");
    setDebouncedQuery("");
    const base =
      selectedCollectionId === "all"
        ? defaultCatalogItems.current
        : defaultCatalogItems.current.filter((i) => i.collectionId === selectedCollectionId);
    setItems(base);
  };

  useEffect(() => {
    const query = debouncedQuery.trim();
    if (!query) return;

    const currentReqId = ++searchRequestIdRef.current;
    setIsSearchingRemote(true);
    setInlineError(null);
    setOffset(0);

    fetchIcons(0, 100, query)
      .then((res) => {
        if (currentReqId !== searchRequestIdRef.current) return;
        for (const item of res.items) {
          allKnownIconsMap.current.set(item.id, item);
        }
        const updatedMatches = filterGalleryIcons(
          Array.from(allKnownIconsMap.current.values()),
          query,
          selectedCollectionId
        );
        setItems(updatedMatches);
        if (res.total) {
          setTotalCount(res.total);
        }
      })
      .catch((err: unknown) => {
        if (currentReqId === searchRequestIdRef.current) {
          setInlineError(typeof err === "string" ? err : t("Search request failed."));
        }
      })
      .finally(() => {
        if (currentReqId === searchRequestIdRef.current) {
          setIsSearchingRemote(false);
        }
      });
  }, [debouncedQuery, selectedCollectionId]);

  const handleCollectionChange = (newColId: string) => {
    setSelectedCollectionId(newColId);
    const clean = searchQuery.trim();
    if (clean) {
      setItems(
        filterGalleryIcons(
          Array.from(allKnownIconsMap.current.values()),
          clean,
          newColId
        )
      );
    } else {
      const base =
        newColId === "all"
          ? defaultCatalogItems.current
          : defaultCatalogItems.current.filter((i) => i.collectionId === newColId);
      setItems(base);
    }
  };

  const handleLoadMore = useCallback(async () => {
    if (isLoading || isLoadingMore || items.length >= totalCount || items.length === 0) {
      return;
    }
    const nextOffset = offset + 100;
    setIsLoadingMore(true);
    setInlineError(null);

    try {
      const res = await fetchIcons(nextOffset, 100, debouncedQuery || undefined);
      for (const item of res.items) {
        allKnownIconsMap.current.set(item.id, item);
      }
      setItems((prev) => {
        const existingIds = new Set(prev.map((i) => i.id));
        const newItems = res.items.filter((i) => !existingIds.has(i.id));
        return [...prev, ...newItems];
      });
      setOffset(nextOffset);
      if (res.total) {
        setTotalCount(res.total);
      }
    } catch (err: unknown) {
      setInlineError(
        typeof err === "string" ? err : t("Failed loading more gallery icons.")
      );
    } finally {
      setIsLoadingMore(false);
    }
  }, [isLoading, isLoadingMore, items.length, totalCount, offset, debouncedQuery]);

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
    if (isLoading || isLoadingMore || items.length >= totalCount || items.length === 0) return;
    if (target.scrollHeight - target.scrollTop - target.clientHeight < 300) {
      void handleLoadMore();
    }
  };

  const handleRefreshCache = async () => {
    setIsRefreshingCache(true);
    setInlineError(null);
    try {
      await Promise.all([clearIconCache(), clearMemoryIconCache()]);
      allKnownIconsMap.current.clear();
      defaultCatalogItems.current = [];
      setOffset(0);
      setIsLoading(true);
      const [colRes, iconRes] = await Promise.all([
        fetchCollections(),
        fetchIcons(0, 100, debouncedQuery || undefined),
      ]);
      setCollections(colRes.collections);
      for (const item of iconRes.items) {
        allKnownIconsMap.current.set(item.id, item);
      }
      defaultCatalogItems.current = iconRes.items;
      setItems(iconRes.items);
      setTotalCount(iconRes.total);
      setLoadError(null);
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : "Failed refreshing gallery cache.",
        type: "error",
      });
    } finally {
      setIsLoading(false);
      setIsRefreshingCache(false);
    }
  };

  const handleSaveToMyIcons = async (
    item: IconItem,
    assetUrl: string,
    authorName?: string
  ) => {
    setSavingIconId(item.id);
    try {
      const outcome = await librarySaveGalleryIcon(
        assetUrl,
        item.name,
        authorName ? `By ${authorName} (FolderIco Gallery)` : "FolderIco Gallery",
        null
      );
      onSavedToLibrary(outcome.icon.file_path, outcome.icon.preview_data_url || assetUrl);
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

  const filteredItems = useMemo(() => {
    if (selectedCollectionId === "all") return items;
    return items.filter((item) => item.collectionId === selectedCollectionId);
  }, [items, selectedCollectionId]);

  const groupedCollections = useMemo(() => {
    const map = new Map<string, IconItem[]>();
    for (const item of filteredItems) {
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
      author?: string;
      items: IconItem[];
    }[] = [];

    for (const [collId, groupItems] of map.entries()) {
      const meta = collMetaMap.get(collId);
      result.push({
        id: collId,
        title: meta?.title || groupItems[0]?.library || collId,
        author: meta?.author?.name,
        items: groupItems,
      });
    }
    return result;
  }, [filteredItems, collections]);

  return (
    <div className="flex-1 min-h-0 flex flex-col gap-3">
      {/* Category Selector & Search Bar */}
      <div className="shrink-0 flex flex-wrap items-center gap-2">
        <div className="relative w-full @lg:w-56 shrink-0">
          <select
            value={selectedCollectionId}
            onChange={(e) => handleCollectionChange(e.target.value)}
            aria-label={t("All Categories")}
            className="w-full appearance-none px-3 py-2 text-xs font-medium bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-800 rounded-xl text-zinc-900 dark:text-zinc-100 pr-8 cursor-pointer focus:outline-none focus:ring-2 focus:ring-blue-500"
          >
            <option value="all">
              {t("All Categories")} ({collections.length || "114"})
            </option>
            {collections.map((c) => (
              <option key={c.id} value={c.id}>
                {c.title} {c.author?.name ? `(${c.author.name})` : ""}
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
            placeholder={t("Search 5,000+ folder icons (Adobe, Games, GitHub, Music)...")}
            value={searchQuery}
            onChange={(e) => handleSearchChange(e.target.value)}
            aria-label={t("Search 5,000+ folder icons")}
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
            {t("Found {count} matching icons", { count: filteredItems.length })}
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
          <span>{t("Loading 5,000+ icon gallery...")}</span>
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
          className="flex-1 min-h-0 overflow-y-auto space-y-5 pr-1"
        >
          {groupedCollections.map((group) => (
            <div key={group.id} className="space-y-2.5">
              <div className="flex items-center justify-between border-b border-zinc-200/80 dark:border-zinc-800 pb-1.5">
                <div className="flex items-center gap-2 min-w-0">
                  <Globe className="w-3.5 h-3.5 text-blue-500 shrink-0" />
                  <span className="text-xs font-bold text-zinc-800 dark:text-zinc-200 truncate">
                    {group.title}
                  </span>
                  {group.author && (
                    <span className="text-[11px] text-zinc-400 dark:text-zinc-500 truncate hidden sm:inline">
                      by {group.author}
                    </span>
                  )}
                </div>
                <span className="text-[10px] text-zinc-400 dark:text-zinc-500 font-medium shrink-0">
                  {group.items.length} {t("icons")}
                </span>
              </div>

              <div className="grid grid-cols-[repeat(auto-fill,minmax(98px,1fr))] gap-2.5">
                {group.items.map((item) => {
                  const asset256 =
                    item.assets.find((a) => a.size === 256) || item.assets[0];
                  const isSelected = Boolean(
                    asset256 && selectedRemoteUrl === asset256.url
                  );
                  const isSaving = savingIconId === item.id;

                  return (
                    <div
                      key={item.id}
                      role="button"
                      tabIndex={0}
                      title={item.name}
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
                      <div className="w-12 h-12 flex items-center justify-center transition-transform group-hover:scale-105">
                        {asset256 ? (
                          <CachedIconImage
                            src={asset256.url}
                            alt={item.name}
                            className="w-11 h-11 object-contain drop-shadow-xs"
                          />
                        ) : (
                          <div className="w-11 h-11 bg-zinc-200 dark:bg-zinc-800 rounded-md" />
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
                            void handleSaveToMyIcons(item, asset256.url, group.author);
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
            </div>
          ))}

          {items.length < totalCount && !searchQuery && (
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
