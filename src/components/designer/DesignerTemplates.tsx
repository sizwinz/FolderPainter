import { Trash2 } from "lucide-react";
import { BUILTIN_DESIGN_PRESETS, type DesignPresetItem } from "../../lib/designerPresets";
import { useLanguage } from "../../lib/i18n";

interface DesignerTemplatesProps {
  presetNameInput: string;
  customPresets: DesignPresetItem[];
  onChangePresetNameInput: (value: string) => void;
  onSavePreset: () => void;
  onApplyPreset: (preset: DesignPresetItem) => void;
  onDeleteCustomPreset: (presetId: string) => void;
}

export function DesignerTemplates({
  presetNameInput,
  customPresets,
  onChangePresetNameInput,
  onSavePreset,
  onApplyPreset,
  onDeleteCustomPreset,
}: DesignerTemplatesProps) {
  const { t } = useLanguage();

  return (
    <div className="space-y-4">
      <div>
        <h3 className="text-sm font-semibold text-zinc-900 dark:text-zinc-100">
          {t("Design Presets")}
        </h3>
        <p className="text-xs text-zinc-500">
          {t(
            "Apply a curated starting composition or save your current layered setup locally for reuse."
          )}
        </p>
      </div>

      <div className="flex gap-2">
        <input
          type="text"
          value={presetNameInput}
          onChange={(e) => onChangePresetNameInput(e.target.value)}
          placeholder={t("Preset name (e.g. Backend Services)")}
          className="flex-1 px-2.5 py-1.5 text-xs rounded-lg border border-zinc-200 dark:border-zinc-700 bg-zinc-50 dark:bg-zinc-950"
        />
        <button
          type="button"
          disabled={!presetNameInput.trim()}
          onClick={onSavePreset}
          className="px-3 py-1.5 rounded-lg bg-blue-600 hover:bg-blue-700 disabled:opacity-40 text-white text-xs font-semibold cursor-pointer"
        >
          {t("Save Current as Preset")}
        </button>
      </div>

      <div className="grid grid-cols-1 @lg:grid-cols-2 gap-2.5">
        {[...BUILTIN_DESIGN_PRESETS, ...customPresets].map((preset) => (
          <div
            key={preset.id}
            className="p-3 rounded-xl border border-zinc-200 dark:border-zinc-800 bg-zinc-50/70 dark:bg-zinc-900 flex items-center justify-between gap-2"
          >
            <button
              type="button"
              onClick={() => onApplyPreset(preset)}
              className="flex-1 text-left cursor-pointer"
            >
              <div className="text-xs font-semibold text-zinc-900 dark:text-zinc-100">
                {preset.name}
              </div>
              <div className="text-[11px] text-zinc-500">
                {preset.isBuiltin ? t("Built-in") : t("Saved Custom Preset")}
                {preset.doc.badgeText ? ` | "${preset.doc.badgeText}"` : ""}
              </div>
            </button>
            {!preset.isBuiltin && (
              <button
                type="button"
                onClick={() => onDeleteCustomPreset(preset.id)}
                aria-label={t("Delete preset {name}", { name: preset.name })}
                className="p-1 text-zinc-400 hover:text-red-500 cursor-pointer"
              >
                <Trash2 className="w-3.5 h-3.5" />
              </button>
            )}
          </div>
        ))}
      </div>
    </div>
  );
}
