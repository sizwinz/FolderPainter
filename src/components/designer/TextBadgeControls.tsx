import { Bold, Italic, Trash2 } from "lucide-react";
import { buildFontFamilyCss } from "../../lib/designerPresets";
import { useLanguage } from "../../lib/i18n";

interface TextBadgeControlsProps {
  hasTextBadge: boolean;
  badgeText: string;
  badgeFont: string;
  badgeBold: boolean;
  badgeItalic: boolean;
  badgeColor: string;
  badgeScale: number;
  badgeOffsetX: number;
  badgeOffsetY: number;
  fontSearch: string;
  fontsUnavailable: boolean;
  filteredFonts: string[];
  onClearText: () => void;
  onChangeText: (text: string) => void;
  onToggleBold: () => void;
  onToggleItalic: () => void;
  onChangeScale: (scale: number) => void;
  onChangeColor: (color: string) => void;
  onChangeOffsetX: (x: number) => void;
  onChangeOffsetY: (y: number) => void;
  onChangeFontSearch: (search: string) => void;
  onSelectFont: (font: string) => void;
}

export function TextBadgeControls({
  hasTextBadge,
  badgeText,
  badgeFont,
  badgeBold,
  badgeItalic,
  badgeColor,
  badgeScale,
  badgeOffsetX,
  badgeOffsetY,
  fontSearch,
  fontsUnavailable,
  filteredFonts,
  onClearText,
  onChangeText,
  onToggleBold,
  onToggleItalic,
  onChangeScale,
  onChangeColor,
  onChangeOffsetX,
  onChangeOffsetY,
  onChangeFontSearch,
  onSelectFont,
}: TextBadgeControlsProps) {
  const { t } = useLanguage();

  return (
    <div className="space-y-4">
      <div className="flex items-center justify-between">
        <div>
          <h3 className="text-sm font-semibold text-zinc-900 dark:text-zinc-100">
            {t("Text & Badge")}
          </h3>
          <p className="text-xs text-zinc-500">{t("Type text or badge label")}</p>
        </div>
        {hasTextBadge && (
          <button
            type="button"
            onClick={onClearText}
            className="px-2.5 py-1 text-xs font-medium text-red-600 hover:bg-red-50 dark:hover:bg-red-950/40 rounded-lg flex items-center gap-1 cursor-pointer"
          >
            <Trash2 className="w-3 h-3" />
            <span>{t("Remove text")}</span>
          </button>
        )}
      </div>

      <div className="space-y-2">
        <div className="flex items-center justify-between gap-2">
          <label htmlFor="designer-badge-text" className="text-xs font-medium">
            {t("Text & emoji")}
          </label>
          <div className="flex items-center gap-1">
            <button
              type="button"
              aria-pressed={badgeBold}
              aria-label={t("Bold")}
              onClick={onToggleBold}
              className={`p-1.5 rounded-lg border cursor-pointer ${
                badgeBold
                  ? "border-blue-500 bg-blue-50 dark:bg-blue-950/40 text-blue-600"
                  : "border-zinc-200 dark:border-zinc-700 text-zinc-600 dark:text-zinc-300"
              }`}
            >
              <Bold className="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              aria-pressed={badgeItalic}
              aria-label={t("Italic")}
              onClick={onToggleItalic}
              className={`p-1.5 rounded-lg border cursor-pointer ${
                badgeItalic
                  ? "border-blue-500 bg-blue-50 dark:bg-blue-950/40 text-blue-600"
                  : "border-zinc-200 dark:border-zinc-700 text-zinc-600 dark:text-zinc-300"
              }`}
            >
              <Italic className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>

        <input
          id="designer-badge-text"
          type="text"
          value={badgeText}
          onChange={(e) => onChangeText(e.target.value)}
          placeholder={t("e.g. WORK, v2.0, 2026")}
          className="w-full px-3 py-2 text-sm rounded-xl border border-zinc-200 dark:border-zinc-700 bg-zinc-50 dark:bg-zinc-950 select-text"
        />
      </div>

      <div className="grid grid-cols-1 @lg:grid-cols-2 gap-3">
        <div>
          <div className="flex justify-between text-[11px] font-medium text-zinc-600 dark:text-zinc-400 mb-1">
            <span>{t("Badge scale")}</span>
            <span>{badgeScale}px</span>
          </div>
          <input
            type="range"
            min="14"
            max="76"
            value={badgeScale}
            onChange={(e) => onChangeScale(Number(e.target.value))}
            className="w-full accent-blue-600 cursor-pointer h-1.5 bg-zinc-200 dark:bg-zinc-700 rounded-lg"
          />
        </div>

        <div>
          <span className="block text-[11px] font-medium text-zinc-600 dark:text-zinc-400 mb-1">
            {t("Text color")}
          </span>
          <div className="flex items-center gap-1.5 flex-wrap">
            {["#FFFFFF", "#18181B", "#FACC15", "#60A5FA", "#F87171", "#34D399"].map((c) => (
              <button
                key={c}
                type="button"
                onClick={() => onChangeColor(c)}
                aria-label={c}
                className={`w-6 h-6 rounded-md border cursor-pointer ${
                  badgeColor.toUpperCase() === c
                    ? "ring-2 ring-blue-500 border-blue-600"
                    : "border-black/20 dark:border-white/20"
                }`}
                style={{ backgroundColor: c }}
              />
            ))}
            <input
              type="color"
              value={badgeColor}
              onChange={(e) => onChangeColor(e.target.value)}
              aria-label={t("Text color")}
              className="w-6 h-6 rounded cursor-pointer border-0 p-0 bg-transparent"
            />
          </div>
        </div>

        <div>
          <div className="flex justify-between text-[11px] font-medium text-zinc-600 dark:text-zinc-400 mb-1">
            <span>{t("Position X")}</span>
            <span>{badgeOffsetX}px</span>
          </div>
          <input
            type="range"
            min="-90"
            max="90"
            value={badgeOffsetX}
            onChange={(e) => onChangeOffsetX(Number(e.target.value))}
            className="w-full accent-blue-600 cursor-pointer h-1.5 bg-zinc-200 dark:bg-zinc-700 rounded-lg"
          />
        </div>

        <div>
          <div className="flex justify-between text-[11px] font-medium text-zinc-600 dark:text-zinc-400 mb-1">
            <span>{t("Position Y")}</span>
            <span>{badgeOffsetY}px</span>
          </div>
          <input
            type="range"
            min="-70"
            max="70"
            value={badgeOffsetY}
            onChange={(e) => onChangeOffsetY(Number(e.target.value))}
            className="w-full accent-blue-600 cursor-pointer h-1.5 bg-zinc-200 dark:bg-zinc-700 rounded-lg"
          />
        </div>
      </div>

      <div className="space-y-2 pt-2 border-t border-zinc-100 dark:border-zinc-800">
        <div className="flex items-center justify-between gap-2">
          <span className="text-xs font-medium">{t("Search fonts")}</span>
          <input
            type="text"
            value={fontSearch}
            onChange={(e) => onChangeFontSearch(e.target.value)}
            placeholder={t("Search fonts")}
            className="w-44 px-2 py-1 text-xs rounded-lg border border-zinc-200 dark:border-zinc-700 bg-zinc-50 dark:bg-zinc-950"
          />
        </div>
        {fontsUnavailable && (
          <p className="text-[11px] text-zinc-500">
            {t("Installed fonts are unavailable. Your system default is still available.")}
          </p>
        )}
        <div className="max-h-40 overflow-y-auto grid grid-cols-[repeat(auto-fill,minmax(120px,1fr))] gap-1.5 pr-1">
          {filteredFonts.map((f) => {
            const label = f || t("System default");
            const active = badgeFont === f;
            return (
              <button
                key={label}
                type="button"
                onClick={() => onSelectFont(f)}
                className={`px-2 py-1.5 rounded-lg border text-left truncate text-xs cursor-pointer ${
                  active
                    ? "border-blue-500 bg-blue-50 dark:bg-blue-950/40 text-blue-700 dark:text-blue-300 font-semibold"
                    : "border-zinc-200 dark:border-zinc-800 hover:bg-zinc-100 dark:hover:bg-zinc-800"
                }`}
                style={{ fontFamily: buildFontFamilyCss(f) }}
              >
                {label}
              </button>
            );
          })}
          {filteredFonts.length === 0 && (
            <p className="col-span-full text-xs text-zinc-500">{t("No fonts match your search.")}</p>
          )}
        </div>
      </div>
    </div>
  );
}
