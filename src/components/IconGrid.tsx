import React, { useEffect, useState } from "react";
import { BookmarkPlus, Check, Loader2 } from "lucide-react";
import {
  generateColorIcon,
  librarySaveColorIcon,
  listPresetColors,
} from "../lib/invoke";
import { useLanguage } from "../lib/i18n";
import { serializeSolidColorDesignDoc } from "../lib/designerPresets";
import type { PresetColor, StagedDesignMeta } from "../lib/types";
import type { StatusMessage } from "../hooks/useFolderIcon";

interface IconGridProps {
  selectedIconPath: string | null;
  onSelectIcon: (
    iconPath: string,
    previewUrl: string,
    hex: string,
    designMeta?: StagedDesignMeta | null
  ) => void;
  onSyncHsl?: (hsl: { hue: number; saturation: number; lightness: number }) => void;
  onSavedToLibrary?: (
    iconPath: string,
    previewUrl: string,
    hex: string,
    designMeta?: StagedDesignMeta | null
  ) => void;
  onShowStatus?: (msg: StatusMessage) => void;
  gridSizePx?: number;
}

import defaultFolderPng from "../assets/windows_default_folder.png";
import azureFolderPng from "../assets/windows11_folders/azure.png";
import blackFolderPng from "../assets/windows11_folders/black.png";
import blueFolderPng from "../assets/windows11_folders/blue.png";
import brownFolderPng from "../assets/windows11_folders/brown.png";
import grayFolderPng from "../assets/windows11_folders/gray.png";
import greenFolderPng from "../assets/windows11_folders/green.png";
import lemonFolderPng from "../assets/windows11_folders/lemon.png";
import orangeFolderPng from "../assets/windows11_folders/orange.png";
import pinkFolderPng from "../assets/windows11_folders/pink.png";
import redFolderPng from "../assets/windows11_folders/red.png";
import violetFolderPng from "../assets/windows11_folders/violet.png";
import whiteFolderPng from "../assets/windows11_folders/white.png";
import yellowFolderPng from "../assets/windows11_folders/yellow.png";

const FOLDER_COLOR_MAP: Record<string, string> = {
  default: defaultFolderPng,
  "#ffda73": defaultFolderPng,
  "#ffca28": defaultFolderPng,
  "#fdd835": defaultFolderPng,
  yellow: yellowFolderPng,
  "#f7f700": yellowFolderPng,
  azure: azureFolderPng,
  "#039be5": azureFolderPng,
  "#0288d1": azureFolderPng,
  black: blackFolderPng,
  "#212121": blackFolderPng,
  "#374151": blackFolderPng,
  blue: blueFolderPng,
  "#1e88e5": blueFolderPng,
  "#1565c0": blueFolderPng,
  "#3949ab": blueFolderPng,
  brown: brownFolderPng,
  "#6d4c41": brownFolderPng,
  gray: grayFolderPng,
  "#546e7a": grayFolderPng,
  "#64748b": grayFolderPng,
  green: greenFolderPng,
  "#43a047": greenFolderPng,
  "#2e7d32": greenFolderPng,
  "#00897b": greenFolderPng,
  lemon: lemonFolderPng,
  "#7cb342": lemonFolderPng,
  orange: orangeFolderPng,
  "#fb8c00": orangeFolderPng,
  "#ef6c00": orangeFolderPng,
  pink: pinkFolderPng,
  "#d81b60": pinkFolderPng,
  "#ad1457": pinkFolderPng,
  red: redFolderPng,
  "#e53935": redFolderPng,
  "#c62828": redFolderPng,
  violet: violetFolderPng,
  "#8e24aa": violetFolderPng,
  "#6a1b9a": violetFolderPng,
  white: whiteFolderPng,
  "#e2e8f0": whiteFolderPng,
};

