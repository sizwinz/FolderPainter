import { memo, useDeferredValue, useEffect, useMemo, useState } from "react";
import { Globe, Search, Shapes, Smile } from "lucide-react";
import { useLanguage } from "../lib/i18n";
import { BADGES, BADGE_CATEGORIES } from "../lib/designerAssets";
import { zh } from "../lib/zh";
import { fetchStickers } from "../lib/invoke";
import type { IconItem } from "../lib/types";
import type { SfSymbolSelection } from "../lib/sfSymbols";
import { CachedIconImage } from "./CachedIconImage";
import { SfSymbolPicker } from "./SfSymbolPicker";
import { StickerCategoryTags } from "./StickerCategoryTags";
import { STICKER_GRID, STICKER_PAGE_SIZE, STICKER_TILE, StickerPagination } from "./StickerResults";

const GROUPS = [
  [0, "Smileys & Emotion", "smileys-emotion"], [1, "People & Body", "people-body"],
  [3, "Animals & Nature", "animals-nature"], [4, "Food & Drink", "food-drink"],
  [5, "Travel & Places", "travel-places"], [6, "Activities", "activities"],
  [7, "Objects", "objects"], [8, "Symbols", "symbols"], [9, "Flags", "flags"],
] as const;

const FIELD = "w-full min-w-0 rounded-md border border-zinc-300 bg-white py-2 pr-2.5 pl-9 text-sm focus-visible:outline focus-visible:outline-2 focus-visible:outline-blue-500 dark:border-zinc-700 dark:bg-zinc-900";

type Emoji = { id: string; text: string; group: string; en: string; zh: string; search: string };
function isEmojiSupported() {
  const context = document.createElement("canvas").getContext("2d");
  if (!context) return () => true;
  const font = getComputedStyle(document.documentElement).getPropertyValue("--font-emoji").trim();
  context.font = "30px " + (font || '"Segoe UI Emoji", sans-serif');
  const missing = context.measureText(String.fromCodePoint(0x10ffff));
  return (value: string) => {
    // Only compare standalone supplementary characters. Composed emoji may use several glyphs.
    if (value.length !== 2 || (value.codePointAt(0) ?? 0) <= 0xffff) return true;
    const glyph = context.measureText(value);
    return glyph.width !== missing.width || glyph.actualBoundingBoxLeft !== missing.actualBoundingBoxLeft ||
      glyph.actualBoundingBoxRight !== missing.actualBoundingBoxRight ||
      glyph.actualBoundingBoxAscent !== missing.actualBoundingBoxAscent ||
      glyph.actualBoundingBoxDescent !== missing.actualBoundingBoxDescent;
  };
}

let emojiCatalog: Promise<Emoji[]> | undefined;
function loadEmojiCatalog() {
  emojiCatalog ??= Promise.all([
    import("emojibase-data/en/compact.json"),
    import("emojibase-data/zh/compact.json"),
  ]).then(([en, zh]) => {
    const supports = isEmojiSupported();
    const chinese = new Map(zh.default.map((entry) => [entry.hexcode, entry]));
    return en.default
      .filter((entry) => entry.group !== undefined && entry.group !== 2 && supports(entry.unicode))
      .sort((a, b) => (a.order ?? 0) - (b.order ?? 0))
      .map((entry) => {
        const translated = chinese.get(entry.hexcode);
        return {
          id: entry.hexcode, text: entry.unicode, group: String(entry.group),
          en: entry.label, zh: translated?.label ?? entry.label,
          search: [entry.unicode, entry.label, ...(entry.tags ?? []), translated?.label, ...(translated?.tags ?? [])]
            .join(" ").toLowerCase(),
        };
      });
  }).catch((error) => {
    emojiCatalog = undefined;
    throw error;
  });
  return emojiCatalog;
}

let onlineCatalog: Promise<IconItem[]> | undefined;
function loadOnlineCatalog() {
  onlineCatalog ??= (async () => {
    const first = await fetchStickers(0, 500);
    const pageSize = first.items.length;
    if (!pageSize) return [];
    // The service ignores collection filters, so index the returned collection IDs locally.
    const pages = await Promise.all(
      Array.from({ length: Math.ceil(first.total / pageSize) - 1 }, (_, index) =>
        fetchStickers((index + 1) * pageSize, pageSize),
      ),
    );
    const entries = [first, ...pages].flatMap((page) => page.items);
    return [...new Map(entries.map((entry) => [entry.id, entry])).values()];
  })().catch((error) => {
    onlineCatalog = undefined;
    throw error;
  });
  return onlineCatalog;
}

