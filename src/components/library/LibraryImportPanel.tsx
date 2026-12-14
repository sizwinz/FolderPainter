import { useState } from "react";
import { ChevronDown, Download, FileWarning, FolderPlus, Plus, Upload, X } from "lucide-react";
import { useLanguage } from "../../lib/i18n";
import type {
  BulkImportReport,
  ImportPreviewResponse,
  ImportProgressPayload,
  LibraryCollection,
} from "../../lib/types";

interface LibraryImportPanelProps {
  candidatePaths: string[];
  collections: LibraryCollection[];
  importRecursive: boolean;
  preserveFoldersAsCollections: boolean;
  skipDuplicates: boolean;
  importTargetCollectionId: string;
  importPreview: ImportPreviewResponse | null;
  isPreviewLoading: boolean;
  isImporting: boolean;
  isDraggingFiles?: boolean;
  importProgress: ImportProgressPayload | null;
  importReport: BulkImportReport | null;
  onPickFiles: () => void;
  onPickFolders: () => void;
  onClearCandidates: () => void;
  onRemoveCandidate: (path: string) => void;
  onChangeImportRecursive: (checked: boolean) => void;
  onChangePreserveFolders: (checked: boolean) => void;
  onChangeSkipDuplicates: (checked: boolean) => void;
  onChangeTargetCollectionId: (id: string) => void;
  onCreateCollection?: (name: string) => Promise<LibraryCollection | null>;
  onRunBulkImport: () => void;
  onCancelImport: () => void;
}

