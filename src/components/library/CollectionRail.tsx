import {
  ArrowDown,
  ArrowUp,
  Heart,
  History,
  Layers,
  Pin,
  Plus,
  Sparkles,
  Trash2,
  Upload,
} from "lucide-react";
import { useLanguage } from "../../lib/i18n";
import type { LibraryCollection } from "../../lib/types";
import type { SmartFilter } from "./libraryUtils";

interface CollectionRailProps {
  smartFilter: SmartFilter;
  activeCollectionId: string | null;
  collections: LibraryCollection[];
  showNewCollection: boolean;
  newColName: string;
  newColDesc: string;
  onSelectSmartFilter: (filter: SmartFilter) => void;
  onSelectCollection: (collectionId: string) => void;
  onToggleShowNewCollection: () => void;
  onCancelNewCollection: () => void;
  onChangeNewColName: (value: string) => void;
  onChangeNewColDesc: (value: string) => void;
  onCreateCollection: () => void;
  onMoveCollectionOrder: (idx: number, delta: -1 | 1) => void;
  onRequestDeleteCollection: (col: LibraryCollection) => void;
}

export function CollectionRail({
  smartFilter,
  activeCollectionId,
  collections,
  showNewCollection,
  newColName,
  newColDesc,
  onSelectSmartFilter,
  onSelectCollection,
  onToggleShowNewCollection,
  onCancelNewCollection,
  onChangeNewColName,
  onChangeNewColDesc,
  onCreateCollection,
  onMoveCollectionOrder,
  onRequestDeleteCollection,
}: CollectionRailProps) {
  const { t } = useLanguage();

  return (
    <>
      {/* Compact Horizontal Collections Strip for Narrow Windows */}
      <div className="flex @xl:hidden flex-col gap-2 shrink-0">
        <div className="flex items-center gap-1.5 overflow-x-auto no-scrollbar pb-0.5">
          {(
            [
              ["all", t("All"), Layers],
              ["favorites", t("Favorites"), Heart],
              ["recent", t("Recent"), History],
              ["pinned", t("Pinned"), Pin],
              ["imported", t("Imported"), Upload],
              ["studio", t("Studio"), Sparkles],
            ] as const
          ).map(([key, label, IconComp]) => (
            <button
              key={key}
              type="button"
              onClick={() => onSelectSmartFilter(key)}
              className={`px-2.5 py-1 rounded-lg text-[11px] font-medium flex items-center gap-1.5 shrink-0 transition-colors cursor-pointer border ${
                smartFilter === key
                  ? "bg-indigo-500/15 border-indigo-400/50 text-indigo-700 dark:text-indigo-300"
                  : "bg-white dark:bg-zinc-900 border-zinc-200 dark:border-zinc-800 text-zinc-700 dark:text-zinc-300 hover:bg-zinc-100 dark:hover:bg-zinc-800"
              }`}
            >
              <IconComp className="w-3 h-3 shrink-0" />
              <span>{label}</span>
            </button>
          ))}

          {collections.map((col) => (
            <button
              key={col.id}
              type="button"
              onClick={() => onSelectCollection(col.id)}
              className={`px-2.5 py-1 rounded-lg text-[11px] font-medium flex items-center gap-1.5 shrink-0 transition-colors cursor-pointer border ${
                smartFilter === "collection" && activeCollectionId === col.id
                  ? "bg-indigo-500/15 border-indigo-400/50 text-indigo-700 dark:text-indigo-300"
                  : "bg-white dark:bg-zinc-900 border-zinc-200 dark:border-zinc-800 text-zinc-700 dark:text-zinc-300 hover:bg-zinc-100 dark:hover:bg-zinc-800"
              }`}
            >
              <span className="truncate max-w-[120px]">{col.name}</span>
              <span className="text-[10px] opacity-60">{col.icon_count}</span>
            </button>
          ))}

          <button
            type="button"
            onClick={onToggleShowNewCollection}
            aria-label={t("New collection")}
            title={t("New collection")}
            className="px-2 py-1 rounded-lg text-[11px] border border-dashed border-zinc-300 dark:border-zinc-700 text-zinc-500 hover:text-zinc-800 dark:hover:text-zinc-200 flex items-center gap-1 shrink-0 cursor-pointer"
          >
            <Plus className="w-3 h-3" />
          </button>
        </div>

        {showNewCollection && (
          <div className="p-2.5 rounded-xl bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-800 flex flex-wrap items-center gap-1.5">
            <input
              type="text"
              value={newColName}
              onChange={(e) => onChangeNewColName(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") onCreateCollection();
              }}
              placeholder={t("Collection name")}
              className="flex-1 min-w-[130px] px-2.5 py-1 text-xs rounded-lg bg-zinc-50 dark:bg-zinc-950 border border-zinc-200 dark:border-zinc-700"
            />
            <button
              type="button"
              disabled={!newColName.trim()}
              onClick={onCreateCollection}
              className="px-2.5 py-1 text-xs rounded-lg bg-indigo-500 text-white font-medium disabled:opacity-40 cursor-pointer"
            >
              {t("Create")}
            </button>
            <button
              type="button"
              onClick={onCancelNewCollection}
              className="px-2 py-1 text-xs text-zinc-500 cursor-pointer"
            >
              {t("Cancel")}
            </button>
          </div>
        )}
      </div>

      {/* Left Collections Rail for Standard & Desktop Windows */}
      <aside className="hidden @xl:flex @xl:w-44 @3xl:w-52 shrink-0 flex-col gap-2 bg-white dark:bg-zinc-900/60 border border-zinc-200 dark:border-zinc-800 rounded-xl p-2.5 overflow-y-auto">
        <div className="space-y-0.5">
          {(
            [
              ["all", t("All Saved Icons"), Layers],
              ["favorites", t("Favorites"), Heart],
              ["recent", t("Recently Used"), History],
              ["pinned", t("Pinned to Menu"), Pin],
              ["imported", t("Imported Icons"), Upload],
              ["studio", t("Studio & Presets"), Sparkles],
            ] as const
          ).map(([key, label, IconComp]) => (
            <button
              key={key}
              type="button"
              onClick={() => onSelectSmartFilter(key)}
              className={`w-full flex items-center gap-2 px-2.5 py-1.5 rounded-lg text-xs font-medium text-left transition-colors cursor-pointer ${
                smartFilter === key
                  ? "bg-indigo-500/15 text-indigo-700 dark:text-indigo-300"
                  : "text-zinc-700 dark:text-zinc-300 hover:bg-zinc-100 dark:hover:bg-zinc-800"
              }`}
            >
              <IconComp className="w-3.5 h-3.5 shrink-0" />
              <span className="truncate">{label}</span>
            </button>
          ))}
        </div>

        <div className="pt-2 border-t border-zinc-200 dark:border-zinc-800 flex items-center justify-between">
          <span className="text-[11px] font-semibold uppercase tracking-wider text-zinc-500">
            {t("Collections")}
          </span>
          <button
            type="button"
            onClick={onToggleShowNewCollection}
            aria-label={t("New collection")}
            title={t("Create new collection")}
            className="p-1 rounded hover:bg-zinc-100 dark:hover:bg-zinc-800 text-zinc-600 dark:text-zinc-300 cursor-pointer"
          >
            <Plus className="w-3.5 h-3.5" />
          </button>
        </div>

        {showNewCollection && (
          <div className="p-2 rounded-lg bg-zinc-50 dark:bg-zinc-950/60 border border-zinc-200 dark:border-zinc-800 space-y-1.5">
            <input
              type="text"
              value={newColName}
              onChange={(e) => onChangeNewColName(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") onCreateCollection();
              }}
              placeholder={t("Collection name")}
              className="w-full px-2 py-1 text-xs rounded bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-700"
            />
            <input
              type="text"
              value={newColDesc}
              onChange={(e) => onChangeNewColDesc(e.target.value)}
              placeholder={t("Optional description")}
              className="w-full px-2 py-1 text-xs rounded bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-700"
            />
            <div className="flex justify-end gap-1">
              <button
                type="button"
                onClick={onCancelNewCollection}
                className="px-2 py-1 text-[11px] text-zinc-500 cursor-pointer"
              >
                {t("Cancel")}
              </button>
              <button
                type="button"
                disabled={!newColName.trim()}
                onClick={onCreateCollection}
                className="px-2 py-1 text-[11px] rounded bg-indigo-500 text-white font-medium disabled:opacity-40 cursor-pointer"
              >
                {t("Create")}
              </button>
            </div>
          </div>
        )}

        {collections.length === 0 ? (
          <p className="text-[11px] text-zinc-400 px-1 py-2">
            {t("No collections yet. Group icons cleanly without duplicating files.")}
          </p>
        ) : (
          <div className="space-y-1">
            {collections.map((col, idx) => (
              <div
                key={col.id}
                className={`group flex items-center gap-1 px-2 py-1.5 rounded-lg text-xs transition-colors ${
                  smartFilter === "collection" && activeCollectionId === col.id
                    ? "bg-indigo-500/15 text-indigo-700 dark:text-indigo-300 font-medium"
                    : "hover:bg-zinc-100 dark:hover:bg-zinc-800 text-zinc-700 dark:text-zinc-300"
                }`}
              >
                <button
                  type="button"
                  onClick={() => onSelectCollection(col.id)}
                  title={col.description || col.name}
                  className="flex-1 min-w-0 text-left flex items-center justify-between gap-1 cursor-pointer"
                >
                  <span className="truncate">{col.name}</span>
                  <span className="text-[10px] text-zinc-400 shrink-0">{col.icon_count}</span>
                </button>
                <div className="opacity-0 pointer-events-none group-hover:opacity-100 group-hover:pointer-events-auto group-focus-within:opacity-100 group-focus-within:pointer-events-auto focus-within:opacity-100 focus-within:pointer-events-auto flex items-center gap-0.5 shrink-0 transition-opacity">
                  <button
                    type="button"
                    disabled={idx === 0}
                    onClick={() => onMoveCollectionOrder(idx, -1)}
                    aria-label={t("Move {name} up", { name: col.name })}
                    className="p-0.5 rounded hover:bg-zinc-200 dark:hover:bg-zinc-700 disabled:opacity-30 cursor-pointer"
                  >
                    <ArrowUp className="w-3 h-3" />
                  </button>
                  <button
                    type="button"
                    disabled={idx === collections.length - 1}
                    onClick={() => onMoveCollectionOrder(idx, 1)}
                    aria-label={t("Move {name} down", { name: col.name })}
                    className="p-0.5 rounded hover:bg-zinc-200 dark:hover:bg-zinc-700 disabled:opacity-30 cursor-pointer"
                  >
                    <ArrowDown className="w-3 h-3" />
                  </button>
                  <button
                    type="button"
                    onClick={() => onRequestDeleteCollection(col)}
                    aria-label={t("Delete {name}", { name: col.name })}
                    className="p-0.5 rounded hover:bg-red-500/20 text-red-500 cursor-pointer"
                  >
                    <Trash2 className="w-3 h-3" />
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}
      </aside>
    </>
  );
}