const OPTIONS = [
  { id: "emoji", label: "Emoji", Icon: Smile },
  { id: "badges", label: "Badges", Icon: Shapes },
  { id: "online", label: "Online stickers", Icon: Globe },
] as const;

export const StickerPicker = memo(function StickerPicker({
  badge, onlineUrl, onEmoji, onBadge, onSfSymbol, onOnline,
}: {
  badge: string | null;
  onlineUrl: string | null;
  onEmoji: (value: string) => void;
  onBadge: (id: string) => void;
  onSfSymbol: (symbol: SfSymbolSelection) => void;
  onOnline: (url: string) => void;
}) {
  const { t, language } = useLanguage();
  const [mode, setMode] = useState<(typeof OPTIONS)[number]["id"]>("emoji");
  const [badgeSource, setBadgeSource] = useState<"builtin" | "sf">("builtin");
  const [query, setQuery] = useState("");
  const [group, setGroup] = useState("all");
  const [page, setPage] = useState(0);
  const [emojis, setEmojis] = useState<Emoji[] | null>(null);
  const [online, setOnline] = useState<IconItem[] | null>(null);
  const [failed, setFailed] = useState(false);
  const [retry, setRetry] = useState(0);
  const deferredQuery = useDeferredValue(query.trim().toLowerCase());

  useEffect(() => {
    let active = true;
    setFailed(false);
    if (mode === "emoji") {
      loadEmojiCatalog().then((items) => { if (active) setEmojis(items); })
        .catch(() => { if (active) setFailed(true); });
    }
    if (mode === "online") {
      loadOnlineCatalog().then((items) => { if (active) setOnline(items); })
        .catch(() => { if (active) setFailed(true); });
    }
    return () => { active = false; };
  }, [mode, retry]);

  const results = useMemo(() => {
    const tokens = deferredQuery.split(/\s+/).filter(Boolean);
    const matches = (text: string) => tokens.every((token) => text.includes(token));
    if (mode === "emoji") {
      return (emojis ?? []).filter((item) => (group === "all" || item.group === group) && matches(item.search))
        .map((item) => ({ id: item.id, name: language === "zh-CN" ? item.zh : item.en, text: item.text }));
    }
    if (mode === "badges") {
      const badgeTokens = deferredQuery.split(/[\s._-]+/).filter(Boolean);
      return BADGES.filter((item) => {
        if (group !== "all" && item.category !== group) return false;
        const category = BADGE_CATEGORIES[item.category];
        const searchable = [item.id, item.name, zh[item.name], category, zh[category]].join(" ").toLowerCase();
        return badgeTokens.every((token) => searchable.includes(token));
      })
        .map((item) => ({ id: item.id, name: t(item.name), Icon: item.icon }));
    }
    return (online ?? []).filter((item) => {
      if (group !== "all" && item.collectionId !== group) return false;
      return matches([item.name, ...(item.tags ?? [])].join(" ").toLowerCase());
    }).flatMap((item) => {
      const thumb = item.assets.find((asset) => asset.size === 128) ?? item.assets[0];
      const full = item.assets.find((asset) => asset.size === 256) ?? thumb;
      return thumb && full ? [{ id: item.id, name: item.name, thumb: thumb.url, url: full.url }] : [];
    });
  }, [mode, emojis, online, group, deferredQuery, t, language]);

  const currentPage = Math.min(page, Math.max(0, Math.ceil(results.length / STICKER_PAGE_SIZE) - 1));
  const pending = mode === "emoji" ? !emojis : mode === "online" && !online;
  const categoryLabel = t(mode === "badges" ? "Badge category" : "Sticker category");
  const searchLabel = t({ emoji: "Search emoji", badges: "Search badges", online: "Search stickers" }[mode]);
  const sfSymbols = mode === "badges" && badgeSource === "sf";
  const categories = mode === "badges"
    ? Object.entries(BADGE_CATEGORIES).map(([id, label]) => ({ id, label: t(label) }))
    : GROUPS.map(([id, label, onlineId]) => ({
      id: mode === "online" ? onlineId : String(id), label: t(label), iconId: onlineId,
    }));

  return (
    <div className="space-y-2.5">
      <div className="flex flex-wrap gap-1 rounded-lg bg-zinc-100 p-1 dark:bg-zinc-900" role="group" aria-label={t("Sticker source")}>
        {OPTIONS.map(({ id, label, Icon }) => (
          <button key={id} type="button" aria-pressed={mode === id}
            onClick={() => { if (mode === id) return; setMode(id); setGroup("all"); setQuery(""); setPage(0); }}
            className="flex min-h-8 flex-1 items-center justify-center gap-1.5 whitespace-nowrap rounded-md px-1.5 text-xs font-medium text-zinc-600 hover:text-zinc-950 aria-pressed:bg-white aria-pressed:text-zinc-950 aria-pressed:shadow-sm dark:text-zinc-400 dark:hover:text-white dark:aria-pressed:bg-zinc-800 dark:aria-pressed:text-white">
            <Icon className="size-3.5 shrink-0 @max-[510px]:hidden" aria-hidden />{t(label)}
          </button>
        ))}
      </div>
      {mode === "badges" && (
        <div className="flex flex-wrap gap-1" role="group" aria-label={t("Badge library")}>
          {([["builtin", "Built-in badges"], ["sf", "SF Symbols"]] as const).map(([id, label]) => (
            <button key={id} type="button" aria-pressed={badgeSource === id}
              onClick={() => { if (badgeSource === id) return; setBadgeSource(id); setPage(0); setQuery(""); setGroup("all"); }}
              className="min-h-8 rounded-md border border-zinc-200 px-2 text-xs font-medium hover:bg-zinc-100 aria-pressed:border-blue-400 aria-pressed:bg-blue-50 aria-pressed:text-blue-800 dark:border-zinc-700 dark:hover:bg-zinc-800 dark:aria-pressed:bg-blue-950 dark:aria-pressed:text-blue-200">
              {t(label)}
            </button>
          ))}
        </div>
      )}
      {sfSymbols ? (
        <SfSymbolPicker selected={badge?.startsWith("sf:") ? badge.slice(3) : null} onSelect={onSfSymbol} />
      ) : <>
        <div className="relative">
          <Search className="pointer-events-none absolute left-2.5 top-1/2 size-4 -translate-y-1/2 text-zinc-500" aria-hidden />
          <input type="search" aria-label={searchLabel} placeholder={searchLabel}
            className={FIELD} value={query}
            onChange={(event) => { setQuery(event.target.value); setPage(0); }} />
        </div>
        <StickerCategoryTags label={categoryLabel} categories={[{ id: "all", label: t("All categories") }, ...categories]}
          value={group} onChange={(id) => { setGroup(id); setPage(0); }} />
        {failed ? (
          <div className="flex items-center gap-2 py-2 text-xs" role="status">
            {t("Could not load stickers.")}
            <button type="button" className="text-blue-700 underline dark:text-blue-300" onClick={() => setRetry((value) => value + 1)}>{t("Retry")}</button>
          </div>
        ) : pending ? (
          <p className="py-2 text-xs text-zinc-500" role="status">{t("Loading stickers…")}</p>
        ) : results.length ? (
          <>
            <StickerPagination count={results.length} page={currentPage} category={categories.find(({ id }) => group === id)?.label} onChange={setPage} />
            <div className={STICKER_GRID} role="group" aria-label={t("Sticker results")}>
              {results.slice(currentPage * STICKER_PAGE_SIZE, (currentPage + 1) * STICKER_PAGE_SIZE).map((item) => {
                if ("text" in item) {
                  return <button key={item.id} type="button" title={item.name} aria-label={item.name}
                    onClick={() => onEmoji(item.text)} className={STICKER_TILE + " font-emoji text-[30px] leading-none"}>{item.text}</button>;
                }
                if ("Icon" in item) {
                  return <button key={item.id} type="button" title={item.name} aria-label={item.name}
                    aria-pressed={badge === item.id} onClick={() => onBadge(item.id)} className={STICKER_TILE}>
                    <item.Icon className="size-7" aria-hidden />
                  </button>;
                }
                return <button key={item.id} type="button" title={item.name} aria-label={item.name}
                  aria-pressed={onlineUrl === item.url} onClick={() => onOnline(item.url)} className={STICKER_TILE}>
                  <CachedIconImage src={item.thumb} alt="" className="size-9 object-contain" />
                </button>;
              })}
            </div>
          </>
        ) : (
          <p className="py-2 text-xs text-zinc-500" role="status">{t("No stickers match these filters.")}</p>
        )}
      </>}
    </div>
  );
});
