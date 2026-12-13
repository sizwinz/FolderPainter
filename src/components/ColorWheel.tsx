import React, { useEffect, useState } from "react";
import { BookmarkPlus, Check, Loader2, RotateCcw } from "lucide-react";
import { generateColorIcon, librarySaveColorIcon } from "../lib/invoke";
import { useLanguage } from "../lib/i18n";
import { WindowsFolderIcon } from "./IconGrid";
import { serializeSolidColorDesignDoc } from "../lib/designerPresets";
import type { StagedDesignMeta } from "../lib/types";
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
}

const DEFAULT_HUE = 44;
const DEFAULT_SAT = 100;
const DEFAULT_LIT = 73;

function hslToHex(h: number, s: number, l: number): string {
  l /= 100;
  const a = (s * Math.min(l, 1 - l)) / 100;
  const f = (n: number) => {
    const k = (n + h / 30) % 12;
    const color = l - a * Math.max(Math.min(k - 3, 9 - k, 1), -1);
    return Math.round(255 * color)
      .toString(16)
      .padStart(2, "0");
  };
  return `#${f(0)}${f(8)}${f(4)}`.toUpperCase();
}

export const ColorWheel: React.FC<ColorWheelProps> = ({
  onSelectIcon,
  syncedHsl,
  onSavedToLibrary,
  onShowStatus,
}) => {
  const { t } = useLanguage();
  const [hue, setHue] = useState(DEFAULT_HUE);
  const [saturation, setSaturation] = useState(DEFAULT_SAT);
  const [lightness, setLightness] = useState(DEFAULT_LIT);
  const [isGenerating, setIsGenerating] = useState(false);

  useEffect(() => {
    if (!syncedHsl) return;
    setHue(Math.round(syncedHsl.hue));
    setSaturation(Math.round(syncedHsl.saturation * 100));
    setLightness(Math.round(syncedHsl.lightness * 100));
  }, [syncedHsl]);

  const isDefaultWindows =
    Math.abs(hue - DEFAULT_HUE) <= 2 &&
    saturation >= 94 &&
    Math.abs(lightness - DEFAULT_LIT) <= 2;

  const hexColor = isDefaultWindows ? "#FFDA73" : hslToHex(hue, saturation, lightness);

  const handleReset = () => {
    setHue(DEFAULT_HUE);
    setSaturation(DEFAULT_SAT);
    setLightness(DEFAULT_LIT);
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
      const outcome = await librarySaveColorIcon(
        `Custom ${hexColor}`,
        hue,
        saturation / 100,
        lightness / 100,
        "generated_color",
        null
      );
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
        text: `Saved "${outcome.icon.display_name}" to My Icons.`,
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

  return (
    <div className="space-y-4">
      <div className="flex items-center justify-between gap-2">
        <div>
          <h2 className="text-sm font-bold text-zinc-900 dark:text-zinc-100">
            {t("Mix Your Own Color")}
          </h2>
          <p className="text-xs text-zinc-500 dark:text-zinc-400">
            {t("Slide to create any folder shade you want.")}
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

        <div className="w-full space-y-4">
          <div className="space-y-1.5">
            <div className="flex items-center justify-between text-xs">
              <span className="font-medium text-zinc-700 dark:text-zinc-300">
                {t("Color")}
              </span>
              <span className="font-mono text-[11px] text-zinc-400">{hue}°</span>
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
              <span className="font-mono text-[11px] text-zinc-400">{saturation}%</span>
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
              <span className="font-mono text-[11px] text-zinc-400">{lightness}%</span>
            </div>
            <input
              type="range"
              min="15"
              max="92"
              value={lightness}
              onChange={(e) => setLightness(Number(e.target.value))}
              aria-label={t("Brightness")}
              className="w-full h-2 rounded-full accent-blue-600 cursor-pointer bg-zinc-200 dark:bg-zinc-700"
            />
          </div>
        </div>
      </div>

      <div className="flex flex-wrap items-center gap-2.5">
        <button
          onClick={handleGenerate}
          disabled={isGenerating}
          className="w-full sm:w-auto px-4 py-2 text-xs font-semibold bg-blue-600 hover:bg-blue-700 text-white rounded-xl transition-colors flex items-center justify-center gap-2 shadow-xs cursor-pointer"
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

        <button
          type="button"
          onClick={handleSaveCustomToLibrary}
          disabled={isGenerating}
          className="w-full sm:w-auto px-3.5 py-2 text-xs font-semibold border border-zinc-200 dark:border-zinc-700 bg-white dark:bg-zinc-900 hover:bg-zinc-50 dark:hover:bg-zinc-800 text-zinc-700 dark:text-zinc-200 rounded-xl transition-colors flex items-center justify-center gap-1.5 cursor-pointer"
        >
          <BookmarkPlus className="w-4 h-4 text-indigo-500" />
          <span>{t("Save to My Icons")}</span>
        </button>
      </div>
    </div>
  );
};
