import { EyeOff, Folder, Search, X } from "lucide-react";
import { useLanguage } from "../../lib/i18n";
import type { LegacyDiscoveryReport } from "../../lib/types";
import { Modal } from "../Modal";
import { isAutoColorLegacyItem } from "./libraryUtils";

interface LegacyDiscoveryModalProps {
  isOpen: boolean;
  legacyDiscovery: LegacyDiscoveryReport | null;
  legacyFilteredItems: LegacyDiscoveryReport["items"];
  legacyAutoColorCount: number;
  legacySearch: string;
  hideAutoColorLegacy: boolean;
  selectedLegacyPaths: Set<string>;
  isImportingLegacy: boolean;
  onClose: () => void;
  onChangeLegacySearch: (value: string) => void;
  onChangeHideAutoColorLegacy: (checked: boolean) => void;
  onSelectAllFiltered: () => void;
  onClearSelection: () => void;
  onTogglePath: (path: string) => void;
  onIgnoreLegacyDiscovery: () => void;
  onRegisterLegacyIcons: () => void;
}

export function LegacyDiscoveryModal({
  isOpen,
  legacyDiscovery,
  legacyFilteredItems,
  legacyAutoColorCount,
  legacySearch,
  hideAutoColorLegacy,
  selectedLegacyPaths,
  isImportingLegacy,
  onClose,
  onChangeLegacySearch,
  onChangeHideAutoColorLegacy,
  onSelectAllFiltered,
  onClearSelection,
  onTogglePath,
  onIgnoreLegacyDiscovery,
  onRegisterLegacyIcons,
}: LegacyDiscoveryModalProps) {
  const { t } = useLanguage();

  return (
    <Modal
      isOpen={Boolean(isOpen && legacyDiscovery)}
      onClose={onClose}
      canClose={!isImportingLegacy}
      labelledBy="legacy-discovery-modal-title"
      maxWidthClass="max-w-2xl"
      panelClassName="max-h-[85vh] flex flex-col p-4 gap-3 text-xs shadow-2xl"
    >
      {legacyDiscovery && (
        <>
          <div className="flex items-start justify-between gap-2 shrink-0">
            <div>
              <h3 id="legacy-discovery-modal-title" className="text-sm font-semibold">
                {t("Previous FolderPainter Icons Found")}
              </h3>
              <p className="text-zinc-600 dark:text-zinc-400 leading-relaxed mt-0.5">
                {t(
                  "Preview icons below and pick only the ones you want to add, without moving files or breaking existing folders."
                )}
              </p>
            </div>
            <button
              type="button"
              onClick={onClose}
              aria-label={t("Close")}
              className="p-1.5 rounded-lg text-zinc-500 hover:text-zinc-900 dark:hover:text-zinc-100 hover:bg-zinc-100 dark:hover:bg-zinc-800 cursor-pointer shrink-0"
            >
              <X className="w-4 h-4" />
            </button>
          </div>

          <div className="grid grid-cols-3 gap-2 text-center shrink-0">
            <div className="p-2 rounded-lg bg-zinc-50 dark:bg-zinc-950 border border-zinc-200 dark:border-zinc-800">
              <div className="text-sm font-bold">{legacyDiscovery.eligible_new_count}</div>
              <div className="text-[10px] text-zinc-500">{t("New to Register")}</div>
            </div>
            <div className="p-2 rounded-lg bg-zinc-50 dark:bg-zinc-950 border border-zinc-200 dark:border-zinc-800">
              <div className="text-sm font-bold">{legacyDiscovery.already_in_library_count}</div>
              <div className="text-[10px] text-zinc-500">{t("Already Listed")}</div>
            </div>
            <div className="p-2 rounded-lg bg-zinc-50 dark:bg-zinc-950 border border-zinc-200 dark:border-zinc-800">
              <div className="text-sm font-bold">{legacyDiscovery.unverified_cache_count}</div>
              <div className="text-[10px] text-zinc-500">{t("Unverified Cache")}</div>
            </div>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-2 shrink-0">
            <div className="relative flex-1 min-w-[160px]">
              <Search className="w-3.5 h-3.5 text-zinc-400 absolute left-2.5 top-1/2 -translate-y-1/2" />
              <input
                type="text"
                value={legacySearch}
                onChange={(e) => onChangeLegacySearch(e.target.value)}
                placeholder={t("Search found icons...")}
                className="w-full pl-8 pr-3 py-1.5 rounded-lg bg-zinc-50 dark:bg-zinc-950 border border-zinc-200 dark:border-zinc-800 text-xs focus:outline-none focus:ring-2 focus:ring-indigo-500"
              />
            </div>
            {legacyAutoColorCount > 0 && (
              <label className="inline-flex items-center gap-1.5 text-[11px] text-zinc-600 dark:text-zinc-300 cursor-pointer select-none">
                <input
                  type="checkbox"
                  checked={hideAutoColorLegacy}
                  onChange={(e) => onChangeHideAutoColorLegacy(e.target.checked)}
                  className="accent-indigo-500"
                />
                <span>
                  {t("Hide auto-generated color cache ({count})", {
                    count: legacyAutoColorCount,
                  })}
                </span>
              </label>
            )}
            <div className="flex items-center gap-1.5">
              <button
                type="button"
                onClick={onSelectAllFiltered}
                className="px-2 py-1 rounded-lg border border-zinc-200 dark:border-zinc-700 hover:bg-zinc-100 dark:hover:bg-zinc-800 text-[11px] font-medium cursor-pointer"
              >
                {t("Select all")}
              </button>
              {selectedLegacyPaths.size > 0 && (
                <button
                  type="button"
                  onClick={onClearSelection}
                  className="px-2 py-1 rounded-lg border border-zinc-200 dark:border-zinc-700 hover:bg-zinc-100 dark:hover:bg-zinc-800 text-[11px] font-medium cursor-pointer"
                >
                  {t("Clear selection")}
                </button>
              )}
            </div>
          </div>

          <div className="flex-1 min-h-[180px] overflow-y-auto border border-zinc-200 dark:border-zinc-800 rounded-xl divide-y divide-zinc-200 dark:divide-zinc-800">
            {legacyFilteredItems.length === 0 ? (
              <div className="p-6 text-center text-zinc-500">
                {t("No discovered icons match your current filter.")}
              </div>
            ) : (
              legacyFilteredItems.map((item) => {
                const checked = item.already_in_library || selectedLegacyPaths.has(item.file_path);
                const isAutoColor = isAutoColorLegacyItem(item);
                return (
                  <label
                    key={item.file_path}
                    className={`px-3 py-2 flex items-center gap-3 ${
                      item.already_in_library
                        ? "opacity-65 cursor-default"
                        : "hover:bg-zinc-50 dark:hover:bg-zinc-800/50 cursor-pointer"
                    }`}
                  >
                    <input
                      type="checkbox"
                      checked={checked}
                      disabled={item.already_in_library}
                      onChange={() => onTogglePath(item.file_path)}
                      className="accent-indigo-500 shrink-0"
                    />
                    <div className="w-9 h-9 rounded-lg bg-zinc-100 dark:bg-zinc-800 border border-zinc-200 dark:border-zinc-700 flex items-center justify-center shrink-0 overflow-hidden">
                      {item.preview_data_url ? (
                        <img
                          src={item.preview_data_url}
                          alt={item.display_name}
                          loading="lazy"
                          decoding="async"
                          className="w-7 h-7 object-contain"
                        />
                      ) : (
                        <Folder className="w-5 h-5 text-zinc-400" />
                      )}
                    </div>
                    <div className="min-w-0 flex-1">
                      <div className="font-medium text-zinc-900 dark:text-zinc-100 truncate">
                        {item.display_name}
                      </div>
                      <div className="text-[10px] text-zinc-500 truncate">{item.file_path}</div>
                    </div>
                    <span className="text-[10px] px-2 py-0.5 rounded-full bg-zinc-100 dark:bg-zinc-800 text-zinc-600 dark:text-zinc-300 shrink-0">
                      {item.already_in_library
                        ? t("Registered")
                        : !item.license_verified
                          ? t("Unverified")
                          : isAutoColor
                            ? t("Color Cache")
                            : t("Custom")}
                    </span>
                  </label>
                );
              })
            )}
          </div>

          <div className="flex flex-wrap items-center justify-between gap-2 pt-1 shrink-0">
            <button
              type="button"
              disabled={isImportingLegacy}
              onClick={onIgnoreLegacyDiscovery}
              className="px-3 py-1.5 rounded-lg border border-zinc-200 dark:border-zinc-700 text-zinc-600 dark:text-zinc-300 hover:bg-zinc-100 dark:hover:bg-zinc-800 inline-flex items-center gap-1.5 cursor-pointer"
            >
              <EyeOff className="w-3.5 h-3.5" />
              <span>{t("Never show")}</span>
            </button>
            <div className="flex items-center gap-2">
              <button
                type="button"
                disabled={isImportingLegacy}
                onClick={onClose}
                className="px-3 py-1.5 rounded-lg border border-zinc-200 dark:border-zinc-700 cursor-pointer"
              >
                {t("Close")}
              </button>
              <button
                type="button"
                disabled={isImportingLegacy || selectedLegacyPaths.size === 0}
                onClick={onRegisterLegacyIcons}
                className="px-3.5 py-1.5 rounded-lg bg-indigo-500 hover:bg-indigo-600 disabled:opacity-40 text-white font-semibold cursor-pointer"
              >
                {isImportingLegacy
                  ? t("Registering...")
                  : selectedLegacyPaths.size === 1
                    ? t("Add 1 to My Icons")
                    : t("Add {count} to My Icons", { count: selectedLegacyPaths.size })}
              </button>
            </div>
          </div>
        </>
      )}
    </Modal>
  );
}
