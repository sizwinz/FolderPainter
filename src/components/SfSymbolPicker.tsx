import { useDeferredValue, useEffect, useMemo, useState } from "react";
import { Search } from "lucide-react";
import { useLanguage } from "../lib/i18n";
import { loadSfSymbolBlock, loadSfSymbolIndex, type SfSymbolIndex, type SfSymbolSelection } from "../lib/sfSymbols";
import { StickerCategoryTags } from "./StickerCategoryTags";
import { STICKER_GRID, STICKER_PAGE_SIZE, STICKER_TILE, StickerPagination } from "./StickerResults";

const FIELD = "w-full min-w-0 rounded-md border border-zinc-300 bg-white py-2 pr-2.5 pl-9 text-sm focus-visible:outline focus-visible:outline-2 focus-visible:outline-blue-500 dark:border-zinc-700 dark:bg-zinc-900";

export function SfSymbolPicker({ selected, onSelect }: {
  selected: string | null;
  onSelect: (symbol: SfSymbolSelection) => void;
}) {
  const { t, language } = useLanguage();
  const [index, setIndex] = useState<SfSymbolIndex>();
  const [indexFailed, setIndexFailed] = useState(false);
  const [blockFailed, setBlockFailed] = useState(false);
  const [retry, setRetry] = useState(0);
  const [query, setQuery] = useState("");
  const [category, setCategory] = useState("all");
  const [page, setPage] = useState(0);
  const [blocks, setBlocks] = useState(new Map<number, string[]>());
  const deferredQuery = useDeferredValue(query);

  useEffect(() => {
    let active = true;
    setIndexFailed(false);
    loadSfSymbolIndex().then((value) => { if (active) setIndex(value); })
      .catch(() => { if (active) setIndexFailed(true); });
    return () => { active = false; };
  }, [retry]);

  const matches = useMemo(() => {
    const terms = deferredQuery.toLowerCase().split(/[\s._-]+/).filter(Boolean);
    const normalizedName = terms.join(".");
    const results: { id: number; name: string }[] = [];
    for (const [id, [name, categories, keywords]] of (index?.symbols ?? []).entries()) {
      if (category !== "all" && !categories.includes(category)) continue;
      const searchable = name + " " + keywords;
      if (terms.every((term) => searchable.includes(term))) results.push({ id, name });
    }
    if (normalizedName) {
      const relevance = (name: string) => name === normalizedName ? 0 : name.startsWith(normalizedName) ? 1 : 2;
      results.sort((a, b) => relevance(a.name) - relevance(b.name));
    }
    return results;
  }, [category, deferredQuery, index]);

  const pages = Math.ceil(matches.length / STICKER_PAGE_SIZE);
  const currentPage = Math.min(page, Math.max(0, pages - 1));
  const visible = useMemo(() =>
    matches.slice(currentPage * STICKER_PAGE_SIZE, (currentPage + 1) * STICKER_PAGE_SIZE), [matches, currentPage]);
  const blockSize = index?.blockSize;
  const needed = useMemo(() =>
    blockSize ? [...new Set(visible.map(({ id }) => Math.floor(id / blockSize)))] : [], [blockSize, visible]);
  const loadingPaths = needed.some((id) => !blocks.has(id));

  useEffect(() => {
    let active = true;
    setBlockFailed(false);
    for (const id of needed) {
      loadSfSymbolBlock(id).then((paths) => {
        if (active) setBlocks((current) => current.get(id) === paths ? current : new Map(current).set(id, paths));
      }).catch(() => { if (active) setBlockFailed(true); });
    }
    return () => { active = false; };
  }, [needed, retry]);

  const categories = (index?.categories ?? []).map(([id, english, chinese]) => ({
    id, label: language === "zh-CN" ? chinese : english,
  }));
  const retryButton = (
    <button type="button" className="text-blue-700 underline dark:text-blue-300"
      onClick={() => setRetry((value) => value + 1)}>{t("Retry")}</button>
  );

  return (
    <div className="space-y-2.5">
      <div className="relative">
        <Search className="pointer-events-none absolute left-2.5 top-1/2 size-4 -translate-y-1/2 text-zinc-500" aria-hidden />
        <input type="search" value={query} aria-label={t("Search SF Symbols")} placeholder={t("Search SF Symbols")}
          className={FIELD}
          onChange={(event) => { setQuery(event.target.value); setPage(0); }} />
      </div>
      <StickerCategoryTags collapseAtNarrowWidth label={t("SF Symbols category")} value={category}
        onChange={(id) => { setCategory(id); setPage(0); }}
        categories={[
          { id: "all", label: t("All categories") },
          ...categories,
        ]} />
      {!index ? (
        <p className="flex flex-wrap items-center gap-2 py-2 text-xs text-zinc-600 dark:text-zinc-400" role="status">
          {t(indexFailed ? "The local SF Symbols pack could not be loaded." : "Loading SF Symbols…")}
          {indexFailed && retryButton}
        </p>
      ) : matches.length === 0 ? (
        <p className="py-2 text-xs text-zinc-600 dark:text-zinc-400" role="status">{t("No stickers match these filters.")}</p>
      ) : (
        <>
          <StickerPagination count={matches.length} page={currentPage} category={categories.find(({ id }) => category === id)?.label} onChange={setPage} />
          <div className={STICKER_GRID} role="group"
            aria-label={t("SF Symbols results")} aria-busy={loadingPaths && !blockFailed}>
            {visible.map(({ id, name }) => {
              const block = Math.floor(id / index.blockSize);
              const offset = id % index.blockSize;
              const outline = blocks.get(block)?.[offset];
              return (
                <button key={name} type="button" className={STICKER_TILE} title={name} aria-label={name}
                  disabled={!outline} aria-pressed={selected === name}
                  onClick={() => outline && onSelect({ name, outline, weights: index.hasWeights ? { block, offset } : undefined })}>
                  {outline ? (
                    <svg viewBox="0 0 24 24" fill="currentColor" className="size-8" aria-hidden>
                      <path d={outline} />
                    </svg>
                  ) : <span className="size-3 rounded bg-zinc-300 dark:bg-zinc-700" aria-hidden />}
                </button>
              );
            })}
          </div>
          {blockFailed && (
            <p className="flex flex-wrap gap-2 text-xs text-zinc-600 dark:text-zinc-400" role="status">
              {t("Some SF Symbols could not be loaded.")}{retryButton}
            </p>
          )}
        </>
      )}
    </div>
  );
}
