import { RotateCcw, Trash2, Upload } from "lucide-react";
import { useLanguage } from "../../lib/i18n";

interface CoverLayerControlsProps {
  hasCover: boolean;
  isDraggingImage?: boolean;
  coverFitMode: "cover" | "contain" | "custom";
  coverScale: number;
  coverOffsetX: number;
  coverOffsetY: number;
  onUploadCover: () => void;
  onClearCover: () => void;
  onChangeCoverFitMode: (mode: "cover" | "contain" | "custom") => void;
  onChangeCoverScale: (scale: number) => void;
  onChangeCoverOffsetX: (x: number) => void;
  onChangeCoverOffsetY: (y: number) => void;
  onResetTransform: () => void;
}

export function CoverLayerControls({
  hasCover,
  isDraggingImage = false,
  coverFitMode,
  coverScale,
  coverOffsetX,
  coverOffsetY,
  onUploadCover,
  onClearCover,
  onChangeCoverFitMode,
  onChangeCoverScale,
  onChangeCoverOffsetX,
  onChangeCoverOffsetY,
  onResetTransform,
}: CoverLayerControlsProps) {
  const { t } = useLanguage();

  return (
    <div className="space-y-4">
      <div className="flex items-center justify-between">
        <div>
          <h3 className="text-sm font-bold text-zinc-900 dark:text-zinc-100">
            {t("Cover Photo")}
          </h3>
          <p className="text-xs text-zinc-500">
            {t("Put any picture or artwork onto the front of the folder.")}
          </p>
        </div>
        {hasCover && (
          <button
            type="button"
            onClick={onClearCover}
            className="px-2.5 py-1 text-xs font-medium text-red-600 hover:bg-red-50 dark:hover:bg-red-950/40 rounded-lg flex items-center gap-1 transition-colors cursor-pointer"
          >
            <Trash2 className="w-3 h-3" />
            <span>{t("Remove Cover")}</span>
          </button>
        )}
      </div>

      {/* Upload Button */}
      <div className="pt-1">
        <button
          type="button"
          onClick={onUploadCover}
          className={`w-full py-4 border-2 border-dashed rounded-xl flex flex-col items-center justify-center gap-2 transition-colors cursor-pointer group ${
            isDraggingImage
              ? "border-blue-500 bg-blue-50/70 dark:bg-blue-950/30 ring-2 ring-blue-500/20"
              : "border-zinc-300 dark:border-zinc-700 hover:border-blue-500 dark:hover:border-blue-400 bg-zinc-50 dark:bg-zinc-800/40"
          }`}
        >
          <div className="p-2.5 rounded-full bg-blue-50 dark:bg-blue-950/60 text-blue-600 dark:text-blue-400 group-hover:scale-105 transition-transform">
            <Upload className="w-5 h-5" />
          </div>
          <div className="text-center">
            <span className="text-xs font-semibold text-zinc-800 dark:text-zinc-200 block">
              {hasCover ? t("Change Picture...") : t("Choose a Picture...")}
            </span>
            <span className="text-[11px] text-zinc-400">
              {t("Works with PNG, JPG, WEBP, BMP, and ICO")}
            </span>
          </div>
        </button>
      </div>

      {/* Cover Transform & Fit Settings */}
      {hasCover && (
        <div className="space-y-3 pt-2 border-t border-zinc-100 dark:border-zinc-800">
          <h4 className="text-xs font-semibold text-zinc-700 dark:text-zinc-300">
            {t("Fit Mode & Placement")}
          </h4>

          {/* Fit Mode Selector */}
          <div className="grid grid-cols-3 gap-2">
            {[
              { mode: "cover", label: t("Fill Flap (Cover)") },
              { mode: "contain", label: t("Fit Inside (Contain)") },
              { mode: "custom", label: t("Custom Transform") },
            ].map((f) => (
              <button
                key={f.mode}
                type="button"
                onClick={() => onChangeCoverFitMode(f.mode as "cover" | "contain" | "custom")}
                className={`py-2 px-2 text-xs font-medium rounded-xl border text-center transition-all cursor-pointer ${
                  coverFitMode === f.mode
                    ? "border-blue-500 bg-blue-50 dark:bg-blue-950/40 text-blue-600 dark:text-blue-400 font-semibold"
                    : "border-zinc-200 dark:border-zinc-800 hover:bg-zinc-100 dark:hover:bg-zinc-800 text-zinc-700 dark:text-zinc-300"
                }`}
              >
                {f.label}
              </button>
            ))}
          </div>

          {/* Sliders for fine control */}
          <div className="space-y-3 pt-1">
            <div>
              <div className="flex justify-between text-[11px] font-medium text-zinc-600 dark:text-zinc-400 mb-1">
                <span>{t("Cover Scale")}</span>
                <span>{Math.round(coverScale * 100)}%</span>
              </div>
              <input
                type="range"
                min="25"
                max="250"
                value={Math.round(coverScale * 100)}
                onChange={(e) => onChangeCoverScale(Number(e.target.value) / 100)}
                className="w-full accent-blue-600 cursor-pointer h-1.5 bg-zinc-200 dark:bg-zinc-700 rounded-lg"
              />
            </div>

            <div>
              <div className="flex justify-between text-[11px] font-medium text-zinc-600 dark:text-zinc-400 mb-1">
                <span>{t("Horizontal Pan (X)")}</span>
                <span>{Math.round(coverOffsetX)}px</span>
              </div>
              <input
                type="range"
                min="-120"
                max="120"
                value={coverOffsetX}
                onChange={(e) => onChangeCoverOffsetX(Number(e.target.value))}
                className="w-full accent-blue-600 cursor-pointer h-1.5 bg-zinc-200 dark:bg-zinc-700 rounded-lg"
              />
            </div>

            <div>
              <div className="flex justify-between text-[11px] font-medium text-zinc-600 dark:text-zinc-400 mb-1">
                <span>{t("Vertical Pan (Y)")}</span>
                <span>{Math.round(coverOffsetY)}px</span>
              </div>
              <input
                type="range"
                min="-100"
                max="100"
                value={coverOffsetY}
                onChange={(e) => onChangeCoverOffsetY(Number(e.target.value))}
                className="w-full accent-blue-600 cursor-pointer h-1.5 bg-zinc-200 dark:bg-zinc-700 rounded-lg"
              />
            </div>

            <div className="flex justify-end pt-1">
              <button
                type="button"
                onClick={onResetTransform}
                className="text-xs text-blue-600 dark:text-blue-400 hover:underline flex items-center gap-1 font-medium cursor-pointer"
              >
                <RotateCcw className="w-3 h-3" />
                <span>{t("Center & Reset Transform")}</span>
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
