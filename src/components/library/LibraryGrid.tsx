import type { KeyboardEvent, MouseEvent, RefObject } from "react";
import {
  ArrowDown,
  ArrowUp,
  CheckSquare,
  FileWarning,
  FolderOpen,
  Heart,
  Info,
  Pin,
  Square,
  Trash2,
} from "lucide-react";
import { useLanguage } from "../../lib/i18n";
import type { LibraryCollection, LibraryIconView } from "../../lib/types";
import type { SmartFilter } from "./libraryUtils";

interface LibraryGridProps {
  smartFilter: SmartFilter;
  activeCollection: LibraryCollection | null;
  activeCollectionIndex: number;
  collectionsCount: number;
  focusedIcon: LibraryIconView | null;
  showDetailsDrawer: boolean;
  loadError: string | null;
  isLoading: boolean;
  searchText: string;
  icons: LibraryIconView[];
  visibleIcons: LibraryIconView[];
  selectedIds: Set<string>;
  selectedIconPath: string | null;
  focusedIconId: string | null;
  brokenPreviewIds: Set<string>;
  gridRef: RefObject<HTMLDivElement | null>;
  loadMoreRef: RefObject<HTMLDivElement | null>;
  onMoveCollectionOrder: (idx: number, delta: -1 | 1) => void;
  onRequestDeleteCollection: (col: LibraryCollection) => void;
  onStartEditCollection: (col: LibraryCollection) => void;
  onOpenDetails: () => void;
  onOpenImportPanel: () => void;
  onImportToCollection?: () => void;
  onGoToStudio?: () => void;
  onGridKeyDown: (e: KeyboardEvent, idx: number) => void;
  onCardClick: (icon: LibraryIconView, idx: number, e: MouseEvent) => void;
  onToggleSelectId: (id: string) => void;
  onInspectIcon: (iconId: string) => void;
  onTogglePinned: (icon: LibraryIconView) => void;
  onToggleFavorite: (ids: string[], nextFav: boolean) => void;
  onMarkPreviewBroken: (iconId: string) => void;
  onShowMore: () => void;
  gridSizePx?: number;
}

