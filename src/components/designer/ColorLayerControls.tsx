import { RotateCcw, Sliders } from "lucide-react";
import { useLanguage } from "../../lib/i18n";
import { WindowsFolderIcon } from "../IconGrid";
import { PRESET_FOLDER_COLORS } from "./designerData";

interface ColorLayerControlsProps {
  folderHue: number;
  folderSat: number;
  folderLit: number;
  onSelectPreset: (hue: number, sat: number, lit: number) => void;
  onChangeHue: (hue: number) => void;
  onChangeSat: (sat: number) => void;
  onChangeLit: (lit: number) => void;
  onResetColor: () => void;
}

export function ColorLayerControls({
  folderHue,
  folderSat,
  folderLit,
  onSelectPreset,
  onChangeHue,
  onChangeSat,
  onChangeLit,
  onResetColor,
}: ColorLayerControlsProps) {
  const { t } = useLanguage();

  return (
    <div className="space-y-4">
      <div className="flex items-center justify-between">
        <div>
          <h3 className="text-sm font-bold text-zinc-900 dark:text-zinc-100">
            {t("Pick a Folder Color")}
          </h3>
          <p className="text-xs text-zinc-500">
            {t("Choose a preset or fine-tune the sliders below.")}
          </p>
        </div>
        <button
          type="button"
          onClick={onResetColor}
          className="px-2.5 py-1 text-xs font-medium text-zinc-600 dark:text-zinc-400 hover:bg-zinc-100 dark:hover:bg-zinc-800 rounded-lg flex items-center gap-1 transition-colors cursor-pointer"
        >
          <RotateCcw className="w-3 h-3" />
          <span>{t("Reset")}</span>
        </button>
      </div>

      {/* 12 Presets Grid */}
      <div className="grid grid-cols-[repeat(auto-fill,minmax(106px,1fr))] gap-2.5 pt-1">
        {PRESET_FOLDER_COLORS.map((preset) => {
          const isSelected =
            Math.abs(preset.hue - folderHue) < 4 &&
            Math.abs(preset.sat - folderSat) < 0.1 &&
            Math.abs(preset.lit - folderLit) < 0.1;
          return (
            <button
              key={preset.name}
              type="button"
              onClick={() => onSelectPreset(preset.hue, preset.sat, preset.lit)}
              className={`group relative flex flex-col items-center p-2.5 rounded-2xl border transition-all cursor-pointer ${
                isSelected
                  ? "border-blue-500 ring-2 ring-blue-500/20 bg-blue-50/30 dark:bg-blue-950/20 shadow-xs"
                  : "border-zinc-200 dark:border-zinc-800 hover:border-zinc-300 dark:hover:border-zinc-700 bg-zinc-50/60 dark:bg-zinc-800/40 hover:-translate-y-0.5"
              }`}
            >
              <div
                className="w-12 h-12 rounded-xl flex items-center justify-center mb-1.5 transition-transform group-hover:scale-105"
                style={{ backgroundColor: `${preset.hex}18` }}
              >
                <WindowsFolderIcon color={preset.hex} className="w-10 h-10 drop-shadow-xs" />
              </div>
              <span className="text-xs font-semibold text-zinc-800 dark:text-zinc-200 whitespace-nowrap text-center">
                {preset.name}
              </span>
            </button>
          );
        })}
      </div>

      {/* HSL Adjustment Sliders */}
      <div className="pt-3 border-t border-zinc-100 dark:border-zinc-800 space-y-3">
        <h4 className="text-xs font-semibold text-zinc-700 dark:text-zinc-300 flex items-center gap-1.5">
          <Sliders className="w-3.5 h-3.5 text-blue-500" />
          <span>{t("Fine Color Sliders")}</span>
        </h4>

        {/* Hue Slider */}
        <div>
          <div className="flex justify-between text-[11px] font-medium text-zinc-600 dark:text-zinc-400 mb-1">
            <span>{t("Color")}</span>
            <span>{Math.round(folderHue)}°</span>
          </div>
          <input
            type="range"
            min="0"
            max="360"
            value={Math.round(folderHue)}
            onChange={(e) => onChangeHue(Number(e.target.value))}
            className="w-full cursor-pointer h-2 rounded-lg"
            style={{
              background:
                "linear-gradient(to right, #ff0000 0%, #ffff00 17%, #00ff00 33%, #00ffff 50%, #0000ff 67%, #ff00ff 83%, #ff0000 100%)",
            }}
          />
        </div>

        {/* Saturation Slider */}
        <div>
          <div className="flex justify-between text-[11px] font-medium text-zinc-600 dark:text-zinc-400 mb-1">
            <span>{t("Vividness")}</span>
            <span>{Math.round(folderSat * 100)}%</span>
          </div>
          <input
            type="range"
            min="0"
            max="100"
            value={Math.round(folderSat * 100)}
            onChange={(e) => onChangeSat(Number(e.target.value) / 100)}
            className="w-full accent-blue-600 cursor-pointer h-1.5 bg-zinc-200 dark:bg-zinc-700 rounded-lg"
          />
        </div>

        {/* Lightness Slider */}
        <div>
          <div className="flex justify-between text-[11px] font-medium text-zinc-600 dark:text-zinc-400 mb-1">
            <span>{t("Brightness")}</span>
            <span>{Math.round(folderLit * 100)}%</span>
          </div>
          <input
            type="range"
            min="15"
            max="90"
            value={Math.round(folderLit * 100)}
            onChange={(e) => onChangeLit(Number(e.target.value) / 100)}
            className="w-full accent-blue-600 cursor-pointer h-1.5 bg-zinc-200 dark:bg-zinc-700 rounded-lg"
          />
        </div>
      </div>
    </div>
  );
}
