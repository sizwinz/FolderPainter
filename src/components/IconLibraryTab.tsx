import { useCallback, useDeferredValue, useEffect, useMemo, useRef, useState } from "react";
import { Database, Globe, Loader2, Search, X } from "lucide-react";
import { fetchCollections, fetchIcons, clearIconCache } from "../lib/invoke";
import { useLanguage } from "../lib/i18n";
import type { CatalogResponse, CollectionItem, IconItem } from "../lib/types";
import { CachedIconImage } from "./CachedIconImage";

const PAGE = 100;
const DISPLAY_PAGE = 72;
const FIELD = "min-h-9 w-full min-w-0 rounded-lg border border-zinc-300 bg-white px-3 py-2 text-xs focus-visible:outline focus-visible:outline-2 focus-visible:outline-blue-500 dark:border-zinc-700 dark:bg-zinc-900";
const BUTTON = "inline-flex min-h-8 items-center justify-center gap-1.5 rounded-md border border-zinc-300 px-2.5 py-1 text-xs font-medium hover:bg-zinc-100 focus-visible:outline focus-visible:outline-2 focus-visible:outline-blue-500 disabled:opacity-50 dark:border-zinc-700 dark:hover:bg-zinc-800";
type SearchPage = { query: string; offset: number; total: number; items: IconItem[] };
type IndexedIcon = { item: IconItem; search: string };

const inFlight = new Map<string, Promise<CatalogResponse>>();
function requestPage(offset: number, query: string) {
  const key = offset + ":" + query;
  const existing = inFlight.get(key);
  if (existing) return existing;
  const request = fetchIcons(offset, PAGE, query || undefined).finally(() => {
    if (inFlight.get(key) === request) inFlight.delete(key);
  });
  inFlight.set(key, request);
  return request;
}