export function LibraryImportPanel({
  candidatePaths,
  collections,
  importRecursive,
  preserveFoldersAsCollections,
  skipDuplicates,
  importTargetCollectionId,
  importPreview,
  isPreviewLoading,
  isImporting,
  isDraggingFiles,
  importProgress,
  importReport,
  onPickFiles,
  onPickFolders,
  onClearCandidates,
  onRemoveCandidate,
  onChangeImportRecursive,
  onChangePreserveFolders,
  onChangeSkipDuplicates,
  onChangeTargetCollectionId,
  onCreateCollection,
  onRunBulkImport,
  onCancelImport,
}: LibraryImportPanelProps) {
  const { t } = useLanguage();
  const [showImportOptions, setShowImportOptions] = useState(false);
  const [showInlineNewCol, setShowInlineNewCol] = useState(false);
  const [inlineColName, setInlineColName] = useState("");
  const [isCreatingInlineCol, setIsCreatingInlineCol] = useState(false);

  const handleCreateInline = async () => {
    const trimmed = inlineColName.trim();
    if (!trimmed || !onCreateCollection || isCreatingInlineCol) return;
    setIsCreatingInlineCol(true);
    try {
      const created = await onCreateCollection(trimmed);
      if (created) {
        setInlineColName("");
        setShowInlineNewCol(false);
      }
    } finally {
      setIsCreatingInlineCol(false);
    }
  };

  return (
    <div className="shrink-0 rounded-2xl border border-indigo-200 dark:border-indigo-500/30 bg-white dark:bg-zinc-900/90 p-3.5 flex flex-col gap-3 shadow-xs">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h3 className="text-xs font-bold text-zinc-900 dark:text-zinc-100">
            {t("Add Icons or Pictures")}
          </h3>
          <p className="text-[11px] text-zinc-500 dark:text-zinc-400">
            {t("Drop pictures (.png, .jpg, .webp, .bmp), .ico files, or whole folders here.")}
          </p>
        </div>
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={onPickFiles}
            disabled={isImporting}
            className="px-2.5 py-1.5 text-xs font-medium rounded-xl bg-zinc-100 dark:bg-zinc-800 hover:bg-zinc-200 dark:hover:bg-zinc-700 border border-zinc-200 dark:border-zinc-700 flex items-center gap-1.5 cursor-pointer"
          >
            <Upload className="w-3.5 h-3.5" /> {t("Select Files")}
          </button>
          <button
            type="button"
            onClick={onPickFolders}
            disabled={isImporting}
            className="px-2.5 py-1.5 text-xs font-medium rounded-xl bg-zinc-100 dark:bg-zinc-800 hover:bg-zinc-200 dark:hover:bg-zinc-700 border border-zinc-200 dark:border-zinc-700 flex items-center gap-1.5 cursor-pointer"
          >
            <FolderPlus className="w-3.5 h-3.5" /> {t("Select Folder(s)")}
          </button>
          {candidatePaths.length > 0 && !isImporting && (
            <button
              type="button"
              onClick={onClearCandidates}
              className="px-2 py-1.5 text-xs text-zinc-500 hover:text-zinc-800 dark:hover:text-zinc-200 cursor-pointer"
            >
              {t("Clear")}
            </button>
          )}
        </div>
      </div>

      <div
        className={`rounded-xl border-2 border-dashed p-3 transition-colors text-center ${
          isDraggingFiles
            ? "border-indigo-500 bg-indigo-50 dark:bg-indigo-500/15"
            : "border-zinc-200 dark:border-zinc-700 bg-zinc-50/60 dark:bg-zinc-950/40"
        }`}
      >
        {candidatePaths.length === 0 ? (
          <p className="text-xs text-zinc-500 dark:text-zinc-400">
            {t("Drag files or folders here, or use the buttons above.")}
          </p>
        ) : (
          <div className="flex flex-wrap gap-1.5 justify-center">
            {candidatePaths.map((p) => (
              <span
                key={p}
                className="inline-flex items-center gap-1 px-2 py-0.5 rounded bg-white dark:bg-zinc-800 border border-zinc-200 dark:border-zinc-700 text-[11px] max-w-[260px]"
              >
                <span className="truncate">{p}</span>
                {!isImporting && (
                  <button
                    type="button"
                    onClick={() => onRemoveCandidate(p)}
                    aria-label={t("Remove {item}", { item: p })}
                    className="text-zinc-400 hover:text-red-500 cursor-pointer"
                  >
                    <X className="w-3 h-3" />
                  </button>
                )}
              </span>
            ))}
          </div>
        )}
      </div>

      {/* Direct Destination Collection Selector (always visible) */}
      <div className="flex flex-wrap items-center gap-2 text-xs">
        <label
          htmlFor="import-destination-collection"
          className="text-[11px] font-semibold text-zinc-600 dark:text-zinc-300 shrink-0"
        >
          {t("Destination Collection")}:
        </label>
        <select
          id="import-destination-collection"
          value={importTargetCollectionId}
          onChange={(e) => onChangeTargetCollectionId(e.target.value)}
          disabled={isImporting || preserveFoldersAsCollections}
          aria-label={t("Destination Collection")}
          className="px-2.5 py-1 rounded-lg bg-zinc-50 dark:bg-zinc-800 border border-zinc-200 dark:border-zinc-700 text-xs disabled:opacity-50"
        >
          <option value="">{t("All Icons (No Collection)")}</option>
          {collections.map((c) => (
            <option key={c.id} value={c.id}>
              {c.name}
            </option>
          ))}
        </select>
        {onCreateCollection && !preserveFoldersAsCollections && (
          showInlineNewCol ? (
            <div className="flex items-center gap-1">
              <input
                type="text"
                value={inlineColName}
                onChange={(e) => setInlineColName(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") {
                    e.preventDefault();
                    void handleCreateInline();
                  } else if (e.key === "Escape") {
                    setShowInlineNewCol(false);
                  }
                }}
                placeholder={t("Collection name")}
                aria-label={t("Collection name")}
                className="px-2 py-1 text-xs rounded-lg bg-white dark:bg-zinc-950 border border-zinc-300 dark:border-zinc-700 w-36 focus:outline-none focus:ring-2 focus:ring-indigo-500"
              />
              <button
                type="button"
                onClick={() => void handleCreateInline()}
                disabled={!inlineColName.trim() || isCreatingInlineCol}
                className="px-2 py-1 text-[11px] font-semibold rounded-lg bg-indigo-500 hover:bg-indigo-600 text-white disabled:opacity-40 cursor-pointer"
              >
                {t("Create")}
              </button>
              <button
                type="button"
                onClick={() => setShowInlineNewCol(false)}
                aria-label={t("Cancel")}
                className="p-1 text-zinc-400 hover:text-zinc-700 dark:hover:text-zinc-200 cursor-pointer"
              >
                <X className="w-3.5 h-3.5" />
              </button>
            </div>
          ) : (
            <button
              type="button"
              onClick={() => setShowInlineNewCol(true)}
              disabled={isImporting}
              className="px-2 py-1 rounded-lg border border-dashed border-zinc-300 dark:border-zinc-700 text-[11px] font-medium text-indigo-600 dark:text-indigo-400 hover:bg-indigo-50 dark:hover:bg-indigo-950/30 flex items-center gap-1 cursor-pointer"
            >
              <Plus className="w-3 h-3" />
              <span>{t("+ New Collection")}</span>
            </button>
          )
        )}
      </div>

      {/* Collapsible Import Options */}
      <div>
        <button
          type="button"
          onClick={() => setShowImportOptions((v) => !v)}
          className="flex items-center gap-1 text-[11px] font-medium text-zinc-500 hover:text-zinc-800 dark:hover:text-zinc-200 cursor-pointer"
        >
          <span>{t("Import options")}</span>
          <ChevronDown
            className={`w-3.5 h-3.5 transition-transform ${showImportOptions ? "rotate-180" : ""}`}
          />
        </button>

        {showImportOptions && (
          <div className="mt-2 flex flex-wrap items-center gap-x-4 gap-y-2 text-xs">
            <label className="flex items-center gap-1.5 cursor-pointer">
              <input
                type="checkbox"
                checked={importRecursive}
                onChange={(e) => onChangeImportRecursive(e.target.checked)}
                disabled={isImporting}
                className="accent-indigo-500"
              />
              {t("Include subfolders")}
            </label>
            <label className="flex items-center gap-1.5 cursor-pointer">
              <input
                type="checkbox"
                checked={preserveFoldersAsCollections}
                onChange={(e) => onChangePreserveFolders(e.target.checked)}
                disabled={isImporting}
                className="accent-indigo-500"
              />
              {t("Keep folder groups as collections")}
            </label>
            <label className="flex items-center gap-1.5 cursor-pointer">
              <input
                type="checkbox"
                checked={skipDuplicates}
                onChange={(e) => onChangeSkipDuplicates(e.target.checked)}
                disabled={isImporting}
                className="accent-indigo-500"
              />
              {t("Skip exact duplicates")}
            </label>
          </div>
        )}
      </div>

      {/* Pre-import inspected candidates preview */}
      {isPreviewLoading && (
        <p className="text-xs text-zinc-500">Scanning and validating candidate files...</p>
      )}
      {importPreview && !importReport && (
        <div className="flex flex-col gap-2">
          {importPreview.warnings.length > 0 && (
            <div className="px-2.5 py-1.5 rounded bg-amber-50 dark:bg-amber-500/10 border border-amber-300/60 dark:border-amber-500/30 text-[11px] text-amber-800 dark:text-amber-200">
              {importPreview.warnings.slice(0, 3).map((w, i) => (
                <div key={i}>{w}</div>
              ))}
            </div>
          )}
          <div className="max-h-40 overflow-y-auto grid grid-cols-[repeat(auto-fill,minmax(170px,1fr))] gap-1.5">
            {importPreview.items.slice(0, 48).map((item) => (
              <div
                key={item.source_path}
                className={`flex items-center gap-2 p-1.5 rounded border text-[11px] ${
                  item.valid
                    ? "border-zinc-200 dark:border-zinc-700 bg-zinc-50/70 dark:bg-zinc-800/50"
                    : "border-red-300 dark:border-red-500/40 bg-red-50/60 dark:bg-red-500/10"
                }`}
              >
                {item.preview_data_url ? (
                  <img
                    src={item.preview_data_url}
                    alt={item.file_name}
                    className="w-7 h-7 object-contain shrink-0"
                  />
                ) : (
                  <FileWarning className="w-6 h-6 text-red-500 shrink-0" />
                )}
                <div className="min-w-0 flex-1">
                  <div className="font-medium truncate">{item.file_name}</div>
                  {item.valid ? (
                    <div className="text-[10px] text-zinc-500 truncate">
                      {item.detected_format.toUpperCase()} {item.width}x{item.height}
                      {item.preserved_original_ico ? " (Verbatim ICO)" : " -> Multi-res ICO"}
                      {item.is_duplicate ? " | Duplicate" : ""}
                      {item.target_collection_hint ? ` | -> ${item.target_collection_hint}` : ""}
                    </div>
                  ) : (
                    <div className="text-[10px] text-red-600 dark:text-red-300 truncate">
                      {item.error}
                    </div>
                  )}
                </div>
              </div>
            ))}
          </div>
          {importPreview.items.length > 48 && (
            <p className="text-[11px] text-zinc-500">
              Showing first 48 of {importPreview.items.length} discovered files.
            </p>
          )}
        </div>
      )}

      {/* Progress or Result */}
      {isImporting && importProgress && (
        <div className="flex items-center gap-3 text-xs">
          <div className="flex-1">
            <div className="flex justify-between text-[11px] mb-1">
              <span className="truncate">Importing: {importProgress.current_file || "..."}</span>
              <span>
                {importProgress.processed} / {importProgress.total}
              </span>
            </div>
            <div className="h-1.5 rounded-full bg-zinc-200 dark:bg-zinc-800 overflow-hidden">
              <div
                className="h-full bg-indigo-500 transition-all"
                style={{
                  width: `${
                    importProgress.total > 0
                      ? Math.round((importProgress.processed / importProgress.total) * 100)
                      : 0
                  }%`,
                }}
              />
            </div>
          </div>
          <button
            type="button"
            onClick={onCancelImport}
            className="px-2.5 py-1 rounded bg-red-500 hover:bg-red-600 text-white font-medium cursor-pointer"
          >
            {t("Cancel")}
          </button>
        </div>
      )}

      {importReport && (
        <div className="rounded-lg border border-zinc-200 dark:border-zinc-700 bg-zinc-50 dark:bg-zinc-950/60 p-2.5 text-xs flex flex-col gap-1.5">
          <div className="flex flex-wrap gap-3 font-medium">
            <span className="text-emerald-600 dark:text-emerald-400">
              {importReport.imported_count} imported
            </span>
            <span className="text-zinc-500">{importReport.duplicate_count} duplicate</span>
            <span className="text-red-600 dark:text-red-400">
              {importReport.failed_count} failed
            </span>
            {importReport.skipped_count > 0 && (
              <span className="text-amber-600 dark:text-amber-400">
                {importReport.skipped_count} skipped
              </span>
            )}
          </div>
          {importReport.created_collections.length > 0 && (
            <div className="text-[11px] text-zinc-500">
              Collections created: {importReport.created_collections.join(", ")}
            </div>
          )}
          {importReport.items.some((i) => i.status === "failed") && (
            <div className="max-h-24 overflow-y-auto text-[11px] text-red-600 dark:text-red-300 space-y-0.5">
              {importReport.items
                .filter((i) => i.status === "failed")
                .map((i) => (
                  <div key={i.source_path}>
                    {i.file_name}: {i.message}
                  </div>
                ))}
            </div>
          )}
        </div>
      )}

      <div className="flex justify-end gap-2">
        <button
          type="button"
          disabled={candidatePaths.length === 0 || isImporting || isPreviewLoading}
          onClick={onRunBulkImport}
          className="px-3 py-1.5 rounded-lg bg-emerald-500 hover:bg-emerald-600 disabled:opacity-40 text-white text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
        >
          <Download className="w-3.5 h-3.5" />
          {importPreview
            ? importPreview.items.filter((i) => i.valid).length === 1
              ? t("Import 1 Valid Item")
              : t("Import {count} Valid Items", {
                  count: importPreview.items.filter((i) => i.valid).length,
                })
            : t("Import to My Icons")}
        </button>
      </div>
    </div>
  );
}
