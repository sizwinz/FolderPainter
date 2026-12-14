import React, { useMemo, useState } from "react";
import { FolderOpen, HardDrive, Search, Trash2, X } from "lucide-react";
import { useLanguage } from "../lib/i18n";
import {
  deleteOfflineDownloadedCollection,
  openOfflinePackFolder,
} from "../lib/invoke";
import type { OfflineDownloadedCollection } from "../lib/types";
import type { StatusMessage } from "../hooks/useFolderIcon";

interface OfflineDownloadedGalleryProps {
  collections: OfflineDownloadedCollection[];
  selectedIconPath?: string | null;
  tileSizePx?: number;
  onSelectLocalIcon: (iconPath: string, previewUrl: string) => void;
  onShowStatus: (msg: StatusMessage) => void;
  onChanged: () => void;
}

export const OfflineDownloadedGallery: React.FC<OfflineDownloadedGalleryProps> = ({
  collections,
  selectedIconPath = null,
  tileSizePx = 98,
  onSelectLocalIcon,
  onShowStatus,
  onChanged,
}) => {
  const { t } = useLanguage();
  const [search, setSearch] = useState("");
  const [busyId, setBusyId] = useState<string | null>(null);

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    if (!q) return collections;
    return collections
      .map((col) => {
        if (col.title.toLowerCase().includes(q)) return col;
        const icons = col.icons.filter((i) => i.name.toLowerCase().includes(q));
        return { ...col, icons };
      })
      .filter((col) => col.icons.length > 0);
  }, [collections, search]);

  const handleOpenFolder = async (collectionId: string) => {
    try {
      await openOfflinePackFolder(collectionId);
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : t("Failed opening offline pack folder."),
        type: "error",
      });
    }
  };

  const handleRemove = async (col: OfflineDownloadedCollection) => {
    setBusyId(col.collection_id);
    try {
      await deleteOfflineDownloadedCollection(col.collection_id);
      onChanged();
      onShowStatus({
        text: t('Removed offline pack "{name}".', { name: col.title }),
        type: "info",
      });
    } catch (err: unknown) {
      onShowStatus({
        text: typeof err === "string" ? err : t("Failed removing offline pack."),
        type: "error",
      });
    } finally {
      setBusyId(null);
    }
  };

  if (collections.length === 0) return null;

  const iconPx = Math.max(36, Math.round(tileSizePx * 0.45));

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <HardDrive className="w-4 h-4 text-emerald-600 dark:text-emerald-400" />
          <h3 className="text-xs font-bold text-zinc-900 dark:text-zinc-100">
            {t("Downloaded Offline Collections")}
          </h3>
          <span className="text-[10px] px-1.5 py-0.5 rounded-full bg-emerald-500/10 text-emerald-700 dark:text-emerald-300 font-semibold">
            {collections.length}
          </span>
        </div>
        <div className="relative w-52">
          <Search className="w-3.5 h-3.5 text-zinc-400 absolute left-2.5 top-1/2 -translate-y-1/2" />
          <input
            type="text"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder={t("Search downloaded packs...")}
            aria-label={t("Search downloaded packs...")}
            className="w-full pl-8 pr-7 py-1.5 text-xs rounded-xl bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-800"
          />
          {search && (
            <button
              type="button"
              onClick={() => setSearch("")}
              aria-label={t("Clear")}
              className="absolute right-2 top-1/2 -translate-y-1/2 text-zinc-400 hover:text-zinc-600 cursor-pointer"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          )}
        </div>
      </div>

      {filtered.map((col) => (
        <section
          key={col.collection_id}
          aria-label={col.title}
          className="space-y-2.5 rounded-2xl border border-zinc-200/80 dark:border-zinc-800 bg-white/70 dark:bg-zinc-900/40 p-3"
        >
          <div className="flex flex-wrap items-center justify-between gap-2 border-b border-zinc-200/70 dark:border-zinc-800 pb-2">
            <div className="min-w-0">
              <div className="text-xs font-bold text-zinc-900 dark:text-zinc-100 truncate">
                {col.title}
              </div>
              <div className="text-[10px] text-zinc-500 truncate" title={col.folder_path}>
                {col.folder_path}
              </div>
            </div>
            <div className="flex items-center gap-1.5 shrink-0 text-[11px]">
              <span className="px-2 py-0.5 rounded-full bg-zinc-100 dark:bg-zinc-800 text-zinc-600 dark:text-zinc-300 font-medium">
                {col.icons.length} {t("icons")}
              </span>
              <button
                type="button"
                onClick={() => void handleOpenFolder(col.collection_id)}
                className="px-2 py-1 rounded-lg border border-zinc-200 dark:border-zinc-700 bg-white dark:bg-zinc-900 hover:bg-zinc-100 dark:hover:bg-zinc-800 flex items-center gap-1 cursor-pointer"
              >
                <FolderOpen className="w-3 h-3 text-blue-500" />
                <span>{t("Open Folder")}</span>
              </button>
              <button
                type="button"
                disabled={busyId === col.collection_id}
                onClick={() => void handleRemove(col)}
                title={t("Remove offline copy")}
                aria-label={`${t("Remove offline copy")}: ${col.title}`}
                className="p-1.5 rounded-lg border border-zinc-200 dark:border-zinc-700 text-zinc-400 hover:text-rose-500 hover:bg-rose-50 dark:hover:bg-rose-950/30 cursor-pointer disabled:opacity-40"
              >
                <Trash2 className="w-3 h-3" />
              </button>
            </div>
          </div>

          <div
            className="grid gap-2.5"
            style={{
              gridTemplateColumns: `repeat(auto-fill, minmax(${tileSizePx}px, 1fr))`,
            }}
          >
            {col.icons.map((icon) => {
              const isSelected =
                selectedIconPath !== null &&
                selectedIconPath.toLowerCase() === icon.file_path.toLowerCase();
              return (
                <button
                  key={icon.id}
                  type="button"
                  onClick={() =>
                    onSelectLocalIcon(icon.file_path, icon.preview_data_url || "")
                  }
                  className={`group flex flex-col items-center justify-center p-2.5 rounded-2xl border transition-all cursor-pointer select-none outline-none focus:ring-2 focus:ring-emerald-500 ${
                    isSelected
                      ? "border-emerald-500 bg-emerald-50/70 dark:bg-emerald-950/30 ring-2 ring-emerald-500/20"
                      : "border-zinc-200/80 dark:border-zinc-800 bg-white dark:bg-zinc-900/60 hover:border-zinc-300 dark:hover:border-zinc-700 hover:-translate-y-0.5"
                  }`}
                >
                  {icon.preview_data_url ? (
                    <img
                      src={icon.preview_data_url}
                      alt={icon.name}
                      style={{ width: iconPx, height: iconPx }}
                      className="object-contain drop-shadow-xs"
                    />
                  ) : (
                    <div
                      style={{ width: iconPx, height: iconPx }}
                      className="rounded-lg bg-zinc-100 dark:bg-zinc-800 flex items-center justify-center text-[10px] font-bold text-zinc-400"
                    >
                      ICO
                    </div>
                  )}
                  <span className="text-[11px] text-zinc-700 dark:text-zinc-300 truncate w-full text-center mt-1.5 font-medium">
                    {icon.name}
                  </span>
                </button>
              );
            })}
          </div>
        </section>
      ))}
    </div>
  );
};
