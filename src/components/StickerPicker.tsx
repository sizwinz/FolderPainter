import { memo, useDeferredValue, useEffect, useMemo, useState, type ReactNode } from "react";
import { Globe, Shapes, Smile, Type } from "lucide-react";
import { useLanguage } from "../lib/i18n";
import { BADGES, BADGE_CATEGORIES } from "../lib/designerAssets";
import { zh } from "../lib/zh";
import { fetchStickers } from "../lib/invoke";
import type { IconItem } from "../lib/types";
import type { SfSymbolSelection } from "../lib/sfSymbols";
import { CachedIconImage } from "./CachedIconImage";
import { SfSymbolPicker } from "./SfSymbolPicker";
import { StickerCategoryTags } from "./StickerCategoryTags";
import { RESULTS_PANE, STICKER_TILE, StickerSearch, useStickerWindow } from "./StickerResults";

const GROUPS = [
  [0, "Smileys & Emotion", "smileys-emotion"], [1, "People & Body", "people-body"],
  [3, "Animals & Nature", "animals-nature"], [4, "Food & Drink", "food-drink"],
  [5, "Travel & Places", "travel-places"], [6, "Activities", "activities"],
  [7, "Objects", "objects"], [8, "Symbols", "symbols"], [9, "Flags", "flags"],
] as const;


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
  { id: "text", label: "Text", Icon: Type },
] as const;