export function IconLibraryTab({ selectedCatalogId, onSelectIcon }: {
  selectedCatalogId: string | null;
  onSelectIcon: (assetUrl: string, catalogId: string) => void;
}) {
  const { t } = useLanguage();
  const [collections, setCollections] = useState<CollectionItem[]>([]);
  const [category, setCategory] = useState("all");
  const [search, setSearch] = useState("");
  const [composing, setComposing] = useState(false);
  const [revision, setRevision] = useState(0);
  const [page, setPage] = useState<SearchPage>();
  const [loading, setLoading] = useState(true);
  const [failed, setFailed] = useState(false);
  const [displayLimit, setDisplayLimit] = useState(DISPLAY_PAGE);
  const [clearing, setClearing] = useState(false);
  const [clearFailed, setClearFailed] = useState(false);
  const known = useRef(new Map<string, IndexedIcon>());
  const generation = useRef(0);
  const running = useRef(false);
  const modal = useRef<HTMLDialogElement>(null);
  const cacheButton = useRef<HTMLButtonElement>(null);
  const results = useRef<HTMLDivElement>(null);
  const sentinel = useRef<HTMLDivElement>(null);
  const query = search.trim();
  const deferred = useDeferredValue(query.toLowerCase());

  useEffect(() => {
    let active = true;
    fetchCollections().then((response) => { if (active) setCollections(response.collections); })
      .catch(() => {});
    return () => { active = false; };
  }, [revision]);

  const load = useCallback(async (offset: number, token: number, append: boolean) => {
    if (running.current) return;
    running.current = true;
    setLoading(true);
    setFailed(false);
    try {
      const response = await requestPage(offset, query);
      if (generation.current !== token) return;
      for (const item of response.items) {
        if (!known.current.has(item.id)) known.current.set(item.id, {
          item, search: [item.name, item.library, item.collectionId, ...(item.tags ?? [])].join(" ").toLowerCase(),
        });
      }
      setPage((current) => ({
        query: query.toLowerCase(),
        offset: offset + response.items.length,
        total: response.items.length ? response.total : offset,
        items: append && current ? [...current.items, ...response.items] : response.items,
      }));
    } catch {
      if (generation.current === token) setFailed(true);
    } finally {
      if (generation.current === token) {
        setLoading(false);
        running.current = false;
      }
    }
  }, [query]);

  useEffect(() => {
    const token = ++generation.current;
    running.current = false;
    if (composing || clearing) return;
    setLoading(true);
    setFailed(false);
    const timer = setTimeout(() => { void load(0, token, false); }, query ? 220 : 0);
    return () => {
      clearTimeout(timer);
      generation.current++;
      running.current = false;
    };
  }, [load, query, revision, composing, clearing]);

  const changeSearch = (value: string) => {
    if (value.trim() !== query) {
      generation.current++;
      setPage(undefined);
      setFailed(false);
      setLoading(true);
      setDisplayLimit(DISPLAY_PAGE);
    }
    setSearch(value);
  };

  const groups = useMemo(() => {
    const matches = new Map<string, IconItem>();
    const tokens = deferred.split(/\s+/).filter(Boolean);
    for (const { item, search: searchable } of known.current.values()) {
      if ((category === "all" || item.collectionId === category) && tokens.every((token) => searchable.includes(token))) {
        matches.set(item.id, item);
      }
    }
    if (deferred === page?.query) {
      for (const item of page.items) {
        if (category === "all" || item.collectionId === category) matches.set(item.id, item);
      }
    }

    const items = [...matches.values()];
    if (deferred) items.sort((a, b) =>
      Number(b.name.toLowerCase().startsWith(deferred)) - Number(a.name.toLowerCase().startsWith(deferred)),
    );
    const grouped = new Map<string, IconItem[]>();
    for (const item of items.slice(0, displayLimit)) {
      let list = grouped.get(item.collectionId);
      if (!list) grouped.set(item.collectionId, list = []);
      list.push(item);
    }
    return { grouped, count: items.length };
  }, [category, deferred, displayLimit, page]);

  const hasMore = Boolean(page && page.offset < page.total);
  const showMore = useCallback(() => {
    if (groups.count > displayLimit) {
      setDisplayLimit((current) => current + DISPLAY_PAGE);
    } else if (page && hasMore) {
      setDisplayLimit((current) => current + DISPLAY_PAGE);
      void load(page.offset, generation.current, true);
    }
  }, [groups.count, displayLimit, page, hasMore, load]);

  useEffect(() => {
    const target = sentinel.current;
    if (!target || failed || loading || groups.count < DISPLAY_PAGE / 2) return;
    const observer = new IntersectionObserver(([entry]) => {
      if (entry.isIntersecting) showMore();
    }, { root: results.current, rootMargin: "160px" });
    observer.observe(target);
    return () => observer.disconnect();
  }, [failed, loading, groups.count, showMore]);

  const clear = async () => {
    modal.current?.close();
    setClearFailed(false);
    setClearing(true);
    generation.current++;
    try {
      await clearIconCache();
      if ("caches" in window) await caches.delete("folderpainter-icons-v1");
      known.current.clear();
      inFlight.clear();
      setPage(undefined);
      setDisplayLimit(DISPLAY_PAGE);
      setRevision((current) => current + 1);
    } catch {
      setClearFailed(true);
    } finally {
      setClearing(false);
    }
  };

  return (
    <div className="flex h-full min-h-0 flex-col gap-3">
      <div className="flex flex-wrap items-center gap-2">
        <select className={FIELD + " w-auto max-w-full sm:max-w-48"} aria-label={t("Icon collection")} value={category}
          onChange={(event) => { setCategory(event.target.value); setDisplayLimit(DISPLAY_PAGE); }}>
          <option value="all">{t("All collections")}</option>
          {collections.map((item) => <option key={item.id} value={item.id}>{item.title}</option>)}
        </select>
        <div className="relative min-w-32 flex-1">
          <Search className="pointer-events-none absolute left-3 top-2.5 size-4 text-zinc-500" aria-hidden />
          <input className={FIELD + " pl-9 pr-8 [&::-webkit-search-cancel-button]:hidden"} type="search"
            value={search} aria-label={t("Search icons")} placeholder={t("Search icons")}
            onCompositionStart={() => setComposing(true)} onCompositionEnd={() => setComposing(false)}
            onChange={(event) => changeSearch(event.target.value)} />
          {search && <button type="button" className="absolute inset-y-0 right-0 flex w-8 items-center justify-center text-zinc-600 dark:text-zinc-400"
            title={t("Clear search")} aria-label={t("Clear search")} onClick={() => changeSearch("")}><X className="size-4" aria-hidden /></button>}
        </div>
        <button ref={cacheButton} type="button" className={BUTTON + " min-h-9"} disabled={clearing}
          onClick={() => modal.current?.showModal()}><Database className="size-4" aria-hidden />{t("Cache")}</button>
      </div>
      <div className="flex min-h-4 items-center gap-2 text-xs text-zinc-600 dark:text-zinc-400" role="status">
        {(loading || clearing) && <><Loader2 className="size-3.5 animate-spin text-blue-600" aria-hidden />
          {t(clearing ? "Clearing cache…" : query ? "Searching online…" : "Loading icons…")}</>}
        {clearFailed && t("Could not clear icon cache.")}
        {!loading && !failed && !clearing && query && t("{count} icons found", { count: groups.count })}
      </div>
      <div ref={results} className="min-h-0 flex-1 space-y-4 overflow-y-auto pr-1" aria-label={t("Icon results")}>
        {[...groups.grouped].map(([id, entries]) => {
          const collection = collections.find((item) => item.id === id);
          return (
            <section key={id}>
              <div className="mb-2 flex flex-wrap items-center gap-x-2 gap-y-1">
                <h2 className="text-xs font-semibold text-zinc-800 dark:text-zinc-100">{collection?.title || entries[0].library || id}</h2>
                {collection?.author?.url?.startsWith("https://") ? (
                  <a href={collection.author.url} target="_blank" rel="noreferrer"
                    className="text-[11px] text-zinc-600 hover:underline dark:text-zinc-400">{collection.author.name}</a>
                ) : collection?.author?.name && (
                  <span className="text-[11px] text-zinc-600 dark:text-zinc-400">{collection.author.name}</span>
                )}
              </div>
              <div className="grid grid-cols-[repeat(auto-fill,minmax(4rem,1fr))] gap-2">
                {entries.map((item) => {
                  const thumb = item.assets.find((asset) => asset.size === 128) ?? item.assets[0];
                  const full = item.assets.find((asset) => asset.size === 256) ?? thumb;
                  if (!thumb || !full) return null;
                  return <button key={item.id} type="button" title={item.name} aria-label={item.name}
                    aria-pressed={selectedCatalogId === item.id} onClick={() => onSelectIcon(full.url, item.id)}
                    className="flex min-h-16 min-w-0 flex-col items-center justify-center gap-1 rounded-lg border border-zinc-200 bg-white p-1.5 text-zinc-700 hover:border-blue-400 hover:bg-blue-50 focus-visible:outline focus-visible:outline-2 focus-visible:outline-blue-500 aria-pressed:border-blue-500 dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-200 dark:hover:border-blue-600 dark:hover:bg-blue-950">
                    <CachedIconImage src={thumb.url} alt="" className="size-9 object-contain" />
                    <span className="block w-full truncate text-[10px]">{item.name}</span>
                  </button>;
                })}
              </div>
            </section>
          );
        })}
        {!loading && !clearing && !groups.count && !failed && (
          <p className="flex items-center gap-2 px-1 py-3 text-sm text-zinc-600 dark:text-zinc-400">
            <Globe className="size-4" aria-hidden />{t("No icons match these filters.")}
          </p>
        )}
        {failed && <p role="alert" className="flex flex-wrap items-center gap-2 text-xs text-zinc-700 dark:text-zinc-300">{t("Could not load online icons.")}
          <button type="button" className={BUTTON} onClick={() => { void load(page?.offset ?? 0, generation.current, Boolean(page)); }}>{t("Retry")}</button>
        </p>}
        {!loading && (hasMore || groups.count > displayLimit) && (
          <>
            <button type="button" className={BUTTON} onClick={showMore}>{t("Show more")}</button>
            <div ref={sentinel} aria-hidden />
          </>
        )}
      </div>
      <dialog ref={modal} aria-labelledby="clear-icon-cache-title" onClose={() => cacheButton.current?.focus()}
        className="m-auto w-[min(90vw,26rem)] rounded-xl border border-zinc-200 bg-white p-5 text-zinc-900 shadow-lg backdrop:bg-black/45 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100">
        <h2 id="clear-icon-cache-title" className="text-sm font-semibold">{t("Clear icon cache?")}</h2>
        <p className="mt-2 text-xs leading-relaxed text-zinc-600 dark:text-zinc-400">{t("This clears cached catalog lists. The icon library will download fresh data.")}</p>
        <div className="mt-4 flex justify-end gap-2">
          <button type="button" className={BUTTON} autoFocus onClick={() => modal.current?.close()}>{t("Cancel")}</button>
          <button type="button" className="rounded-md bg-red-700 px-3 py-1.5 text-xs font-medium text-white hover:bg-red-800" onClick={clear}>{t("Clear cache")}</button>
        </div>
      </dialog>
    </div>
  );
}
