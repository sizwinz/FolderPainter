import { Search, Upload, X } from "lucide-react";
import { useLanguage } from "../../lib/i18n";
import {
  EMOJI_CATEGORIES,
  STICKER_TINT_OPTIONS,
  type VectorStickerItem,
} from "./designerData";

interface StickerPickerProps {
  stickerCategory: string;
  stickerSearch: string;
  selectedEmoji: string | null;
  selectedVectorId: string | null;
  hasSticker: boolean;
  stickerScale: number;
  stickerOpacity: number;
  stickerTintHex: string | null;
  filteredEmojiCategories: typeof EMOJI_CATEGORIES;
  filteredVectorStickers: VectorStickerItem[];
  onChangeCategory: (category: string) => void;
  onChangeSearch: (search: string) => void;
  onUploadCustomSticker: () => void;
  onSelectEmoji: (emoji: string) => void;
  onSelectVectorId: (id: string) => void;
  onChangeScale: (scale: number) => void;
  onChangeOpacity: (opacity: number) => void;
  onApplyPositionPreset: (x: number, y: number) => void;
  onChangeTintHex: (hex: string | null) => void;
}

export function StickerPicker({
  stickerCategory,
  stickerSearch,
  selectedEmoji,
  selectedVectorId,
  hasSticker,
  stickerScale,
  stickerOpacity,
  stickerTintHex,
  filteredEmojiCategories,
  filteredVectorStickers,
  onChangeCategory,
  onChangeSearch,
  onUploadCustomSticker,
  onSelectEmoji,
  onSelectVectorId,
  onChangeScale,
  onChangeOpacity,
  onApplyPositionPreset,
  onChangeTintHex,
}: StickerPickerProps) {
  const { t } = useLanguage();

  return (
    <div className="space-y-3.5">
      <div className="flex items-center justify-between">
        <div>
          <h3 className="text-sm font-semibold text-zinc-900 dark:text-zinc-100">
            {t("Stickers & Emojis")}
          </h3>
          <p className="text-xs text-zinc-500">
            {t("Choose from 745 Unicode emojis, 30 vector badges, or upload your own.")}
          </p>
        </div>
        <button
          type="button"
          onClick={onUploadCustomSticker}
          className="px-2.5 py-1 text-xs font-medium text-blue-600 dark:text-blue-400 hover:bg-blue-50 dark:hover:bg-blue-950/40 rounded-lg flex items-center gap-1 transition-colors border border-blue-200 dark:border-blue-900/50 cursor-pointer"
        >
          <Upload className="w-3 h-3" />
          <span>{t("Custom Sticker")}</span>
        </button>
      </div>

      {/* Collection Dropdown & Search Bar */}
      <div className="flex items-center gap-2">
        <select
          value={stickerCategory}
          onChange={(e) => onChangeCategory(e.target.value)}
          aria-label={t("All Built-in Collections")}
          className="h-8 px-2.5 text-xs rounded-xl border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900 text-zinc-900 dark:text-zinc-100 focus:outline-hidden focus:ring-2 focus:ring-blue-500/30 cursor-pointer font-medium shrink-0 max-w-[140px]"
        >
          <option value="all">{t("All Built-in Collections")}</option>
          <option value="dev">{t("Dev & Tech Badges")}</option>
          <option value="unicode">{t("Unicode Emojis")}</option>
        </select>

        <div className="relative flex-1">
          <Search className="w-3.5 h-3.5 absolute left-3 top-1/2 -translate-y-1/2 text-zinc-400" />
          <input
            type="text"
            placeholder={t("Search stickers (e.g. cat, star, approved)...")}
            value={stickerSearch}
            onChange={(e) => onChangeSearch(e.target.value)}
            className="w-full pl-8 pr-8 py-1.5 text-xs rounded-xl border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900 text-zinc-900 dark:text-zinc-100 placeholder:text-zinc-400 focus:outline-hidden focus:ring-2 focus:ring-blue-500/30"
          />
          {stickerSearch && (
            <button
              type="button"
              onClick={() => onChangeSearch("")}
              aria-label={t("Clear search")}
              className="absolute right-2.5 top-1/2 -translate-y-1/2 text-zinc-400 hover:text-zinc-600 cursor-pointer"
            >
              <X className="w-3 h-3" />
            </button>
          )}
        </div>
      </div>

      {/* Quick Picks Bar */}
      {!stickerSearch && stickerCategory === "all" && (
        <div>
          <span className="text-[11px] font-semibold text-zinc-500 dark:text-zinc-400 uppercase tracking-wider block mb-1">
            {t("Quick Picks")}
          </span>
          <div className="flex items-center gap-1.5 overflow-x-auto pb-1 scrollbar-none">
            {[
              { emoji: "🐱", label: "Cat" },
              { emoji: "👍", label: "Thumbs Up" },
              { emoji: "❤️", label: "Heart" },
              { emoji: "⭐", label: "Star" },
              { emoji: "🚀", label: "Rocket" },
              { emoji: "🔥", label: "Fire" },
              { emoji: "🎉", label: "Party" },
              { emoji: "💼", label: "Briefcase" },
              { emoji: "📁", label: "Folder" },
            ].map((fav) => (
              <button
                key={fav.emoji}
                type="button"
                onClick={() => onSelectEmoji(fav.emoji)}
                title={t(fav.label)}
                className={`h-8 px-2 flex items-center justify-center text-base rounded-lg border transition-all cursor-pointer ${
                  selectedEmoji === fav.emoji
                    ? "border-blue-500 bg-blue-50 dark:bg-blue-950/40 scale-105"
                    : "border-zinc-200 dark:border-zinc-800 hover:bg-zinc-100 dark:hover:bg-zinc-800"
                }`}
              >
                {fav.emoji}
              </button>
            ))}
          </div>
        </div>
      )}

      {/* Scrollable Catalog Area */}
      <div className="max-h-72 overflow-y-auto space-y-4 pr-1">
        {(stickerCategory === "all" || stickerCategory === "unicode") && (
          <div className="space-y-3">
            {filteredEmojiCategories.map((cat) => (
              <div key={cat.id}>
                <span className="text-[11px] font-semibold text-zinc-500 dark:text-zinc-400 uppercase tracking-wider block mb-1">
                  {cat.name}
                </span>
                <div className="grid grid-cols-[repeat(auto-fill,minmax(34px,1fr))] gap-1">
                  {cat.emojis.map((emoji) => {
                    const isSelected = selectedEmoji === emoji;
                    return (
                      <button
                        key={emoji}
                        type="button"
                        onClick={() => onSelectEmoji(emoji)}
                        className={`h-9 flex items-center justify-center text-xl rounded-lg transition-transform hover:scale-125 cursor-pointer ${
                          isSelected
                            ? "bg-blue-100 dark:bg-blue-900/50 ring-2 ring-blue-500 scale-110"
                            : "hover:bg-zinc-100 dark:hover:bg-zinc-800"
                        }`}
                      >
                        {emoji}
                      </button>
                    );
                  })}
                </div>
              </div>
            ))}
          </div>
        )}

        {(stickerCategory === "all" || stickerCategory === "dev") &&
          filteredVectorStickers.length > 0 && (
            <div>
              <span className="text-[11px] font-semibold text-zinc-500 dark:text-zinc-400 uppercase tracking-wider block mb-1.5">
                Developer & Tech Badges
              </span>
              <div className="grid grid-cols-[repeat(auto-fill,minmax(42px,1fr))] gap-1.5">
                {filteredVectorStickers.map((item) => {
                  const IconComponent = item.icon;
                  const isSelected = selectedVectorId === item.id;
                  return (
                    <button
                      key={item.id}
                      type="button"
                      onClick={() => onSelectVectorId(item.id)}
                      title={item.name}
                      className={`p-2 rounded-xl flex flex-col items-center justify-center border transition-all cursor-pointer ${
                        isSelected
                          ? "border-blue-500 bg-blue-50 dark:bg-blue-950/40 text-blue-600 dark:text-blue-400 ring-2 ring-blue-500 shadow-xs"
                          : "border-zinc-200 dark:border-zinc-800 hover:bg-zinc-100 dark:hover:bg-zinc-800 text-zinc-700 dark:text-zinc-300"
                      }`}
                    >
                      <IconComponent className="w-5 h-5" />
                    </button>
                  );
                })}
              </div>
            </div>
          )}

        {((stickerCategory === "dev" && filteredVectorStickers.length === 0) ||
          (stickerCategory === "unicode" && filteredEmojiCategories.length === 0) ||
          (stickerCategory === "all" &&
            filteredEmojiCategories.length === 0 &&
            filteredVectorStickers.length === 0)) && (
          <div className="py-6 text-center rounded-xl border border-dashed border-zinc-200 dark:border-zinc-800 text-xs text-zinc-500 dark:text-zinc-400 space-y-2">
            <p>{t("No stickers match your search")}</p>
            {stickerSearch && (
              <button
                type="button"
                onClick={() => onChangeSearch("")}
                className="px-2.5 py-1 rounded-lg border border-zinc-200 dark:border-zinc-700 hover:bg-zinc-100 dark:hover:bg-zinc-800 text-xs font-medium cursor-pointer"
              >
                {t("Clear search")}
              </button>
            )}
          </div>
        )}
      </div>

      {/* Sticker Scale, Opacity, and Tint */}
      {hasSticker && (
        <div className="pt-3 border-t border-zinc-100 dark:border-zinc-800 space-y-3">
          <div className="grid grid-cols-1 @lg:grid-cols-2 gap-3">
            <div>
              <div className="flex justify-between text-[11px] font-medium text-zinc-600 dark:text-zinc-400 mb-1">
                <span>{t("Sticker Scale")}</span>
                <span>{Math.round(stickerScale * 100)}%</span>
              </div>
              <input
                type="range"
                min="15"
                max="100"
                value={Math.round(stickerScale * 100)}
                onChange={(e) => onChangeScale(Number(e.target.value) / 100)}
                className="w-full accent-blue-600 cursor-pointer h-1.5 bg-zinc-200 dark:bg-zinc-700 rounded-lg"
              />
            </div>

            <div>
              <div className="flex justify-between text-[11px] font-medium text-zinc-600 dark:text-zinc-400 mb-1">
                <span>{t("Opacity")}</span>
                <span>{Math.round(stickerOpacity * 100)}%</span>
              </div>
              <input
                type="range"
                min="20"
                max="100"
                value={Math.round(stickerOpacity * 100)}
                onChange={(e) => onChangeOpacity(Number(e.target.value) / 100)}
                className="w-full accent-blue-600 cursor-pointer h-1.5 bg-zinc-200 dark:bg-zinc-700 rounded-lg"
              />
            </div>
          </div>

          <div className="flex items-center gap-1.5 pt-1">
            <span className="text-[11px] font-medium text-zinc-500 shrink-0">{t("Presets:")}</span>
            {[
              { label: "Front Pocket", x: 0, y: 10 },
              { label: "Center", x: 0, y: 0 },
              { label: "Bottom Right", x: 42, y: 32 },
              { label: "Top Right", x: 42, y: -25 },
            ].map((pos) => (
              <button
                key={pos.label}
                type="button"
                onClick={() => onApplyPositionPreset(pos.x, pos.y)}
                className="px-2 py-0.5 text-[10px] font-semibold bg-zinc-100 dark:bg-zinc-800 hover:bg-zinc-200 dark:hover:bg-zinc-700 rounded text-zinc-700 dark:text-zinc-300 transition-colors cursor-pointer"
              >
                {t(pos.label)}
              </button>
            ))}
          </div>

          {selectedVectorId && (
            <div className="pt-2 border-t border-zinc-100 dark:border-zinc-800">
              <span className="text-[11px] font-medium text-zinc-600 dark:text-zinc-400 block mb-1.5">
                Vector Icon Tint
              </span>
              <div className="flex flex-wrap gap-1.5">
                {STICKER_TINT_OPTIONS.map((opt) => (
                  <button
                    key={opt.label}
                    type="button"
                    onClick={() => onChangeTintHex(opt.value)}
                    className={`px-2.5 py-1 text-[11px] font-medium rounded-lg border transition-colors flex items-center gap-1.5 cursor-pointer ${
                      stickerTintHex === opt.value
                        ? "border-blue-500 bg-blue-50 dark:bg-blue-950/40 text-blue-600 dark:text-blue-400 font-semibold"
                        : "border-zinc-200 dark:border-zinc-700 bg-zinc-50 dark:bg-zinc-800/60 text-zinc-700 dark:text-zinc-300 hover:bg-zinc-100"
                    }`}
                  >
                    {opt.value && (
                      <span
                        className="w-2.5 h-2.5 rounded-full border border-black/20"
                        style={{ backgroundColor: opt.value }}
                      />
                    )}
                    <span>{opt.label}</span>
                  </button>
                ))}
              </div>
            </div>
          )}
        </div>
      )}
    </div>
  );
}
