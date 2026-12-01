import { useDeferredValue, useState, type FormEvent } from "react";
import { Bold, Italic } from "lucide-react";
import type { TextStyle } from "../lib/designerCanvas";
import { useLanguage } from "../lib/i18n";
import { RESULTS_PANE, StickerSearch, useStickerWindow } from "./StickerResults";

const STYLE_BUTTON = "grid size-8 place-items-center rounded-md border border-zinc-300 hover:bg-zinc-100 aria-pressed:border-blue-600 aria-pressed:bg-blue-50 dark:border-zinc-700 dark:hover:bg-zinc-800 dark:aria-pressed:bg-blue-950";

export function StickerTextEditor({ value, onText, onSelect, style, onStyle, fonts, fontsUnavailable }: {
  value: string;
  onText: (input: HTMLTextAreaElement) => void;
  onSelect: (input: HTMLTextAreaElement) => void;
  style: TextStyle;
  onStyle: (value: Partial<TextStyle>) => void;
  fonts: string[];
  fontsUnavailable: boolean;
}) {
  const { t } = useLanguage();
  const [query, setQuery] = useState("");
  const term = useDeferredValue(query.trim().toLowerCase());
  const choices = ["", ...fonts].filter((font) => (font || t("System default")).toLowerCase().includes(term));
  const virtual = useStickerWindow(choices.length, term, 118, 74);
  const sample = value.trim() || "Aa 123";
  const rememberSelection = (event: FormEvent<HTMLTextAreaElement>) => onSelect(event.currentTarget);
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2.5">
      <div className="space-y-1.5">
        <div className="flex items-center justify-between gap-2">
          <label htmlFor="sticker-text" className="text-xs font-semibold">{t("Text & emoji")}</label>
          <div className="flex items-center gap-1.5" role="group" aria-label={t("Text styling")}>
            <button type="button" className={STYLE_BUTTON} aria-label={t("Bold")} title={t("Bold")}
              aria-pressed={style.bold} onClick={() => onStyle({ bold: !style.bold })}><Bold className="size-4" aria-hidden /></button>
            <button type="button" className={STYLE_BUTTON} aria-label={t("Italic")} title={t("Italic")}
              aria-pressed={style.italic} onClick={() => onStyle({ italic: !style.italic })}><Italic className="size-4" aria-hidden /></button>
          </div>
        </div>
        <textarea id="sticker-text" rows={2} dir="auto" value={value} placeholder={t("Type text or emoji")}
          className="block w-full resize-none select-text rounded-md border border-zinc-300 bg-white px-2.5 py-2 text-sm dark:border-zinc-700 dark:bg-zinc-900"
          onSelect={rememberSelection} onBlur={rememberSelection} onChange={(event) => onText(event.currentTarget)} />
      </div>
      <StickerSearch label={t("Search fonts")} value={query} onChange={setQuery} />
      {fontsUnavailable && <p className="text-xs text-zinc-600 dark:text-zinc-400">{t("Installed fonts are unavailable. Your system default is still available.")}</p>}
      <div ref={virtual.ref} className={RESULTS_PANE} data-testid="sticker-scroll">
        {choices.length ? (
          <div className="grid content-start" style={virtual.gridStyle} role="group" aria-label={t("Font previews")}>
            {choices.slice(virtual.start, virtual.end).map((font) => {
              const title = font || t("System default");
              return (
                <button key={font} type="button" aria-pressed={style.font === font} aria-label={title} title={title}
                  className="grid min-w-0 content-center gap-1 rounded-md border border-zinc-200 px-2 text-left hover:border-blue-500 aria-pressed:border-blue-500 aria-pressed:bg-blue-50 dark:border-zinc-700 dark:aria-pressed:border-blue-500 dark:aria-pressed:bg-blue-950"
                  onClick={() => onStyle({ font })}>
                  <span className="truncate text-xl" aria-hidden dir="auto" style={{
                    fontFamily: (font ? JSON.stringify(font) + ", " : "") + '"Segoe UI", "Segoe UI Emoji", sans-serif',
                    fontWeight: style.bold ? 700 : 400, fontStyle: style.italic ? "italic" : "normal",
                  }}>{sample}</span>
                  <span className="truncate text-xs text-zinc-600 dark:text-zinc-300">{title}</span>
                </button>
              );
            })}
          </div>
        ) : <p role="status" className="text-xs text-zinc-600 dark:text-zinc-400">{t("No fonts match your search.")}</p>}
      </div>
    </div>
  );
}
