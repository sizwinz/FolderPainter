import React, { useCallback, useEffect, useMemo, useState } from "react";
import { BookmarkPlus, Check, Loader2, Palette, RotateCcw, Trash2 } from "lucide-react";
import {
  generateColorIcon,
  libraryCreateCollection,
  libraryDeleteIcons,
  libraryListCollections,
  libraryQueryIcons,
  librarySaveColorIcon,
} from "../lib/invoke";
import { useLanguage } from "../lib/i18n";
import { WindowsFolderIcon } from "./IconGrid";
import { serializeSolidColorDesignDoc } from "../lib/designerPresets";
import {
  clampByte,
  hexToRgb,
  hslToHex,
  hslToRgb,
  normalizeHex,
  rgbToHex,
  rgbToHsl,
} from "../lib/colorUtils";
import type { LibraryCollection, LibraryIconView, StagedDesignMeta } from "../lib/types";
import type { StatusMessage } from "../hooks/useFolderIcon";

interface ColorWheelProps {
  onSelectIcon: (
    iconPath: string,
    previewUrl: string,
    hex: string,
    designMeta?: StagedDesignMeta | null
  ) => void;
  syncedHsl?: { hue: number; saturation: number; lightness: number } | null;
  onSavedToLibrary?: (
    iconPath: string,
    previewUrl: string,
    hex: string,
    designMeta?: StagedDesignMeta | null
  ) => void;
  onShowStatus?: (msg: StatusMessage) => void;
  refreshToken?: number;
}

const DEFAULT_HUE = 44;
const DEFAULT_SAT = 100;
const DEFAULT_LIT = 73;
const SAVED_COLORS_COLLECTION_NAME = "Saved Colors";