function hexToFilter(hex?: string): string | undefined {
  if (!hex) return undefined;
  const clean = hex.trim().replace(/^#/, "");
  if (clean.length !== 6 && clean.length !== 3) return undefined;

  const r = parseInt(clean.length === 3 ? clean[0] + clean[0] : clean.slice(0, 2), 16);
  const g = parseInt(clean.length === 3 ? clean[1] + clean[1] : clean.slice(2, 4), 16);
  const b = parseInt(clean.length === 3 ? clean[2] + clean[2] : clean.slice(4, 6), 16);

  if (isNaN(r) || isNaN(g) || isNaN(b)) return undefined;

  const rf = r / 255;
  const gf = g / 255;
  const bf = b / 255;
  const max = Math.max(rf, gf, bf);
  const min = Math.min(rf, gf, bf);
  const delta = max - min;
  const l = (max + min) / 2;

  if (delta === 0) {
    return `grayscale(1) brightness(${Math.round((l / 0.725) * 100)}%)`;
  }

  const s = l <= 0.5 ? delta / (max + min) : delta / (2 - max - min);
  let h = 0;
  if (max === rf) {
    h = 60 * ((gf - bf) / delta + (gf < bf ? 6 : 0));
  } else if (max === gf) {
    h = 60 * ((bf - rf) / delta + 2);
  } else {
    h = 60 * ((rf - gf) / delta + 4);
  }

  const hueRotate = Math.round(h - 44);
  const saturate = Math.round((s / 0.98) * 100);
  const brightness = Math.round((l / 0.725) * 100);

  return `hue-rotate(${hueRotate}deg) saturate(${saturate}%) brightness(${brightness}%)`;
}

export function WindowsFolderIcon({
  color,
  className = "w-7 h-7",
  style,
}: {
  color?: string;
  className?: string;
  style?: React.CSSProperties;
}) {
  const key = color?.toLowerCase().trim() || "default";
  const hasPreset = key in FOLDER_COLOR_MAP;
  const iconSrc = hasPreset ? FOLDER_COLOR_MAP[key] : defaultFolderPng;
  const filterStyle = !hasPreset && color?.startsWith("#") ? hexToFilter(color) : undefined;
  const mergedStyle =
    filterStyle || style
      ? {
          ...(style ?? {}),
          ...(filterStyle ? { filter: filterStyle } : {}),
        }
      : undefined;

  return (
    <img
      src={iconSrc}
      alt="Folder"
      style={mergedStyle}
      className={`${className} object-contain select-none`}
      draggable={false}
    />
  );
}

export const IconGrid: React.FC<IconGridProps> = ({
  selectedIconPath,
  onSelectIcon,
  onSyncHsl,
  onSavedToLibrary,
  onShowStatus,
  gridSizePx = 98,
}) => {
  const boxPx = Math.max(40, Math.round(gridSizePx * 0.56));
  const folderPx = Math.max(32, Math.round(gridSizePx * 0.44));
  const { t } = useLanguage();
  const [presets, setPresets] = useState<PresetColor[]>([]);
  const [presetLoadError, setPresetLoadError] = useState<string | null>(null);
  const [loadingPreset, setLoadingPreset] = useState<string | null>(null);
  const [savingPreset, setSavingPreset] = useState<string | null>(null);

  const loadPresets = React.useCallback(() => {
    setPresetLoadError(null);
    listPresetColors()
      .then(setPresets)
      .catch((err: unknown) => {
        setPresetLoadError(typeof err === "string" ? err : "Could not load color presets.");
      });
  }, []);

  useEffect(() => {
    loadPresets();
  }, [loadPresets]);

  const handleSavePresetToLibrary = async (preset: PresetColor) => {
    setSavingPreset(preset.hex);
    try {
      const outcome = await librarySaveColorIcon(
        preset.name,
        preset.hue,
        preset.saturation,
        preset.lightness,
        "generated_preset",
        null
      );
      onSavedToLibrary?.(
        outcome.icon.file_path,
        outcome.icon.preview_data_url || "",
        preset.hex,
        {
          designJson:
            outcome.icon.design_json ||
            serializeSolidColorDesignDoc(preset.hue, preset.saturation, preset.lightness),
          sourceIconId: outcome.icon.id,
        }
      );
      onShowStatus?.({
        text: `Saved "${outcome.icon.display_name}" to My Icons.`,
        type: "success",
      });
    } catch (err: unknown) {
      onShowStatus?.({
        text: typeof err === "string" ? err : "Could not save icon.",
        type: "error",
      });
    } finally {
      setSavingPreset(null);
    }
  };

  const handleSelectPreset = async (preset: PresetColor) => {
    setLoadingPreset(preset.hex);
    onSyncHsl?.({
      hue: preset.hue,
      saturation: preset.saturation,
      lightness: preset.lightness,
    });
    try {
      const result = await generateColorIcon(
        preset.hue,
        preset.saturation,
        preset.lightness
      );
      onSelectIcon(result.icon_path, result.preview_data_url, preset.hex, {
        designJson: serializeSolidColorDesignDoc(
          preset.hue,
          preset.saturation,
          preset.lightness
        ),
        sourceIconId: null,
      });
    } catch (err: unknown) {
      onShowStatus?.({
        text: typeof err === "string" ? err : "Could not load color preset.",
        type: "error",
      });
    } finally {
      setLoadingPreset(null);
    }
  };

  return (
    <div className="space-y-4">
      <div>
        <h2 className="text-base font-bold text-zinc-900 dark:text-zinc-100">
          {t("Pick a Folder Color")}
        </h2>
        <p className="text-xs text-zinc-500 dark:text-zinc-400 mt-0.5">
          {t("Click any color to preview it, then click Paint Folder.")}
        </p>
      </div>

      {presetLoadError && presets.length === 0 && (
        <div className="p-4 rounded-xl border border-dashed border-rose-300 dark:border-rose-800/70 bg-rose-50/60 dark:bg-rose-950/30 flex items-center justify-between gap-2 text-xs">
          <span className="text-rose-700 dark:text-rose-300">{t("Could not load color presets.")}</span>
          <button
            type="button"
            onClick={loadPresets}
            className="px-3 py-1 rounded-lg bg-rose-600 hover:bg-rose-700 text-white font-semibold cursor-pointer"
          >
            {t("Retry")}
          </button>
        </div>
      )}

      <div
        data-icon-grid
        className="grid gap-2.5 sm:gap-3"
        style={{ gridTemplateColumns: `repeat(auto-fill,minmax(${gridSizePx}px,1fr))` }}
      >
        {presets.map((preset) => {
          const isLoading = loadingPreset === preset.hex;
          const isSelected =
            selectedIconPath !== null &&
            selectedIconPath.includes(
              `h${Math.round(preset.hue * 10)}_s${Math.round(
                preset.saturation * 100
              )}_l${Math.round(preset.lightness * 100)}`
            );

          const isSaving = savingPreset === preset.hex;
          return (
            <div
              key={preset.hex}
              role="button"
              tabIndex={0}
              title={`${preset.name} (${preset.hex})`}
              onClick={() => !isLoading && handleSelectPreset(preset)}
              onKeyDown={(e) => {
                if ((e.key === "Enter" || e.key === " ") && !isLoading) {
                  e.preventDefault();
                  handleSelectPreset(preset);
                }
              }}
              aria-disabled={isLoading}
              className={`group relative flex flex-col items-center gap-2 p-3 rounded-2xl border text-center transition-all cursor-pointer ${
                isSelected
                  ? "border-blue-500 bg-blue-50/70 dark:bg-blue-950/30 ring-2 ring-blue-500/25 shadow-xs"
                  : "border-zinc-200/80 dark:border-zinc-800 bg-white dark:bg-zinc-900/60 hover:border-zinc-300 dark:hover:border-zinc-700 hover:bg-zinc-50/90 dark:hover:bg-zinc-800/50 hover:-translate-y-0.5"
              }`}
            >
              <div
                className="rounded-2xl flex items-center justify-center transition-transform group-hover:scale-105"
                style={{ width: boxPx, height: boxPx, backgroundColor: `${preset.hex}18` }}
              >
                {isLoading ? (
                  <Loader2 className="w-6 h-6 animate-spin text-blue-500" />
                ) : (
                  <WindowsFolderIcon
                    color={preset.hex}
                    style={{ width: folderPx, height: folderPx }}
                    className="drop-shadow-xs"
                  />
                )}
              </div>

              <span className="text-xs font-semibold text-zinc-800 dark:text-zinc-200 truncate w-full">
                {preset.name}
              </span>

              <button
                type="button"
                disabled={isSaving}
                onClick={(e) => {
                  e.stopPropagation();
                  handleSavePresetToLibrary(preset);
                }}
                title={t("Save to My Icons")}
                aria-label={`${t("Save to My Icons")}: ${preset.name}`}
                className={`absolute top-2 left-2 p-1 rounded-lg transition-opacity cursor-pointer ${
                  isSaving
                    ? "opacity-100 text-indigo-500"
                    : "opacity-0 group-hover:opacity-100 focus:opacity-100 text-zinc-400 hover:text-indigo-500 hover:bg-indigo-500/10"
                }`}
              >
                {isSaving ? (
                  <Loader2 className="w-3.5 h-3.5 animate-spin" />
                ) : (
                  <BookmarkPlus className="w-3.5 h-3.5" />
                )}
              </button>

              {isSelected && (
                <div className="absolute top-2 right-2 w-5 h-5 rounded-full bg-blue-600 text-white flex items-center justify-center shadow-xs pointer-events-none">
                  <Check className="w-3 h-3 stroke-[3]" />
                </div>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
};