export const StickerPicker = memo(function StickerPicker({
  badge, emoji, onlineUrl, onEmoji, onBadge, onSfSymbol, onOnline, textEditor,
}: {
  badge: string | null;
  emoji: string | null;
  onlineUrl: string | null;
  onEmoji: (id: string, value: string) => void;
  onBadge: (id: string) => void;
  onSfSymbol: (symbol: SfSymbolSelection) => void;
  onOnline: (url: string) => void;
  textEditor: ReactNode;
}) {
  const { t, language } = useLanguage();
  const [mode, setMode] = useState<(typeof OPTIONS)[number]["id"]>("emoji");
  const [badgeSource, setBadgeSource] = useState<"builtin" | "sf">("builtin");
  const sfSymbols = mode === "badges" && badgeSource === "sf";
  const filterKey = sfSymbols ? "sf" : mode;
  const [filters, setFilters] = useState<Partial<Record<typeof filterKey, { query: string; group: string }>>>({});
  const { query, group } = filters[filterKey] ?? { query: "", group: "all" };
  const setQuery = (next: string) => setFilters((values) => ({ ...values, [filterKey]: { query: next, group } }));
  const setGroup = (next: string) => setFilters((values) => ({ ...values, [filterKey]: { query, group: next } }));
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
    if (mode !== "online") return [];
    return (online ?? []).filter((item) => {
      if (group !== "all" && item.collectionId !== group) return false;
      return matches([item.name, ...(item.tags ?? [])].join(" ").toLowerCase());
    }).flatMap((item) => {
      const thumb = item.assets.find((asset) => asset.size === 128) ?? item.assets[0];
      const full = item.assets.find((asset) => asset.size === 256) ?? thumb;
      return thumb && full ? [{ id: item.id, name: item.name, thumb: thumb.url, url: full.url }] : [];
    });
  }, [mode, emojis, online, group, deferredQuery, t, language]);

  const window = useStickerWindow(results.length, JSON.stringify([mode, badgeSource, group, deferredQuery]));
  const pending = mode === "emoji" ? !emojis : mode === "online" && !online;
  const categoryLabel = t(mode === "badges" ? "Badge category" : "Sticker category");
  const searchLabel = t({ emoji: "Search emoji", badges: "Search badges", online: "Search stickers", text: "Search fonts" }[mode]);
  const categories = mode === "badges"
    ? Object.entries(BADGE_CATEGORIES).map(([id, label]) => ({ id, label: t(label) }))
    : GROUPS.map(([id, label, onlineId]) => ({
      id: mode === "online" ? onlineId : String(id), label: t(label), iconId: onlineId,
    }));

  const badgeLibrary = mode === "badges" && (
    <select aria-label={t("Badge library")} value={badgeSource}
      className="max-w-[46%] truncate border-l border-zinc-300 bg-white py-1 pl-2 text-xs @max-[520px]:w-full @max-[520px]:max-w-none @max-[520px]:border-t @max-[520px]:border-l-0 @max-[520px]:pl-0 dark:border-zinc-700 dark:bg-zinc-900"
      onChange={(event) => {
        setBadgeSource(event.target.value === "sf" ? "sf" : "builtin");
      }}>
      <option value="builtin">{t("Built-in badges")}</option>
      <option value="sf">{t("SF Symbols")}</option>
    </select>
  );

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2.5 [@media(max-height:560px)]:gap-2">
      <div className="grid shrink-0 grid-cols-4 gap-1 rounded-lg bg-zinc-100 p-1 dark:bg-zinc-900" role="group" aria-label={t("Sticker source")}>
        {OPTIONS.map(({ id, label, Icon }) => (
          <button key={id} type="button" aria-pressed={mode === id} aria-label={t(label)} title={t(label)}
            onClick={() => setMode(id)}
            className="flex min-h-8 min-w-0 items-center justify-center gap-1 whitespace-nowrap rounded-md text-xs font-medium text-zinc-600 hover:text-zinc-950 aria-pressed:bg-white aria-pressed:text-zinc-950 aria-pressed:shadow-sm dark:text-zinc-400 dark:hover:text-white dark:aria-pressed:bg-zinc-800 dark:aria-pressed:text-white">
            <Icon className="hidden size-3.5 shrink-0 @max-[520px]:block @min-[640px]:block" aria-hidden />
            {id === "online" ? <>
              <span className="hidden @min-[520px]:inline @min-[640px]:hidden">{t("Online")}</span>
              <span className="hidden @min-[640px]:inline">{t(label)}</span>
            </> : <span className="@max-[520px]:hidden">{t(label)}</span>}
          </button>
        ))}
      </div>
      {mode === "text" ? textEditor : sfSymbols ? (
        <SfSymbolPicker selected={badge?.startsWith("sf:") ? badge.slice(3) : null} onSelect={onSfSymbol}
          searchTrailing={badgeLibrary} query={query} category={group} onQuery={setQuery} onCategory={setGroup} />
      ) : <>
        <StickerSearch label={searchLabel} placeholder={mode === "badges" ? t("Search") : searchLabel} value={query} onChange={setQuery} trailing={badgeLibrary} />
        <StickerCategoryTags label={categoryLabel} categories={[{ id: "all", label: t("All categories") }, ...categories]}
          value={group} onChange={setGroup} />
        <div ref={window.ref} className={RESULTS_PANE} data-testid="sticker-scroll">
          {failed ? (
            <div className="flex items-center gap-2 py-2 text-xs" role="status">
              {t("Could not load stickers.")}
              <button type="button" className="text-blue-700 underline dark:text-blue-300" onClick={() => setRetry((value) => value + 1)}>{t("Retry")}</button>
            </div>
          ) : pending ? (
            <p className="py-2 text-xs text-zinc-500" role="status">{t("Loading stickers…")}</p>
          ) : results.length ? (
            <div className="grid content-start" style={window.gridStyle} role="group" aria-label={t("Sticker results")}>
              {results.slice(window.start, window.end).map((item) => {
                if ("text" in item) {
                  return <button key={item.id} type="button" title={item.name} aria-label={item.name}
                    aria-pressed={emoji === item.id} onClick={() => onEmoji(item.id, item.text)} className={STICKER_TILE + " font-emoji text-[30px] leading-none"}>{item.text}</button>;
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
          ) : (
            <p className="py-2 text-xs text-zinc-500" role="status">{t("No stickers match these filters.")}</p>
          )}
        </div>
      </>}
    </div>
  );
});