export const ColorWheel: React.FC<ColorWheelProps> = ({
  onSelectIcon,
  syncedHsl,
  onSavedToLibrary,
  onShowStatus,
  refreshToken = 0,
}) => {
  const { t } = useLanguage();
  const [hue, setHue] = useState(DEFAULT_HUE);
  const [saturation, setSaturation] = useState(DEFAULT_SAT);
  const [lightness, setLightness] = useState(DEFAULT_LIT);
  const [hexDraft, setHexDraft] = useState("#FFDA73");
  const [isEditingHex, setIsEditingHex] = useState(false);
  const [rgbDraft, setRgbDraft] = useState<{ r: string; g: string; b: string } | null>(null);
  const [colorName, setColorName] = useState("");
  const [collections, setCollections] = useState<LibraryCollection[]>([]);
  const [selectedCollectionId, setSelectedCollectionId] = useState<string>("");
  const [savedColors, setSavedColors] = useState<LibraryIconView[]>([]);
  const [isGenerating, setIsGenerating] = useState(false);

  const isDefaultWindows =
    Math.abs(hue - DEFAULT_HUE) <= 2 &&
    saturation >= 94 &&
    Math.abs(lightness - DEFAULT_LIT) <= 2;

  const hexColor = useMemo(
    () => (isDefaultWindows ? "#FFDA73" : hslToHex(hue, saturation, lightness)),
    [hue, saturation, lightness, isDefaultWindows]
  );

  const rgb = useMemo(() => hslToRgb(hue, saturation, lightness), [hue, saturation, lightness]);

  useEffect(() => {
    if (!isEditingHex) {
      setHexDraft(hexColor);
    }
  }, [hexColor, isEditingHex]);

  useEffect(() => {
    if (!syncedHsl) return;
    setHue(Math.round(syncedHsl.hue * 10) / 10);
    setSaturation(Math.round(syncedHsl.saturation * 1000) / 10);
    setLightness(Math.round(syncedHsl.lightness * 1000) / 10);
  }, [syncedHsl]);

  const loadSavedColors = useCallback(async () => {
    try {
      const [cols, icons] = await Promise.all([
        libraryListCollections(),
        libraryQueryIcons({ source_type: "generated_color", sort_by: "created_desc" }),
      ]);
      const safeCols = Array.isArray(cols) ? cols : [];
      const safeIcons = Array.isArray(icons) ? icons : [];
      setCollections(safeCols);
      setSavedColors(safeIcons);
      setSelectedCollectionId((prev) => {
        if (prev && safeCols.some((c) => c.id === prev)) return prev;
        const defaultCol = safeCols.find(
          (c) => c.name.toLowerCase() === SAVED_COLORS_COLLECTION_NAME.toLowerCase()
        );
        return defaultCol?.id ?? "";
      });
    } catch {
      // Non-fatal in standalone test mounts
    }
  }, []);

  useEffect(() => {
    void loadSavedColors();
  }, [loadSavedColors, refreshToken]);

  const applyRgb = (nextR: number, nextG: number, nextB: number) => {
    const r = clampByte(nextR);
    const g = clampByte(nextG);
    const b = clampByte(nextB);
    const nextHsl = rgbToHsl(r, g, b);
    setHue(nextHsl.hue);
    setSaturation(nextHsl.saturation);
    setLightness(nextHsl.lightness);
    setHexDraft(rgbToHex(r, g, b));
  };

  const handleRgbInputChange = (channel: "r" | "g" | "b", raw: string) => {
    const baseDraft = rgbDraft ?? {
      r: String(rgb.r),
      g: String(rgb.g),
      b: String(rgb.b),
    };
    const nextDraft = { ...baseDraft, [channel]: raw };
    setRgbDraft(nextDraft);
    const trimmed = raw.trim();
    if (trimmed === "") return;
    const parsed = Number(trimmed);
    if (!Number.isFinite(parsed)) return;
    const r = channel === "r" ? parsed : Number(nextDraft.r || rgb.r);
    const g = channel === "g" ? parsed : Number(nextDraft.g || rgb.g);
    const b = channel === "b" ? parsed : Number(nextDraft.b || rgb.b);
    applyRgb(r, g, b);
  };

  const handleHexChange = (raw: string) => {
    setHexDraft(raw);
    const clean = raw.trim().replace(/^#/, "");
    if (/^[0-9a-fA-F]{6}$/.test(clean)) {
      const parsedRgb = hexToRgb(clean);
      if (parsedRgb) {
        const nextHsl = rgbToHsl(parsedRgb.r, parsedRgb.g, parsedRgb.b);
        setHue(nextHsl.hue);
        setSaturation(nextHsl.saturation);
        setLightness(nextHsl.lightness);
      }
    }
  };

  const handleHexBlur = () => {
    setIsEditingHex(false);
    const parsedRgb = hexToRgb(hexDraft);
    if (parsedRgb) {
      const nextHsl = rgbToHsl(parsedRgb.r, parsedRgb.g, parsedRgb.b);
      setHue(nextHsl.hue);
      setSaturation(nextHsl.saturation);
      setLightness(nextHsl.lightness);
      setHexDraft(normalizeHex(hexDraft) ?? hexColor);
    } else {
      setHexDraft(hexColor);
    }
  };

  const handleReset = () => {
    setHue(DEFAULT_HUE);
    setSaturation(DEFAULT_SAT);
    setLightness(DEFAULT_LIT);
    setIsEditingHex(false);
    setRgbDraft(null);
    setHexDraft("#FFDA73");
  };

  const handleGenerate = async () => {
    setIsGenerating(true);
    try {
      const result = await generateColorIcon(
        hue,
        saturation / 100,
        lightness / 100
      );
      onSelectIcon(result.icon_path, result.preview_data_url, hexColor, {
        designJson: serializeSolidColorDesignDoc(hue, saturation / 100, lightness / 100),
        sourceIconId: null,
      });
    } catch (err: unknown) {
      onShowStatus?.({
        text: typeof err === "string" ? err : "Could not generate color icon.",
        type: "error",
      });
    } finally {
      setIsGenerating(false);
    }
  };

  const handleSaveCustomToLibrary = async () => {
    setIsGenerating(true);
    try {
      let targetColId = selectedCollectionId || null;
      if (!targetColId) {
        const existing = collections.find(
          (c) => c.name.toLowerCase() === SAVED_COLORS_COLLECTION_NAME.toLowerCase()
        );
        if (existing) {
          targetColId = existing.id;
        } else {
          const created = await libraryCreateCollection(
            SAVED_COLORS_COLLECTION_NAME,
            "Custom HEX and RGB folder colors"
          );
          targetColId = created.id;
          setSelectedCollectionId(created.id);
        }
      }

      const displayName = colorName.trim() || `Custom ${hexColor}`;
      const outcome = await librarySaveColorIcon(
        displayName,
        hue,
        saturation / 100,
        lightness / 100,
        "generated_color",
        targetColId
      );
      setColorName("");
      await loadSavedColors();
      onSavedToLibrary?.(
        outcome.icon.file_path,
        outcome.icon.preview_data_url || "",
        hexColor,
        {
          designJson:
            outcome.icon.design_json ||
            serializeSolidColorDesignDoc(hue, saturation / 100, lightness / 100),
          sourceIconId: outcome.icon.id,
        }
      );
      onShowStatus?.({
        text: t('Saved "{name}" to My Icons.', { name: outcome.icon.display_name }),
        type: "success",
      });
    } catch (err: unknown) {
      onShowStatus?.({
        text: typeof err === "string" ? err : "Could not save color icon.",
        type: "error",
      });
    } finally {
      setIsGenerating(false);
    }
  };

  const handleUseSavedColor = (icon: LibraryIconView) => {
    let resolvedHex = hexColor;
    if (icon.design_json) {
      try {
        const parsed = JSON.parse(icon.design_json) as {
          hue?: number;
          saturation?: number;
          lightness?: number;
        };
        if (
          typeof parsed.hue === "number" &&
          typeof parsed.saturation === "number" &&
          typeof parsed.lightness === "number"
        ) {
          setHue(Math.round(parsed.hue * 10) / 10);
          setSaturation(Math.round(parsed.saturation * 1000) / 10);
          setLightness(Math.round(parsed.lightness * 1000) / 10);
          resolvedHex = hslToHex(parsed.hue, parsed.saturation * 100, parsed.lightness * 100);
        }
      } catch {
        // Use preview directly
      }
    }
    onSelectIcon(
      icon.file_path,
      icon.preview_data_url || "",
      resolvedHex,
      icon.design_json
        ? {
            designJson: icon.design_json,
            sourceIconId: icon.id,
          }
        : null
    );
  };

  const handleDeleteSavedColor = async (iconId: string) => {
    try {
      await libraryDeleteIcons([iconId], false);
      await loadSavedColors();
    } catch (err: unknown) {
      onShowStatus?.({
        text: typeof err === "string" ? err : "Could not remove saved color.",
        type: "error",
      });
    }
  };

  const visibleSavedColors = useMemo(() => {
    if (!selectedCollectionId) return savedColors;
    const inSelected = savedColors.filter((c) => c.collection_ids.includes(selectedCollectionId));
    return inSelected.length > 0 ? inSelected : savedColors;
  }, [savedColors, selectedCollectionId]);

  return (
    <div className="space-y-4">
      <div className="flex items-center justify-between gap-2">
        <div>
          <h2 className="text-sm font-bold text-zinc-900 dark:text-zinc-100">
            {t("Mix Your Own Color")}
          </h2>
          <p className="text-xs text-zinc-500 dark:text-zinc-400">
            {t("Slide or enter HEX / RGB values to create any folder shade you want.")}
          </p>
        </div>
        <button
          type="button"
          onClick={handleReset}
          className="px-2.5 py-1.5 text-xs font-medium text-zinc-600 dark:text-zinc-400 hover:bg-zinc-100 dark:hover:bg-zinc-800 rounded-xl flex items-center gap-1.5 transition-colors cursor-pointer"
        >
          <RotateCcw className="w-3.5 h-3.5" />
          <span>{t("Reset")}</span>
        </button>
      </div>

      <div className="flex flex-col @lg:flex-row items-center gap-4 sm:gap-6 p-4 sm:p-5 rounded-2xl border border-zinc-200/80 dark:border-zinc-800 bg-zinc-50/50 dark:bg-zinc-900/50">
        <div className="flex flex-col items-center gap-2 shrink-0">
          <div
            className="w-24 h-24 rounded-2xl flex items-center justify-center border border-zinc-200/70 dark:border-zinc-800 shadow-inner bg-white dark:bg-zinc-950"
            style={{ backgroundColor: `${hexColor}18` }}
          >
            <WindowsFolderIcon
              color={isDefaultWindows ? "default" : hexColor}
              className="w-16 h-16 drop-shadow-md"
            />
          </div>
          <span className="text-[11px] font-mono font-medium text-zinc-500 dark:text-zinc-400">
            {hexColor}
          </span>
        </div>

        <div className="w-full space-y-3.5">
          {/* Exact HEX & RGB Inputs */}
          <div className="grid grid-cols-2 sm:grid-cols-5 gap-2">
            <div className="col-span-2 flex items-center gap-1.5">
              <input
                type="color"
                value={hexColor}
                onChange={(e) => handleHexChange(e.target.value)}
                aria-label={t("Color picker")}
                className="w-8 h-8 rounded-lg border border-zinc-200 dark:border-zinc-700 bg-white dark:bg-zinc-900 cursor-pointer shrink-0 p-0.5"
              />
              <div className="flex-1 min-w-0">
                <label
                  htmlFor="color-hex-input"
                  className="block text-[10px] font-semibold uppercase tracking-wide text-zinc-500"
                >
                  {t("HEX")}
                </label>
                <input
                  id="color-hex-input"
                  type="text"
                  value={hexDraft}
                  onFocus={() => setIsEditingHex(true)}
                  onChange={(e) => handleHexChange(e.target.value)}
                  onBlur={handleHexBlur}
                  aria-label={t("HEX color")}
                  placeholder="#FFDA73"
                  className="w-full px-2 py-1 text-xs font-mono rounded-lg bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-700 focus:outline-none focus:ring-2 focus:ring-blue-500"
                />
              </div>
            </div>

            <div>
              <label
                htmlFor="color-rgb-r"
                className="block text-[10px] font-semibold uppercase tracking-wide text-zinc-500"
              >
                R
              </label>
              <input
                id="color-rgb-r"
                type="number"
                min={0}
                max={255}
                value={rgbDraft ? rgbDraft.r : rgb.r}
                onFocus={() => setRgbDraft({ r: String(rgb.r), g: String(rgb.g), b: String(rgb.b) })}
                onChange={(e) => handleRgbInputChange("r", e.target.value)}
                onBlur={() => setRgbDraft(null)}
                aria-label={t("Red")}
                className="w-full px-2 py-1 text-xs font-mono rounded-lg bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-700 focus:outline-none focus:ring-2 focus:ring-blue-500"
              />
            </div>

            <div>
              <label
                htmlFor="color-rgb-g"
                className="block text-[10px] font-semibold uppercase tracking-wide text-zinc-500"
              >
                G
              </label>
              <input
                id="color-rgb-g"
                type="number"
                min={0}
                max={255}
                value={rgbDraft ? rgbDraft.g : rgb.g}
                onFocus={() => setRgbDraft({ r: String(rgb.r), g: String(rgb.g), b: String(rgb.b) })}
                onChange={(e) => handleRgbInputChange("g", e.target.value)}
                onBlur={() => setRgbDraft(null)}
                aria-label={t("Green")}
                className="w-full px-2 py-1 text-xs font-mono rounded-lg bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-700 focus:outline-none focus:ring-2 focus:ring-blue-500"
              />
            </div>

            <div>
              <label
                htmlFor="color-rgb-b"
                className="block text-[10px] font-semibold uppercase tracking-wide text-zinc-500"
              >
                B
              </label>
              <input
                id="color-rgb-b"
                type="number"
                min={0}
                max={255}
                value={rgbDraft ? rgbDraft.b : rgb.b}
                onFocus={() => setRgbDraft({ r: String(rgb.r), g: String(rgb.g), b: String(rgb.b) })}
                onChange={(e) => handleRgbInputChange("b", e.target.value)}
                onBlur={() => setRgbDraft(null)}
                aria-label={t("Blue")}
                className="w-full px-2 py-1 text-xs font-mono rounded-lg bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-700 focus:outline-none focus:ring-2 focus:ring-blue-500"
              />
            </div>
          </div>

          <div className="space-y-1.5">
            <div className="flex items-center justify-between text-xs">
              <span className="font-medium text-zinc-700 dark:text-zinc-300">
                {t("Color")}
              </span>
              <span className="font-mono text-[11px] text-zinc-400">{Math.round(hue)}°</span>
            </div>
            <input
              type="range"
              min="0"
              max="360"
              value={hue}
              onChange={(e) => setHue(Number(e.target.value))}
              aria-label={t("Color")}
              className="w-full h-2.5 rounded-full appearance-none cursor-pointer"
              style={{
                background:
                  "linear-gradient(to right, #ff0000 0%, #ffff00 17%, #00ff00 33%, #00ffff 50%, #0000ff 67%, #ff00ff 83%, #ff0000 100%)",
              }}
            />
          </div>

          <div className="space-y-1.5">
            <div className="flex items-center justify-between text-xs">
              <span className="font-medium text-zinc-700 dark:text-zinc-300">
                {t("Vividness")}
              </span>
              <span className="font-mono text-[11px] text-zinc-400">
                {Math.round(saturation)}%
              </span>
            </div>
            <input
              type="range"
              min="0"
              max="100"
              value={saturation}
              onChange={(e) => setSaturation(Number(e.target.value))}
              aria-label={t("Vividness")}
              className="w-full h-2 rounded-full accent-blue-600 cursor-pointer bg-zinc-200 dark:bg-zinc-700"
            />
          </div>

          <div className="space-y-1.5">
            <div className="flex items-center justify-between text-xs">
              <span className="font-medium text-zinc-700 dark:text-zinc-300">
                {t("Brightness")}
              </span>
              <span className="font-mono text-[11px] text-zinc-400">
                {Math.round(lightness)}%
              </span>
            </div>
            <input
              type="range"
              min="5"
              max="95"
              value={Math.min(95, Math.max(5, lightness))}
              onChange={(e) => setLightness(Number(e.target.value))}
              aria-label={t("Brightness")}
              className="w-full h-2 rounded-full accent-blue-600 cursor-pointer bg-zinc-200 dark:bg-zinc-700"
            />
          </div>
        </div>
      </div>

      {/* Use & Save to Color Collection Controls */}
      <div className="flex flex-wrap items-center gap-2">
        <button
          type="button"
          onClick={handleGenerate}
          disabled={isGenerating}
          className="px-4 py-2 text-xs font-semibold bg-blue-600 hover:bg-blue-700 text-white rounded-xl transition-colors flex items-center justify-center gap-2 shadow-xs cursor-pointer"
        >
          {isGenerating ? (
            <>
              <Loader2 className="w-4 h-4 animate-spin" />
              <span>{t("Preparing...")}</span>
            </>
          ) : (
            <>
              <Check className="w-4 h-4 stroke-[2.5]" />
              <span>{t("Use This Color")}</span>
            </>
          )}
        </button>

        <input
          type="text"
          value={colorName}
          onChange={(e) => setColorName(e.target.value)}
          placeholder={t("Optional color name")}
          className="px-2.5 py-2 text-xs rounded-xl bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-700 min-w-[140px] flex-1 sm:flex-initial"
        />

        {collections.length > 0 && (
          <select
            value={selectedCollectionId}
            onChange={(e) => setSelectedCollectionId(e.target.value)}
            aria-label={t("Color collection")}
            className="px-2.5 py-2 text-xs rounded-xl bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-700"
          >
            <option value="">{t("Saved Colors")}</option>
            {collections.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
              </option>
            ))}
          </select>
        )}

        <button
          type="button"
          onClick={handleSaveCustomToLibrary}
          disabled={isGenerating}
          className="px-3.5 py-2 text-xs font-semibold border border-zinc-200 dark:border-zinc-700 bg-white dark:bg-zinc-900 hover:bg-zinc-50 dark:hover:bg-zinc-800 text-zinc-700 dark:text-zinc-200 rounded-xl transition-colors flex items-center justify-center gap-1.5 cursor-pointer"
        >
          <BookmarkPlus className="w-4 h-4 text-indigo-500" />
          <span>{t("Save Color")}</span>
        </button>
      </div>

      {/* Saved Custom Colors Collection */}
      {visibleSavedColors.length > 0 && (
        <div className="pt-3 border-t border-zinc-200/70 dark:border-zinc-800 space-y-2">
          <div className="flex items-center gap-1.5 text-xs font-bold text-zinc-700 dark:text-zinc-200">
            <Palette className="w-3.5 h-3.5 text-indigo-500" />
            <span>{t("Saved Colors")}</span>
            <span className="text-[10px] px-1.5 py-0.2 rounded-full bg-indigo-500/10 text-indigo-600 dark:text-indigo-400 font-semibold">
              {visibleSavedColors.length}
            </span>
          </div>

          <div className="grid grid-cols-[repeat(auto-fill,minmax(92px,1fr))] gap-2">
            {visibleSavedColors.map((item) => (
              <div
                key={item.id}
                role="button"
                tabIndex={0}
                onClick={() => handleUseSavedColor(item)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault();
                    handleUseSavedColor(item);
                  }
                }}
                className="group relative flex flex-col items-center gap-1 p-2 rounded-xl border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900/60 hover:border-indigo-400 dark:hover:border-indigo-500 cursor-pointer transition-all"
              >
                {item.preview_data_url ? (
                  <img
                    src={item.preview_data_url}
                    alt={item.display_name}
                    className="w-10 h-10 object-contain"
                  />
                ) : (
                  <WindowsFolderIcon className="w-10 h-10" />
                )}
                <span className="text-[11px] font-medium text-zinc-700 dark:text-zinc-200 truncate w-full text-center">
                  {item.display_name}
                </span>
                <button
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    void handleDeleteSavedColor(item.id);
                  }}
                  title={t("Remove")}
                  aria-label={`${t("Remove")}: ${item.display_name}`}
                  className="absolute top-1 right-1 p-0.5 rounded opacity-0 group-hover:opacity-100 text-zinc-400 hover:text-rose-500 cursor-pointer"
                >
                  <Trash2 className="w-3 h-3" />
                </button>
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
};
