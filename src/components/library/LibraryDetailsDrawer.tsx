import { useState } from "react";
import { Check, ChevronDown, FileWarning, Unlink, Wand2, X } from "lucide-react";
import { useLanguage } from "../../lib/i18n";
import type { LibraryCollection, LibraryIconView } from "../../lib/types";
import { formatBytes, formatShortDate, friendlySourceLabel } from "./libraryUtils";

interface LibraryDetailsDrawerProps {
  focusedIcon: LibraryIconView;
  collections: LibraryCollection[];
  brokenPreviewIds: Set<string>;
  renameValue: string;
  isRenaming: boolean;
  isDeleting: boolean;
  onClose: () => void;
  onMarkPreviewBroken: (iconId: string) => void;
  onRemoveMissingEntry: (iconId: string) => void;
  onChangeRenameValue: (value: string) => void;
  onSubmitRename: () => void;
  onToggleMembership: (icon: LibraryIconView, collectionId: string) => void;
  onActivateIcon: (icon: LibraryIconView) => void;
  onEditDesignInStudio?: (icon: LibraryIconView) => void;
  onDetachFromPack: (icon: LibraryIconView) => void;
  onRequestDeleteIcon: (iconId: string) => void;
}

export function LibraryDetailsDrawer({
  focusedIcon,
  collections,
  brokenPreviewIds,
  renameValue,
  isRenaming,
  isDeleting,
  onClose,
  onMarkPreviewBroken,
  onRemoveMissingEntry,
  onChangeRenameValue,
  onSubmitRename,
  onToggleMembership,
  onActivateIcon,
  onEditDesignInStudio,
  onDetachFromPack,
  onRequestDeleteIcon,
}: LibraryDetailsDrawerProps) {
  const { t } = useLanguage();
  const [showTechDetails, setShowTechDetails] = useState(false);

  return (
    <>
      <div
        onClick={onClose}
        className="absolute inset-0 z-20 bg-black/25 backdrop-blur-[1px] rounded-xl @4xl:hidden"
      />
      <aside className="absolute inset-y-0 right-0 z-30 w-72 max-w-[92%] shadow-2xl @4xl:static @4xl:w-64 @4xl:z-auto @4xl:shadow-none shrink-0 bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-800 rounded-xl p-3 flex flex-col gap-2.5 overflow-y-auto text-xs">
        <div className="flex items-center justify-between">
          <span className="text-[11px] font-semibold uppercase tracking-wider text-zinc-500">
            {t("Icon Details")}
          </span>
          <button
            type="button"
            onClick={onClose}
            aria-label={t("Close details")}
            className="p-1 text-zinc-400 hover:text-zinc-600 rounded-lg hover:bg-zinc-100 dark:hover:bg-zinc-800 cursor-pointer"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>

        <div className="flex items-center gap-3 p-2.5 rounded-xl bg-zinc-50 dark:bg-zinc-950/60 border border-zinc-200 dark:border-zinc-800">
          {focusedIcon.preview_data_url && !brokenPreviewIds.has(focusedIcon.id) ? (
            <img
              src={focusedIcon.preview_data_url}
              alt={focusedIcon.display_name}
              onError={() => onMarkPreviewBroken(focusedIcon.id)}
              className={`w-12 h-12 object-contain shrink-0 ${
                focusedIcon.file_exists === false ? "opacity-55 grayscale" : ""
              }`}
            />
          ) : (
            <div className="w-12 h-12 rounded bg-zinc-200 dark:bg-zinc-800 flex items-center justify-center text-[10px]">
              ICO
            </div>
          )}
          <div className="min-w-0 flex-1 text-[11px] text-zinc-500 space-y-0.5">
            <div className="font-semibold text-zinc-800 dark:text-zinc-200 truncate">
              {friendlySourceLabel(focusedIcon.source_type)}
            </div>
            <div>
              {focusedIcon.variant_count === 1
                ? t("1 size (up to {dim}px)", { dim: focusedIcon.max_dimension })
                : t("{count} sizes (up to {dim}px)", {
                    count: focusedIcon.variant_count,
                    dim: focusedIcon.max_dimension,
                  })}
            </div>
            <div>{formatBytes(focusedIcon.byte_size)}</div>
          </div>
        </div>

        {(focusedIcon.file_exists === false || brokenPreviewIds.has(focusedIcon.id)) && (
          <div className="p-2.5 rounded-xl border border-amber-300 dark:border-amber-500/40 bg-amber-50 dark:bg-amber-500/10 text-[11px] text-amber-800 dark:text-amber-200 space-y-2">
            <div className="flex items-start gap-1.5">
              <FileWarning className="w-3.5 h-3.5 shrink-0 mt-0.5 text-amber-600 dark:text-amber-400" />
              <span>{t("Icon file on disk is missing or inaccessible.")}</span>
            </div>
            <button
              type="button"
              disabled={isDeleting}
              onClick={() => onRemoveMissingEntry(focusedIcon.id)}
              className="w-full py-1 px-2 rounded-lg bg-amber-600 hover:bg-amber-700 text-white font-semibold cursor-pointer disabled:opacity-50"
            >
              {t("Remove missing entry")}
            </button>
          </div>
        )}

        <div className="space-y-1">
          <label className="text-[11px] font-medium text-zinc-500">{t("Name")}</label>
          <div className="flex gap-1">
            <input
              type="text"
              value={renameValue}
              onChange={(e) => onChangeRenameValue(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") onSubmitRename();
              }}
              className="flex-1 min-w-0 px-2 py-1 rounded-lg bg-zinc-50 dark:bg-zinc-950 border border-zinc-200 dark:border-zinc-700 text-xs"
            />
            <button
              type="button"
              disabled={
                isRenaming ||
                !renameValue.trim() ||
                renameValue.trim() === focusedIcon.display_name
              }
              onClick={onSubmitRename}
              aria-label={t("Save rename")}
              className="px-2 py-1 rounded-lg bg-indigo-500 disabled:opacity-40 text-white cursor-pointer"
            >
              <Check className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>

        {/* Collections membership pills */}
        <div className="space-y-1 pt-1 border-t border-zinc-200 dark:border-zinc-800">
          <div className="text-[11px] font-medium text-zinc-500">{t("Collections")}</div>
          {collections.length === 0 ? (
            <div className="text-[11px] text-zinc-400">{t("No collections created yet.")}</div>
          ) : (
            <div className="flex flex-wrap gap-1">
              {collections.map((col) => {
                const active = focusedIcon.collection_ids.includes(col.id);
                return (
                  <button
                    key={col.id}
                    type="button"
                    onClick={() => onToggleMembership(focusedIcon, col.id)}
                    className={`px-2 py-0.5 rounded-full text-[11px] border cursor-pointer ${
                      active
                        ? "bg-indigo-500 text-white border-indigo-500"
                        : "bg-zinc-50 dark:bg-zinc-800 border-zinc-200 dark:border-zinc-700 text-zinc-600 dark:text-zinc-300"
                    }`}
                  >
                    {col.name}
                  </button>
                );
              })}
            </div>
          )}
        </div>

        {/* Collapsible Technical Info */}
        <div className="pt-1 border-t border-zinc-200 dark:border-zinc-800">
          <button
            type="button"
            onClick={() => setShowTechDetails((v) => !v)}
            className="w-full flex items-center justify-between text-[11px] font-medium text-zinc-500 hover:text-zinc-800 dark:hover:text-zinc-200 cursor-pointer"
          >
            <span>{t("Technical details")}</span>
            <ChevronDown
              className={`w-3.5 h-3.5 transition-transform ${showTechDetails ? "rotate-180" : ""}`}
            />
          </button>
          {showTechDetails && (
            <div className="mt-1.5 space-y-1 text-[11px] text-zinc-600 dark:text-zinc-400">
              <div>
                <span className="font-medium text-zinc-800 dark:text-zinc-200">{t("Source:")}</span>{" "}
                {focusedIcon.provider_id}
              </div>
              {focusedIcon.attribution && (
                <div>
                  <span className="font-medium text-zinc-800 dark:text-zinc-200">
                    {t("Attribution:")}
                  </span>{" "}
                  {focusedIcon.attribution}
                </div>
              )}
              <div>
                <span className="font-medium text-zinc-800 dark:text-zinc-200">{t("Usage:")}</span>{" "}
                {t("{count} application(s) (last: {date})", {
                  count: focusedIcon.use_count,
                  date: formatShortDate(focusedIcon.last_used_at),
                })}
              </div>
              <div className="truncate" title={focusedIcon.sha256}>
                <span className="font-medium text-zinc-800 dark:text-zinc-200">SHA-256:</span>{" "}
                {focusedIcon.sha256.slice(0, 14)}...
              </div>
              {focusedIcon.preserved_original_ico && (
                <div className="text-emerald-600 dark:text-emerald-400 font-medium">
                  {t("Original multi-res ICO preserved")}
                </div>
              )}
              {focusedIcon.is_legacy_preserved && (
                <div className="text-amber-600 dark:text-amber-400 font-medium">
                  {t("Preserved at original folder path")}
                </div>
              )}
            </div>
          )}
        </div>

        <div className="pt-2 border-t border-zinc-200 dark:border-zinc-800 flex flex-col gap-1.5 mt-auto">
          <button
            type="button"
            onClick={() => onActivateIcon(focusedIcon)}
            className="w-full py-1.5 rounded-lg bg-indigo-500 hover:bg-indigo-600 text-white font-semibold cursor-pointer"
          >
            {t("Use This Icon")}
          </button>
          {focusedIcon.design_json && onEditDesignInStudio && (
            <button
              type="button"
              onClick={() => onEditDesignInStudio(focusedIcon)}
              className="w-full py-1.5 rounded-lg border border-indigo-300 dark:border-indigo-500/40 text-indigo-700 dark:text-indigo-300 hover:bg-indigo-50 dark:hover:bg-indigo-500/10 flex items-center justify-center gap-1.5 font-medium cursor-pointer"
            >
              <Wand2 className="w-3.5 h-3.5" />
              <span>{t("Edit in Designer")}</span>
            </button>
          )}
          {focusedIcon.provider_id.startsWith("pack:") && (
            <button
              type="button"
              onClick={() => onDetachFromPack(focusedIcon)}
              title={t(
                "Detach this icon from its source pack so future updates or uninstalls preserve it as your own copy"
              )}
              className="w-full py-1.5 rounded-lg border border-blue-300 dark:border-blue-500/30 text-blue-600 dark:text-blue-400 hover:bg-blue-50 dark:hover:bg-blue-500/10 flex items-center justify-center gap-1.5 cursor-pointer"
            >
              <Unlink className="w-3.5 h-3.5" />
              <span>{t("Detach from Pack")}</span>
            </button>
          )}
          <button
            type="button"
            onClick={() => onRequestDeleteIcon(focusedIcon.id)}
            className="w-full py-1.5 rounded-lg border border-red-300 dark:border-red-500/30 text-red-600 dark:text-red-400 hover:bg-red-50 dark:hover:bg-red-500/10 cursor-pointer"
          >
            {t("Remove from Library...")}
          </button>
        </div>
      </aside>
    </>
  );
}