export function LibraryGrid({
  smartFilter,
  activeCollection,
  activeCollectionIndex,
  collectionsCount,
  focusedIcon,
  showDetailsDrawer,
  loadError,
  isLoading,
  searchText,
  icons,
  visibleIcons,
  selectedIds,
  selectedIconPath,
  focusedIconId,
  brokenPreviewIds,
  gridRef,
  loadMoreRef,
  onMoveCollectionOrder,
  onRequestDeleteCollection,
  onStartEditCollection,
  onOpenDetails,
  onOpenImportPanel,
  onImportToCollection,
  onGoToStudio,
  onGridKeyDown,
  onCardClick,
  onToggleSelectId,
  onInspectIcon,
  onTogglePinned,
  onToggleFavorite,
  onMarkPreviewBroken,
  onShowMore,
  gridSizePx = 112,
}: LibraryGridProps) {
  const { t } = useLanguage();
  const iconPx = Math.max(36, Math.round(gridSizePx * 0.44));

  return (
    <div className="flex-1 min-w-0 flex flex-col gap-2 min-h-0">
      {smartFilter === "collection" && activeCollection && (
        <div className="shrink-0 flex items-center justify-between gap-2 px-3 py-2 rounded-lg bg-zinc-100/80 dark:bg-zinc-800/60 border border-zinc-200 dark:border-zinc-700 text-xs">
          <div className="min-w-0">
            <div className="font-semibold truncate">{activeCollection.name}</div>
            {activeCollection.description && (
              <div className="text-[11px] text-zinc-500 truncate">
                {activeCollection.description}
              </div>
            )}
          </div>
          <div className="flex items-center gap-1 shrink-0">
            {activeCollectionIndex >= 0 && (
              <>
                <button
                  type="button"
                  disabled={activeCollectionIndex === 0}
                  onClick={() => onMoveCollectionOrder(activeCollectionIndex, -1)}
                  aria-label={t("Move {name} up", { name: activeCollection.name })}
                  title={t("Move {name} up", { name: activeCollection.name })}
                  className="@xl:hidden p-1 rounded border border-zinc-300 dark:border-zinc-600 text-zinc-600 dark:text-zinc-300 hover:bg-white dark:hover:bg-zinc-700 disabled:opacity-30 cursor-pointer"
                >
                  <ArrowUp className="w-3.5 h-3.5" />
                </button>
                <button
                  type="button"
                  disabled={activeCollectionIndex === collectionsCount - 1}
                  onClick={() => onMoveCollectionOrder(activeCollectionIndex, 1)}
                  aria-label={t("Move {name} down", { name: activeCollection.name })}
                  title={t("Move {name} down", { name: activeCollection.name })}
                  className="@xl:hidden p-1 rounded border border-zinc-300 dark:border-zinc-600 text-zinc-600 dark:text-zinc-300 hover:bg-white dark:hover:bg-zinc-700 disabled:opacity-30 cursor-pointer"
                >
                  <ArrowDown className="w-3.5 h-3.5" />
                </button>
                <button
                  type="button"
                  onClick={() => onRequestDeleteCollection(activeCollection)}
                  aria-label={t("Delete {name}", { name: activeCollection.name })}
                  title={t("Delete {name}", { name: activeCollection.name })}
                  className="@xl:hidden p-1 rounded border border-red-300 dark:border-red-500/40 text-red-500 hover:bg-red-50 dark:hover:bg-red-500/10 cursor-pointer"
                >
                  <Trash2 className="w-3.5 h-3.5" />
                </button>
              </>
            )}
            <button
              type="button"
              onClick={() => (onImportToCollection ? onImportToCollection() : onOpenImportPanel())}
              className="px-2.5 py-1 rounded bg-indigo-500 hover:bg-indigo-600 text-white text-[11px] font-semibold cursor-pointer"
            >
              {t("Import Here")}
            </button>
            <button
              type="button"
              onClick={() => onStartEditCollection(activeCollection)}
              className="px-2 py-1 rounded border border-zinc-300 dark:border-zinc-600 text-[11px] hover:bg-white dark:hover:bg-zinc-700 cursor-pointer"
            >
              {t("Edit Collection")}
            </button>
          </div>
        </div>
      )}

      {focusedIcon && !showDetailsDrawer && (
        <div className="shrink-0 flex items-center justify-between gap-2 px-3 py-1.5 rounded-xl bg-indigo-50/70 dark:bg-indigo-500/10 border border-indigo-200/80 dark:border-indigo-500/30 text-xs">
          <div className="flex items-center gap-2 min-w-0">
            {focusedIcon.preview_data_url && (
              <img
                src={focusedIcon.preview_data_url}
                alt=""
                className="w-5 h-5 object-contain shrink-0"
              />
            )}
            <span className="font-semibold text-zinc-800 dark:text-zinc-100 truncate">
              {focusedIcon.display_name}
            </span>
          </div>
          <div className="flex items-center gap-1 shrink-0">
            <button
              type="button"
              onClick={onOpenDetails}
              className="px-2.5 py-1 rounded-lg bg-white dark:bg-zinc-800 border border-zinc-200 dark:border-zinc-700 text-[11px] font-medium hover:bg-zinc-100 dark:hover:bg-zinc-700 flex items-center gap-1 cursor-pointer"
            >
              <Info className="w-3 h-3 text-indigo-500" />
              <span>{t("Details")}</span>
            </button>
          </div>
        </div>
      )}

      {loadError ? (
        <div className="p-4 rounded-xl border border-red-300 dark:border-red-500/40 bg-red-50 dark:bg-red-500/10 text-xs text-red-700 dark:text-red-300">
          {loadError}
        </div>
      ) : isLoading ? (
        <div className="grid grid-cols-[repeat(auto-fill,minmax(112px,1fr))] gap-2.5">
          {Array.from({ length: 8 }).map((_, i) => (
            <div
              key={i}
              className="h-28 rounded-xl bg-zinc-200/60 dark:bg-zinc-800/50 animate-pulse"
            />
          ))}
        </div>
      ) : icons.length === 0 ? (
        <div className="flex-1 flex flex-col items-center justify-center text-center p-6 rounded-xl border border-dashed border-zinc-200 dark:border-zinc-800 bg-zinc-50/50 dark:bg-zinc-900/30">
          <FolderOpen className="w-9 h-9 text-zinc-400 mb-2" />
          <p className="text-sm font-bold text-zinc-700 dark:text-zinc-200">
            {searchText.trim() ? t("No icons match your search") : t("No saved icons yet")}
          </p>
          <p className="text-xs text-zinc-500 dark:text-zinc-400 max-w-sm mt-1">
            {t("Add pictures or .ico files from your computer, or save colors and designs here.")}
          </p>
          <div className="flex flex-wrap gap-2 mt-4">
            <button
              type="button"
              onClick={onOpenImportPanel}
              className="px-3.5 py-1.5 rounded-xl bg-indigo-500 hover:bg-indigo-600 text-white text-xs font-semibold cursor-pointer"
            >
              {t("Add Icons")}
            </button>
            {onGoToStudio && (
              <button
                type="button"
                onClick={onGoToStudio}
                className="px-3.5 py-1.5 rounded-xl border border-zinc-300 dark:border-zinc-700 text-xs font-medium hover:bg-zinc-100 dark:hover:bg-zinc-800 cursor-pointer"
              >
                {t("Browse Colors")}
              </button>
            )}
          </div>
        </div>
      ) : (
        <div
          ref={gridRef}
          data-icon-grid
          className="flex-1 min-h-0 overflow-y-auto grid gap-2.5 content-start pr-1"
          style={{ gridTemplateColumns: `repeat(auto-fill,minmax(${gridSizePx}px,1fr))` }}
        >
          {visibleIcons.map((icon, idx) => {
            const isSelected = selectedIds.has(icon.id);
            const isActivePath =
              selectedIconPath !== null &&
              selectedIconPath.toLowerCase() === icon.file_path.toLowerCase();
            const isFocused = focusedIconId === icon.id || isActivePath;
            return (
              <div
                key={icon.id}
                data-icon-card
                tabIndex={0}
                aria-selected={isSelected}
                onKeyDown={(e) => onGridKeyDown(e, idx)}
                onClick={(e) => onCardClick(icon, idx, e)}
                className={`group relative rounded-xl p-2.5 border text-left transition-all cursor-pointer flex flex-col items-center gap-1.5 outline-none focus:ring-2 focus:ring-indigo-500 ${
                  isSelected
                    ? "border-indigo-500 ring-2 ring-indigo-500/30 bg-indigo-50/80 dark:bg-indigo-500/20 shadow-sm"
                    : isFocused
                      ? "border-indigo-500 bg-indigo-50/70 dark:bg-indigo-500/15 shadow-sm"
                      : "border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900/70 hover:border-zinc-300 dark:hover:border-zinc-700"
                }`}
              >
                {/* Selection checkbox + Favorite / Pin top bar */}
                <div className="w-full flex items-center justify-between gap-1">
                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation();
                      onToggleSelectId(icon.id);
                    }}
                    aria-label={t("Select {name}", { name: icon.display_name })}
                    className="p-0.5 text-zinc-400 hover:text-indigo-500 cursor-pointer"
                  >
                    {isSelected ? (
                      <CheckSquare className="w-3.5 h-3.5 text-indigo-500" />
                    ) : (
                      <Square className="w-3.5 h-3.5 opacity-60 group-hover:opacity-100" />
                    )}
                  </button>

                  <div className="flex items-center gap-0.5">
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        onInspectIcon(icon.id);
                      }}
                      title={t("Icon Details")}
                      aria-label={`${t("Icon Details")}: ${icon.display_name}`}
                      className={`p-0.5 rounded cursor-pointer ${
                        isFocused && showDetailsDrawer
                          ? "text-indigo-500"
                          : "text-zinc-400 opacity-50 group-hover:opacity-100 hover:text-indigo-500"
                      }`}
                    >
                      <Info className="w-3.5 h-3.5" />
                    </button>
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        onTogglePinned(icon);
                      }}
                      title={
                        icon.pinned_order != null
                          ? t("Pinned to Windows Context Menu (click to unpin)")
                          : t("Pin to Windows Context Menu")
                      }
                      aria-label={t("Pin {name}", { name: icon.display_name })}
                      className={`p-0.5 rounded cursor-pointer ${
                        icon.pinned_order != null
                          ? "text-indigo-500"
                          : "text-zinc-400 opacity-50 group-hover:opacity-100 hover:text-indigo-500"
                      }`}
                    >
                      <Pin className="w-3.5 h-3.5" />
                    </button>
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        onToggleFavorite([icon.id], !icon.is_favorite);
                      }}
                      aria-label={t("Toggle favorite {name}", { name: icon.display_name })}
                      className={`p-0.5 rounded cursor-pointer ${
                        icon.is_favorite
                          ? "text-rose-500"
                          : "text-zinc-400 opacity-50 group-hover:opacity-100 hover:text-rose-500"
                      }`}
                    >
                      <Heart
                        className={`w-3.5 h-3.5 ${icon.is_favorite ? "fill-rose-500" : ""}`}
                      />
                    </button>
                  </div>
                </div>

                {icon.preview_data_url && !brokenPreviewIds.has(icon.id) ? (
                  <img
                    src={icon.preview_data_url}
                    alt={icon.display_name}
                    loading="lazy"
                    decoding="async"
                    onError={() => onMarkPreviewBroken(icon.id)}
                    style={{ width: iconPx, height: iconPx }}
                    className={`object-contain ${
                      icon.file_exists === false ? "opacity-55 grayscale" : ""
                    }`}
                  />
                ) : (
                  <div
                    style={{ width: iconPx, height: iconPx }}
                    className="rounded-lg bg-zinc-100 dark:bg-zinc-800 flex items-center justify-center text-[10px] font-bold text-zinc-400"
                  >
                    ICO
                  </div>
                )}

                <div className="w-full text-center px-1 space-y-0.5">
                  <div className="text-xs font-semibold text-zinc-800 dark:text-zinc-100 truncate">
                    {icon.display_name}
                  </div>
                  {(icon.file_exists === false || brokenPreviewIds.has(icon.id)) && (
                    <span className="inline-flex items-center gap-0.5 px-1.5 py-0.2 rounded bg-amber-100 dark:bg-amber-950/60 text-amber-700 dark:text-amber-300 text-[10px] font-medium">
                      <FileWarning className="w-2.5 h-2.5 shrink-0" />
                      {t("Missing")}
                    </span>
                  )}
                </div>
              </div>
            );
          })}

          {visibleIcons.length < icons.length && (
            <div
              ref={loadMoreRef}
              className="col-span-full flex items-center justify-between gap-2 py-2 px-3 rounded-lg bg-zinc-50 dark:bg-zinc-900/50 border border-zinc-200 dark:border-zinc-800 text-xs text-zinc-500"
            >
              <span>
                {t("Showing {shown} of {total} icons", {
                  shown: visibleIcons.length,
                  total: icons.length,
                })}
              </span>
              <button
                type="button"
                onClick={onShowMore}
                className="px-3 py-1 rounded-md bg-indigo-500 hover:bg-indigo-600 text-white font-medium cursor-pointer"
              >
                {t("Show more")}
              </button>
            </div>
          )}
        </div>
      )}
    </div>
  );
}
