import React, { useState } from "react";
import {
  ArrowDown,
  ArrowUp,
  Check,
  Clock,
  FolderHeart,
  FolderPlus,
  Heart,
  Layers,
  PanelRightClose,
  Pencil,
  Pin,
  Plus,
  Trash2,
  X,
} from "lucide-react";
import { useLanguage } from "../lib/i18n";
import {
  libraryCreateCollection,
  libraryDeleteCollection,
  libraryReorderCollections,
  libraryUpdateCollection,
} from "../lib/invoke";
import type { LibraryCollection, MainTabType } from "../lib/types";
import type { SmartFilter } from "./library/libraryUtils";
import type { StatusMessage } from "../hooks/useFolderIcon";

interface CollectionsPanelProps {
  collections: LibraryCollection[];
  smartFilter: SmartFilter;
  activeCollectionId: string | null;
  currentTab: MainTabType;
  onSelectSmartFilter: (filter: SmartFilter) => void;
  onSelectCollection: (id: string) => void;
  onImportToCollection: (id: string) => void;
  onRefreshCollections: () => void;
  onShowStatus?: (msg: StatusMessage) => void;
  onClosePanel?: () => void;
}

export const CollectionsPanel: React.FC<CollectionsPanelProps> = ({
  collections,
  smartFilter,
  activeCollectionId,
  currentTab,
  onSelectSmartFilter,
  onSelectCollection,
  onImportToCollection,
  onRefreshCollections,
  onShowStatus,
  onClosePanel,
}) => {
  const { t } = useLanguage();
  const [showCreateForm, setShowCreateForm] = useState(false);
  const [newName, setNewName] = useState("");
  const [isBusy, setIsBusy] = useState(false);

  const [editingId, setEditingId] = useState<string | null>(null);
  const [editingName, setEditingName] = useState("");
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);

  const safeCollections = Array.isArray(collections) ? collections : [];

  const handleCreate = async () => {
    const trimmed = newName.trim();
    if (!trimmed || isBusy) return;
    setIsBusy(true);
    try {
      const created = await libraryCreateCollection(trimmed, null);
      setNewName("");
      setShowCreateForm(false);
      onRefreshCollections();
      onSelectCollection(created.id);
      onShowStatus?.({
        text: t('Created collection "{name}".', { name: created.name }),
        type: "success",
      });
    } catch (err: unknown) {
      onShowStatus?.({
        text: typeof err === "string" ? err : t("Failed creating collection."),
        type: "error",
      });
    } finally {
      setIsBusy(false);
    }
  };

  const handleRenameSubmit = async (col: LibraryCollection) => {
    const trimmed = editingName.trim();
    if (!trimmed || isBusy) return;
    setIsBusy(true);
    try {
      await libraryUpdateCollection(col.id, trimmed, col.description || null);
      setEditingId(null);
      setEditingName("");
      onRefreshCollections();
    } catch (err: unknown) {
      onShowStatus?.({
        text: typeof err === "string" ? err : t("Failed updating collection."),
        type: "error",
      });
    } finally {
      setIsBusy(false);
    }
  };

  const handleDelete = async (col: LibraryCollection) => {
    if (isBusy) return;
    setIsBusy(true);
    try {
      await libraryDeleteCollection(col.id);
      setConfirmDeleteId(null);
      if (activeCollectionId === col.id) {
        onSelectSmartFilter("all");
      }
      onRefreshCollections();
      onShowStatus?.({
        text: t('Deleted collection "{name}".', { name: col.name }),
        type: "info",
      });
    } catch (err: unknown) {
      onShowStatus?.({
        text: typeof err === "string" ? err : t("Failed deleting collection."),
        type: "error",
      });
    } finally {
      setIsBusy(false);
    }
  };

  const handleMoveOrder = async (idx: number, delta: -1 | 1) => {
    const targetIdx = idx + delta;
    if (targetIdx < 0 || targetIdx >= safeCollections.length || isBusy) return;
    const nextOrder = [...safeCollections];
    const [moved] = nextOrder.splice(idx, 1);
    nextOrder.splice(targetIdx, 0, moved);
    setIsBusy(true);
    try {
      await libraryReorderCollections(nextOrder.map((c) => c.id));
      onRefreshCollections();
    } catch {
      onShowStatus?.({ text: t("Failed reordering collections."), type: "error" });
    } finally {
      setIsBusy(false);
    }
  };

  const smartItems: Array<{
    key: Exclude<SmartFilter, "collection">;
    label: string;
    icon: React.ReactNode;
  }> = [
    { key: "all", label: t("All Icons"), icon: <Layers className="w-3.5 h-3.5" /> },
    { key: "favorites", label: t("Favorites"), icon: <Heart className="w-3.5 h-3.5 text-rose-500" /> },
    { key: "pinned", label: t("Pinned to Menu"), icon: <Pin className="w-3.5 h-3.5 text-indigo-500" /> },
    { key: "recent", label: t("Recents"), icon: <Clock className="w-3.5 h-3.5 text-blue-500" /> },
  ];

  return (
    <aside
      aria-label={t("Collections Panel")}
      className="w-56 xl:w-64 shrink-0 h-full border-l border-zinc-200/80 dark:border-zinc-800 bg-zinc-50/75 dark:bg-zinc-900/45 flex flex-col overflow-hidden"
    >
      <div className="px-3 py-2.5 border-b border-zinc-200/80 dark:border-zinc-800 flex items-center justify-between gap-2 shrink-0">
        <div className="flex items-center gap-1.5 min-w-0">
          <FolderHeart className="w-4 h-4 text-indigo-500 shrink-0" />
          <h2 className="text-xs font-bold text-zinc-900 dark:text-zinc-100 truncate">
            {t("Collections")}
          </h2>
        </div>
        <div className="flex items-center gap-1 shrink-0">
          <button
            type="button"
            onClick={() => setShowCreateForm((v) => !v)}
            aria-label={t("New Collection")}
            title={t("New Collection")}
            className="p-1 rounded-lg text-indigo-600 dark:text-indigo-400 hover:bg-indigo-50 dark:hover:bg-indigo-950/40 cursor-pointer"
          >
            <Plus className="w-3.5 h-3.5" />
          </button>
          {onClosePanel && (
            <button
              type="button"
              onClick={onClosePanel}
              aria-label={t("Hide collections panel")}
              title={t("Hide collections panel")}
              className="p-1 rounded-lg text-zinc-400 hover:text-zinc-700 dark:hover:text-zinc-200 hover:bg-zinc-200/60 dark:hover:bg-zinc-800 cursor-pointer"
            >
              <PanelRightClose className="w-3.5 h-3.5" />
            </button>
          )}
        </div>
      </div>

      {showCreateForm && (
        <div className="p-2.5 border-b border-zinc-200/80 dark:border-zinc-800 bg-white/90 dark:bg-zinc-900/90 space-y-1.5 shrink-0">
          <input
            type="text"
            value={newName}
            onChange={(e) => setNewName(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                void handleCreate();
              } else if (e.key === "Escape") {
                setShowCreateForm(false);
              }
            }}
            placeholder={t("Collection name")}
            aria-label={t("New collection name")}
            className="w-full px-2.5 py-1.5 text-xs rounded-lg bg-zinc-50 dark:bg-zinc-950 border border-zinc-200 dark:border-zinc-700 focus:outline-none focus:ring-2 focus:ring-indigo-500"
          />
          <div className="flex items-center justify-end gap-1.5">
            <button
              type="button"
              onClick={() => {
                setShowCreateForm(false);
                setNewName("");
              }}
              className="px-2 py-1 text-[11px] text-zinc-500 hover:text-zinc-800 dark:hover:text-zinc-200 cursor-pointer"
            >
              {t("Cancel")}
            </button>
            <button
              type="button"
              onClick={() => void handleCreate()}
              disabled={!newName.trim() || isBusy}
              className="px-2.5 py-1 text-[11px] font-semibold rounded-lg bg-indigo-500 hover:bg-indigo-600 text-white disabled:opacity-40 cursor-pointer"
            >
              {t("Create")}
            </button>
          </div>
        </div>
      )}

      <div className="flex-1 min-h-0 overflow-y-auto p-2.5 space-y-4">
        <div className="space-y-0.5">
          <div className="px-2 pb-1 text-[10px] font-semibold uppercase tracking-wider text-zinc-400">
            {t("Library Views")}
          </div>
          {smartItems.map((item) => {
            const isActive =
              currentTab === "my_library" && smartFilter === item.key && !activeCollectionId;
            return (
              <button
                key={item.key}
                type="button"
                onClick={() => onSelectSmartFilter(item.key)}
                className={`w-full px-2.5 py-1.5 rounded-xl text-xs font-medium flex items-center gap-2 transition-colors cursor-pointer ${
                  isActive
                    ? "bg-indigo-500/12 text-indigo-700 dark:text-indigo-300 font-semibold"
                    : "text-zinc-700 dark:text-zinc-300 hover:bg-zinc-200/60 dark:hover:bg-zinc-800/70"
                }`}
              >
                {item.icon}
                <span className="truncate">{item.label}</span>
              </button>
            );
          })}
        </div>

        <div className="space-y-1">
          <div className="px-2 flex items-center justify-between text-[10px] font-semibold uppercase tracking-wider text-zinc-400">
            <span>{t("My Collections")}</span>
            <span>{safeCollections.length}</span>
          </div>

          {safeCollections.length === 0 ? (
            <div className="px-2.5 py-3 rounded-xl border border-dashed border-zinc-200 dark:border-zinc-800 text-center space-y-1.5">
              <p className="text-[11px] text-zinc-500 dark:text-zinc-400">
                {t("Group icons and saved colors into collections.")}
              </p>
              <button
                type="button"
                onClick={() => setShowCreateForm(true)}
                className="px-2.5 py-1 text-[11px] font-semibold rounded-lg bg-white dark:bg-zinc-800 border border-zinc-200 dark:border-zinc-700 hover:bg-zinc-100 dark:hover:bg-zinc-700 text-indigo-600 dark:text-indigo-400 cursor-pointer"
              >
                {t("+ New Collection")}
              </button>
            </div>
          ) : (
            <div className="space-y-1">
              {safeCollections.map((col, idx) => {
                const isSelected =
                  smartFilter === "collection" && activeCollectionId === col.id;
                const isEditingThis = editingId === col.id;
                const isConfirmDelete = confirmDeleteId === col.id;

                return (
                  <div
                    key={col.id}
                    className={`group rounded-xl border transition-colors ${
                      isSelected
                        ? "border-indigo-400/70 dark:border-indigo-500/50 bg-indigo-50/80 dark:bg-indigo-950/30"
                        : "border-transparent hover:border-zinc-200 dark:hover:border-zinc-800 hover:bg-white/80 dark:hover:bg-zinc-800/50"
                    }`}
                  >
                    {isEditingThis ? (
                      <div className="p-1.5 flex items-center gap-1">
                        <input
                          type="text"
                          value={editingName}
                          onChange={(e) => setEditingName(e.target.value)}
                          onKeyDown={(e) => {
                            if (e.key === "Enter") {
                              e.preventDefault();
                              void handleRenameSubmit(col);
                            } else if (e.key === "Escape") {
                              setEditingId(null);
                            }
                          }}
                          aria-label={t("Rename {name}", { name: col.name })}
                          className="flex-1 min-w-0 px-2 py-1 text-xs rounded bg-white dark:bg-zinc-950 border border-indigo-400 focus:outline-none"
                        />
                        <button
                          type="button"
                          onClick={() => void handleRenameSubmit(col)}
                          aria-label={t("Save")}
                          className="p-1 text-emerald-600 hover:bg-emerald-500/10 rounded cursor-pointer"
                        >
                          <Check className="w-3.5 h-3.5" />
                        </button>
                        <button
                          type="button"
                          onClick={() => setEditingId(null)}
                          aria-label={t("Cancel")}
                          className="p-1 text-zinc-400 hover:text-zinc-600 rounded cursor-pointer"
                        >
                          <X className="w-3.5 h-3.5" />
                        </button>
                      </div>
                    ) : (
                      <div className="flex items-center gap-1 px-2 py-1.5">
                        <button
                          type="button"
                          data-collection-id={col.id}
                          onClick={() => onSelectCollection(col.id)}
                          title={col.description || col.name}
                          className="flex-1 min-w-0 text-left flex items-center justify-between gap-1.5 cursor-pointer"
                        >
                          <span
                            className={`text-xs truncate ${
                              isSelected
                                ? "font-semibold text-indigo-700 dark:text-indigo-300"
                                : "font-medium text-zinc-700 dark:text-zinc-200"
                            }`}
                          >
                            {col.name}
                          </span>
                          <span className="text-[10px] px-1.5 py-0.2 rounded-full bg-zinc-200/70 dark:bg-zinc-800 text-zinc-500 dark:text-zinc-400 shrink-0">
                            {col.icon_count}
                          </span>
                        </button>

                        <div className="flex items-center gap-0.5 shrink-0 opacity-0 group-hover:opacity-100 focus-within:opacity-100 transition-opacity">
                          <button
                            type="button"
                            onClick={() => onImportToCollection(col.id)}
                            aria-label={t("Import into {name}", { name: col.name })}
                            title={t("Import Here")}
                            className="p-1 rounded text-zinc-400 hover:text-indigo-600 hover:bg-indigo-500/10 cursor-pointer"
                          >
                            <FolderPlus className="w-3 h-3" />
                          </button>
                          <button
                            type="button"
                            onClick={() => {
                              setEditingId(col.id);
                              setEditingName(col.name);
                              setConfirmDeleteId(null);
                            }}
                            aria-label={t("Rename {name}", { name: col.name })}
                            title={t("Rename")}
                            className="p-1 rounded text-zinc-400 hover:text-zinc-700 dark:hover:text-zinc-200 hover:bg-zinc-200/60 dark:hover:bg-zinc-700 cursor-pointer"
                          >
                            <Pencil className="w-3 h-3" />
                          </button>
                          <button
                            type="button"
                            disabled={idx === 0 || isBusy}
                            onClick={() => void handleMoveOrder(idx, -1)}
                            aria-label={t("Move {name} up", { name: col.name })}
                            className="p-1 rounded text-zinc-400 hover:text-zinc-700 dark:hover:text-zinc-200 disabled:opacity-25 cursor-pointer"
                          >
                            <ArrowUp className="w-3 h-3" />
                          </button>
                          <button
                            type="button"
                            disabled={idx === safeCollections.length - 1 || isBusy}
                            onClick={() => void handleMoveOrder(idx, 1)}
                            aria-label={t("Move {name} down", { name: col.name })}
                            className="p-1 rounded text-zinc-400 hover:text-zinc-700 dark:hover:text-zinc-200 disabled:opacity-25 cursor-pointer"
                          >
                            <ArrowDown className="w-3 h-3" />
                          </button>
                          {isConfirmDelete ? (
                            <button
                              type="button"
                              onClick={() => void handleDelete(col)}
                              aria-label={t("Confirm delete {name}", { name: col.name })}
                              className="px-1.5 py-0.5 rounded bg-rose-600 text-white text-[10px] font-semibold cursor-pointer"
                            >
                              {t("Delete")}
                            </button>
                          ) : (
                            <button
                              type="button"
                              onClick={() => setConfirmDeleteId(col.id)}
                              aria-label={t("Delete {name}", { name: col.name })}
                              title={t("Delete")}
                              className="p-1 rounded text-zinc-400 hover:text-rose-500 hover:bg-rose-500/10 cursor-pointer"
                            >
                              <Trash2 className="w-3 h-3" />
                            </button>
                          )}
                        </div>
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          )}
        </div>
      </div>
    </aside>
  );
};
