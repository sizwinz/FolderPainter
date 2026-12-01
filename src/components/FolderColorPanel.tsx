import { useId, useRef, useState, type CSSProperties } from "react";
import { Minus, Plus } from "lucide-react";
import { colorKey, DEFAULT_FOLDER_COLORS, folderColorHex, isFolderColor, type FolderColor } from "../lib/folderColors";
import { useLanguage } from "../lib/i18n";

const CUSTOM_COLORS_KEY = "folderpainter.designer.customColors";
const SWATCH = "grid size-8 shrink-0 place-items-center rounded-full border border-black/15 dark:border-white/25";
const SELECTABLE = SWATCH + " aria-pressed:outline-2 aria-pressed:outline-offset-2 aria-pressed:outline-blue-600 dark:aria-pressed:outline-blue-400";
const HUE_TRACK = "linear-gradient(to right, " +
  [0, 60, 120, 180, 240, 300, 360].map((hue) => folderColorHex({ hue, sat: 100, lit: 50 })).join(", ") + ")";

function readCustomColors(): FolderColor[] {
  try {
    const stored: unknown = JSON.parse(localStorage.getItem(CUSTOM_COLORS_KEY) ?? "[]");
    if (!Array.isArray(stored)) return [];
    return [...new Map(stored.filter(isFolderColor).map((color) => [colorKey(color), color])).values()];
  } catch {
    return [];
  }
}

