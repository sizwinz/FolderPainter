import React from "react";
import { Maximize2, LayoutGrid } from "lucide-react";
import { useLanguage } from "../lib/i18n";

export const GRID_SIZE_DEFAULT = 112;
export const PREVIEW_SIZE_DEFAULT = 96;
export const SIDEBAR_WIDTH_DEFAULT = 264;

export function readStoredSize(
  storageKey: string,
  min: number,
  max: number,
  fallback: number
): number {
  if (typeof window === "undefined") return fallback;
  try {
    const raw = window.localStorage.getItem(storageKey);
    if (!raw) return fallback;
    const parsed = Number(raw);
    if (!Number.isFinite(parsed)) return fallback;
    return Math.min(max, Math.max(min, Math.round(parsed)));
  } catch {
    return fallback;
  }
}

export function persistStoredSize(storageKey: string, value: number): void {
  if (typeof window === "undefined") return;
  try {
    window.localStorage.setItem(storageKey, String(Math.round(value)));
  } catch {
    // Ignore storage quota errors
  }
}

interface IconSizeControlProps {
  mode: "grid" | "preview";
  value: number;
  onChange: (nextSize: number) => void;
}

export const IconSizeControl: React.FC<IconSizeControlProps> = ({
  mode,
  value,
  onChange,
}) => {
  const { t } = useLanguage();

  const isPreview = mode === "preview";
  const min = isPreview ? 56 : 80;
  const max = isPreview ? 160 : 176;
  const presets = isPreview
    ? [
        { label: "S", size: 68, ariaLabel: t("Small Preview") },
        { label: "M", size: 96, ariaLabel: t("Medium Preview") },
        { label: "L", size: 136, ariaLabel: t("Large Preview") },
      ]
    : [
        { label: "S", size: 88, ariaLabel: t("Small Grid Icons") },
        { label: "M", size: 112, ariaLabel: t("Medium Grid Icons") },
        { label: "L", size: 148, ariaLabel: t("Large Grid Icons") },
      ];

  const sliderLabel = isPreview ? t("Preview size") : t("Icon grid size");

  return (
    <div
      className={`flex items-center gap-1.5 ${
        isPreview
          ? "w-full justify-center pt-1.5"
          : "px-2 py-1 rounded-xl border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900"
      }`}
    >
      {isPreview ? (
        <Maximize2 className="w-3 h-3 text-zinc-400 shrink-0" />
      ) : (
        <LayoutGrid className="w-3.5 h-3.5 text-zinc-400 shrink-0" />
      )}

      <div className="flex items-center rounded-lg bg-zinc-100 dark:bg-zinc-800/80 p-0.5">
        {presets.map((preset) => {
          const isActive = Math.abs(value - preset.size) <= 6;
          return (
            <button
              key={preset.label}
              type="button"
              onClick={() => onChange(preset.size)}
              aria-label={preset.ariaLabel}
              title={preset.ariaLabel}
              className={`px-1.5 py-0.5 text-[10px] font-bold rounded-md transition-colors cursor-pointer ${
                isActive
                  ? "bg-white dark:bg-zinc-700 text-blue-600 dark:text-blue-400 shadow-2xs"
                  : "text-zinc-500 dark:text-zinc-400 hover:text-zinc-800 dark:hover:text-zinc-200"
              }`}
            >
              {preset.label}
            </button>
          );
        })}
      </div>

      <input
        type="range"
        min={min}
        max={max}
        step={4}
        value={value}
        onChange={(e) => onChange(Number(e.target.value))}
        aria-label={sliderLabel}
        title={`${sliderLabel} (${value}px)`}
        className={`${
          isPreview ? "w-16" : "w-16 sm:w-20"
        } h-1 accent-blue-600 cursor-pointer`}
      />
    </div>
  );
};