export function FolderColorPanel({ className, color, onChange, flat = false }: {
  className: string;
  color: FolderColor;
  flat?: boolean;
  onChange: (next: FolderColor) => void;
}) {
  const { t } = useLanguage();
  const sectionId = useId();
  const renderHex = (value: FolderColor) => folderColorHex(value, flat);
  const [saved, setSaved] = useState(readCustomColors);
  const [error, setError] = useState(false);
  const addButton = useRef<HTMLButtonElement>(null);
  const currentKey = colorKey(color);
  const currentHex = renderHex(color);
  const alreadySaved = saved.some((custom) => colorKey(custom) === currentKey);

  function saveColors(next: FolderColor[]) {
    try {
      localStorage.setItem(CUSTOM_COLORS_KEY, JSON.stringify(next));
      setSaved(next);
      setError(false);
      return true;
    } catch {
      setError(true);
      return false;
    }
  }

  const sliders = [
    { key: "hue", label: "Hue", max: 360, unit: "°", track: HUE_TRACK },
    { key: "sat", label: "Saturation", max: 100, unit: "%",
      track: "linear-gradient(to right, " +
        Array.from({ length: 11 }, (_, step) => renderHex({ ...color, sat: step * 10 })).join(", ") + ")" },
    { key: "lit", label: "Lightness", max: 100, unit: "%",
      track: "linear-gradient(to right, " +
        Array.from({ length: 11 }, (_, step) => renderHex({ ...color, lit: step * 10 })).join(", ") + ")" },
  ] as const;

  return (
    <section className={className} aria-labelledby={sectionId}>
      <div className={"flex flex-wrap items-center gap-2 " + (flat ? "justify-end" : "justify-between")}>
        <h2 id={sectionId} className={flat ? "sr-only" : "text-sm font-semibold"}>{t(flat ? "Color" : "Folder color")}</h2>
        <span className="inline-flex select-text items-center gap-1.5 rounded-md border border-zinc-200 px-2 py-1 font-mono text-xs text-zinc-700 dark:border-zinc-700 dark:text-zinc-200">
          <span aria-hidden className="size-3 rounded-full border border-black/20 dark:border-white/25" style={{ backgroundColor: currentHex }} />
          {currentHex}
        </span>
      </div>
      <div className="@container space-y-1.5" role="group" aria-labelledby={sectionId + "-default-folder-colors"}>
        <h3 id={sectionId + "-default-folder-colors"} className="text-xs font-medium text-zinc-700 dark:text-zinc-300">{t("Default colors")}</h3>
        <div className="grid w-fit grid-cols-4 gap-2 @min-[14.5rem]:grid-cols-6 @min-[29.5rem]:grid-cols-12">
          {DEFAULT_FOLDER_COLORS.map((preset) => (
            <button key={preset.name} type="button" aria-label={t(preset.name)}
              title={`${t(preset.name)} · ${renderHex(preset)}`}
              aria-pressed={colorKey(preset) === currentKey}
              onClick={() => onChange(preset)} className={SELECTABLE}
              style={{ backgroundColor: renderHex(preset) }} />
          ))}
        </div>
      </div>
      <div className="space-y-1.5" role="group" aria-labelledby={sectionId + "-custom-folder-colors"}>
        <h3 id={sectionId + "-custom-folder-colors"} className="text-xs font-medium text-zinc-700 dark:text-zinc-300">{t("Custom colors")}</h3>
        <div className="flex flex-wrap gap-2">
          {saved.map((custom) => {
            const key = colorKey(custom);
            const hex = renderHex(custom);
            const choose = t("Select custom color {color}", { color: hex });
            const remove = t("Remove custom color {color}", { color: hex });
            return (
              <div key={key} className="group relative">
                <button type="button" aria-label={choose} title={hex} aria-pressed={key === currentKey}
                  onClick={() => onChange(custom)} className={SELECTABLE} style={{ backgroundColor: hex }} />
                <button type="button" aria-label={remove} title={remove}
                  onClick={() => { if (saveColors(saved.filter((value) => colorKey(value) !== key))) addButton.current?.focus(); }}
                  className="pointer-events-none absolute -top-1 -right-1 grid size-5 place-items-center rounded-full border border-zinc-300 bg-white text-zinc-800 opacity-0 shadow-sm hover:border-rose-500 hover:text-rose-700 focus-visible:pointer-events-auto focus-visible:opacity-100 group-hover:pointer-events-auto group-hover:opacity-100 group-focus-within:pointer-events-auto group-focus-within:opacity-100 dark:border-zinc-600 dark:bg-zinc-900 dark:text-zinc-100 dark:hover:border-rose-400 dark:hover:text-rose-300 [@media(hover:none)]:pointer-events-auto [@media(hover:none)]:opacity-100">
                  <Minus className="size-3" aria-hidden />
                </button>
              </div>
            );
          })}
          <button ref={addButton} type="button" aria-label={t("Save current color")}
            title={t(alreadySaved ? "Current color is already saved" : "Save current color")}
            aria-disabled={alreadySaved}
            onClick={() => {
              if (!alreadySaved) {
                const { hue, sat, lit } = color;
                saveColors([...saved, { hue, sat, lit }]);
              }
            }}
            className={SWATCH + " border-dashed text-zinc-700 hover:border-blue-500 hover:bg-blue-50 hover:text-blue-800 aria-disabled:opacity-50 dark:text-zinc-200 dark:hover:border-blue-400 dark:hover:bg-blue-950 dark:hover:text-blue-200"}>
            <Plus className="size-4" aria-hidden />
          </button>
        </div>
        {error && <p role="alert" className="text-xs text-rose-700 dark:text-rose-300">{t("Could not save custom colors.")}</p>}
      </div>
      <div className="space-y-1.5 border-t border-zinc-200 pt-2.5 dark:border-zinc-800">
        {sliders.map(({ key, label, max, unit, track }) => (
          <label key={key} className="block text-xs font-medium">
            <span className="flex items-baseline justify-between gap-2">
              {t(label)} <span className="tabular-nums text-zinc-600 dark:text-zinc-400" aria-hidden>{color[key]}{unit}</span>
            </span>
            <input type="range" min="0" max={max} value={color[key]} aria-valuetext={`${color[key]}${unit}`}
              className="folder-color-range"
              style={{ "--folder-color-track": track, "--folder-color-thumb": currentHex } as CSSProperties}
              onChange={(event) => onChange({ ...color, [key]: event.currentTarget.valueAsNumber })} />
          </label>
        ))}
      </div>
    </section>
  );
}
