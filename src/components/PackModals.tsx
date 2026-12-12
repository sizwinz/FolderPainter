import { useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { useLanguage } from "../lib/i18n";
import { Modal } from "./Modal";
import {
  AlertTriangle,
  CheckCircle2,
  Download,
  ExternalLink,
  FileArchive,
  Loader2,
  PackageCheck,
  ShieldAlert,
  ShieldCheck,
  Upload,
  X,
} from "lucide-react";
import {
  packCancelInstall,
  packExportArchive,
  packInspectExport,
  packInstallArchive,
  packPreviewArchive,
  savePackExportDialog,
  selectPackFileDialog,
} from "../lib/invoke";
import type {
  LibraryCollection,
  PackExportInspection,
  PackInstallProgressPayload,
  PackInstallReport,
  PackPreviewResult,
} from "../lib/types";
import type { StatusMessage } from "../hooks/useFolderIcon";

function slugifyPackId(name: string): string {
  const s = name
    .toLowerCase()
    .replace(/[^a-z0-9._-]+/g, "-")
    .replace(/^[^a-z0-9]+|[-_.]+$/g, "");
  return s.slice(0, 60) || "custom-pack";
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

interface PackImportModalProps {
  isOpen: boolean;
  initialArchivePath: string | null;
  collections: LibraryCollection[];
  onClose: () => void;
  onInstalled: (report: PackInstallReport) => Promise<void> | void;
  onShowStatus: (msg: StatusMessage) => void;
}

export function PackImportModal({
  isOpen,
  initialArchivePath,
  collections,
  onClose,
  onInstalled,
  onShowStatus,
}: PackImportModalProps) {
  const { t } = useLanguage();
  const [archivePath, setArchivePath] = useState<string>("");
  const [preview, setPreview] = useState<PackPreviewResult | null>(null);
  const [isValidating, setIsValidating] = useState(false);
  const [validationError, setValidationError] = useState<string | null>(null);
  const [showFullLicense, setShowFullLicense] = useState(false);

  const [destinationMode, setDestinationMode] = useState<
    "pack_collections" | "single_collection" | "all_only"
  >("pack_collections");
  const [targetCollectionId, setTargetCollectionId] = useState<string>("");
  const [conflictStrategy, setConflictStrategy] = useState<"update" | "skip_if_same">("update");
  const [skipDuplicates, setSkipDuplicates] = useState(true);
  const [markFavorites, setMarkFavorites] = useState(false);

  const [isInstalling, setIsInstalling] = useState(false);
  const [progress, setProgress] = useState<PackInstallProgressPayload | null>(null);

  useEffect(() => {
    if (!isOpen) {
      setPreview(null);
      setValidationError(null);
      setArchivePath("");
      setProgress(null);
      setIsValidating(false);
      setIsInstalling(false);
      return;
    }
    if (initialArchivePath) {
      setArchivePath(initialArchivePath);
    }
  }, [isOpen, initialArchivePath]);

  useEffect(() => {
    if (!isOpen || !archivePath) return;
    let cancelled = false;
    setIsValidating(true);
    setValidationError(null);
    setPreview(null);
    packPreviewArchive(archivePath)
      .then((res) => {
        if (!cancelled) {
          setPreview(res);
          if (res.conflict?.relation === "same") {
            setConflictStrategy("update");
          }
        }
      })
      .catch((err) => {
        if (!cancelled) {
          setValidationError(typeof err === "string" ? err : String(err));
        }
      })
      .finally(() => {
        if (!cancelled) setIsValidating(false);
      });
    return () => {
      cancelled = true;
    };
  }, [isOpen, archivePath]);

  useEffect(() => {
    if (!isOpen) return;
    let active = true;
    let unlisten: (() => void) | undefined;
    listen<PackInstallProgressPayload>("pack-install-progress", (ev) => {
      if (active) setProgress(ev.payload);
    })
      .then((fn) => {
        if (active) unlisten = fn;
        else fn();
      })
      .catch(() => {});
    return () => {
      active = false;
      unlisten?.();
    };
  }, [isOpen]);

  if (!isOpen) return null;

  const handleBrowse = async () => {
    const picked = await selectPackFileDialog();
    if (picked) setArchivePath(picked);
  };

  const handleInstall = async () => {
    if (!preview || !archivePath || isInstalling) return;
    if (destinationMode === "single_collection" && !targetCollectionId) {
      onShowStatus({ text: t("Select a destination collection first."), type: "error" });
      return;
    }
    setIsInstalling(true);
    setProgress({
      processed: 0,
      total: preview.icon_count,
      current_item: preview.manifest.name,
      phase: "starting",
    });
    try {
      const report = await packInstallArchive({
        archive_path: archivePath,
        destination_mode: destinationMode,
        target_collection_id:
          destinationMode === "single_collection" ? targetCollectionId : null,
        conflict_strategy: conflictStrategy,
        skip_duplicates: skipDuplicates,
        mark_favorites: markFavorites,
      });
      await onInstalled(report);
      if (report.status === "cancelled") {
        onShowStatus({
          text: t('Cancelled installation of "{name}" cleanly with no partial state committed.', {
            name: preview.manifest.name,
          }),
          type: "info",
        });
      } else if (report.status === "skipped") {
        onShowStatus({
          text: t('"{name}" v{version} is already installed.', {
            name: preview.manifest.name,
            version: report.version,
          }),
          type: "info",
        });
      } else {
        onShowStatus({
          text: t('Pack "{name}" v{version} {status}: {added} added, {updated} updated, {preserved} customized preserved.', {
            name: preview.manifest.name,
            version: report.version,
            status: report.status,
            added: report.imported_count,
            updated: report.updated_count,
            preserved: report.preserved_customized_count,
          }),
          type: "success",
        });
      }
      onClose();
    } catch (err) {
      onShowStatus({
        text: typeof err === "string" ? err : t("Failed installing icon pack."),
        type: "error",
      });
    } finally {
      setIsInstalling(false);
    }
  };

  return (
    <Modal
      isOpen={isOpen}
      onClose={onClose}
      canClose={!isInstalling}
      labelledBy="pack-import-modal-title"
      maxWidthClass="max-w-2xl"
      panelClassName="text-xs"
    >
        {/* Header */}
        <div className="px-5 py-3.5 border-b border-zinc-200 dark:border-zinc-800 flex items-center justify-between">
          <div className="flex items-center gap-2.5">
            <FileArchive className="w-4 h-4 text-indigo-500" />
            <div>
              <h3
                id="pack-import-modal-title"
                className="text-sm font-semibold text-zinc-900 dark:text-zinc-100"
              >
                {t("Import Icon Pack (.folderpack)")}
              </h3>
              <p className="text-[11px] text-zinc-500">
                {t("Inspects archive security, content hashes, author attribution, and license before installing")}
              </p>
            </div>
          </div>
          <button
            type="button"
            disabled={isInstalling}
            onClick={onClose}
            aria-label={t("Close")}
            className="p-1.5 rounded-lg text-zinc-400 hover:text-zinc-700 dark:hover:text-zinc-200 cursor-pointer disabled:opacity-40"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Body */}
        <div className="p-5 overflow-y-auto space-y-4 flex-1">
          <div className="flex items-center gap-2">
            <input
              type="text"
              readOnly
              value={archivePath}
              placeholder={t("Choose a .folderpack file or drop one onto the window...")}
              className="flex-1 px-3 py-1.5 rounded-lg bg-zinc-50 dark:bg-zinc-950 border border-zinc-200 dark:border-zinc-800 text-xs text-zinc-700 dark:text-zinc-200"
            />
            <button
              type="button"
              disabled={isInstalling}
              onClick={handleBrowse}
              className="px-3 py-1.5 rounded-lg bg-indigo-500 hover:bg-indigo-600 text-white font-medium flex items-center gap-1.5 cursor-pointer disabled:opacity-50"
            >
              <Upload className="w-3.5 h-3.5" />
              {t("Browse Pack...")}
            </button>
          </div>

          {isValidating && (
            <div className="py-10 flex items-center justify-center gap-2 text-zinc-500">
              <Loader2 className="w-4 h-4 animate-spin text-indigo-500" />
              <span>{t("Validating ZIP container, ICO headers, and SHA-256 content hashes...")}</span>
            </div>
          )}

          {validationError && (
            <div className="p-3.5 rounded-xl bg-red-50 dark:bg-red-950/40 border border-red-200 dark:border-red-900 text-red-700 dark:text-red-300 flex items-start gap-2.5">
              <ShieldAlert className="w-4 h-4 shrink-0 mt-0.5" />
              <div className="space-y-1">
                <div className="font-semibold">{t("Pack Validation Failed")}</div>
                <div className="leading-relaxed">{validationError}</div>
              </div>
            </div>
          )}

          {preview && (
            <div className="space-y-4">
              {/* Metadata Banner */}
              <div className="p-3.5 rounded-xl bg-zinc-50 dark:bg-zinc-950 border border-zinc-200 dark:border-zinc-800 flex items-start gap-3.5">
                {preview.preview_data_url ? (
                  <img
                    src={preview.preview_data_url}
                    alt={preview.manifest.name}
                    className="w-24 h-20 rounded-lg object-contain bg-zinc-900/5 dark:bg-white/5 border border-zinc-200 dark:border-zinc-800 shrink-0"
                  />
                ) : (
                  <div className="w-24 h-20 rounded-lg bg-zinc-200/60 dark:bg-zinc-800 flex items-center justify-center shrink-0">
                    <FileArchive className="w-6 h-6 text-zinc-400" />
                  </div>
                )}
                <div className="flex-1 min-w-0 space-y-1">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="text-sm font-bold text-zinc-900 dark:text-zinc-100">
                      {preview.manifest.name}
                    </span>
                    <span className="px-1.5 py-0.5 rounded bg-indigo-100 dark:bg-indigo-950 text-indigo-700 dark:text-indigo-300 text-[10px] font-semibold">
                      v{preview.manifest.version}
                    </span>
                    <span className="px-1.5 py-0.5 rounded bg-emerald-100 dark:bg-emerald-950 text-emerald-700 dark:text-emerald-300 text-[10px] font-medium flex items-center gap-1">
                      <ShieldCheck className="w-3 h-3" />
                      {preview.manifest.license.id}
                    </span>
                  </div>
                  {preview.manifest.description && (
                    <p className="text-zinc-600 dark:text-zinc-400 leading-relaxed">
                      {preview.manifest.description}
                    </p>
                  )}
                  <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-[11px] text-zinc-500">
                    <span>
                      {t("Author:")}{" "}
                      <strong className="text-zinc-700 dark:text-zinc-300">{preview.manifest.author.name}</strong>
                    </span>
                    <span>
                      {t("{count} validated icons ({size} uncompressed)", {
                        count: preview.icon_count,
                        size: formatBytes(preview.total_uncompressed_bytes),
                      })}
                    </span>
                    {preview.manifest.homepage && (
                      <a
                        href={preview.manifest.homepage}
                        target="_blank"
                        rel="noreferrer"
                        className="text-indigo-600 dark:text-indigo-400 hover:underline inline-flex items-center gap-1"
                      >
                        <span>{t("Homepage")}</span>
                        <ExternalLink className="w-3 h-3" />
                      </a>
                    )}
                  </div>
                  <div className="text-[11px] text-zinc-500">
                    {t("Attribution:")} {preview.manifest.license.attribution}
                  </div>
                  {preview.license_text && (
                    <div>
                      <button
                        type="button"
                        onClick={() => setShowFullLicense((v) => !v)}
                        className="text-[11px] text-indigo-600 dark:text-indigo-400 hover:underline cursor-pointer"
                      >
                        {showFullLicense ? t("Hide embedded LICENSE text") : t("View embedded LICENSE text")}
                      </button>
                      {showFullLicense && (
                        <pre className="mt-1.5 p-2 rounded bg-zinc-100 dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-800 max-h-32 overflow-y-auto text-[10px] whitespace-pre-wrap font-mono text-zinc-700 dark:text-zinc-300">
                          {preview.license_text}
                        </pre>
                      )}
                    </div>
                  )}
                </div>
              </div>

              {preview.warnings.length > 0 && (
                <div className="p-2.5 rounded-xl bg-amber-50 dark:bg-amber-950/30 border border-amber-200 dark:border-amber-900 text-[11px] text-amber-800 dark:text-amber-300 space-y-1">
                  {preview.warnings.map((w, i) => (
                    <div key={i} className="flex items-start gap-1.5">
                      <AlertTriangle className="w-3.5 h-3.5 shrink-0 mt-0.5" />
                      <span>{w}</span>
                    </div>
                  ))}
                </div>
              )}

              {/* Version Conflict Card */}
              {preview.conflict && (
                <div className="p-3 rounded-xl bg-blue-50/70 dark:bg-blue-950/30 border border-blue-200 dark:border-blue-900 space-y-2 text-[11px]">
                  <div className="font-semibold text-blue-900 dark:text-blue-200">
                    {t('Pack "{id}" v{version} is already installed ({relation})', {
                      id: preview.manifest.id,
                      version: preview.conflict.existing_version,
                      relation: preview.conflict.relation,
                    })}
                  </div>
                  <div className="text-blue-800 dark:text-blue-300">
                    {t(
                      "Updating preserves favorites, Explorer pins, detached icons ({count} customized), and existing applied folders.",
                      { count: preview.conflict.user_customized_count }
                    )}
                  </div>
                  <div className="flex items-center gap-4">
                    <label className="inline-flex items-center gap-1.5 cursor-pointer">
                      <input
                        type="radio"
                        name="packConflict"
                        checked={conflictStrategy === "update"}
                        onChange={() => setConflictStrategy("update")}
                        className="accent-indigo-500"
                      />
                      <span>{t("Install / Update pack cleanly")}</span>
                    </label>
                    <label className="inline-flex items-center gap-1.5 cursor-pointer">
                      <input
                        type="radio"
                        name="packConflict"
                        checked={conflictStrategy === "skip_if_same"}
                        onChange={() => setConflictStrategy("skip_if_same")}
                        className="accent-indigo-500"
                      />
                      <span>{t("Skip if same version")}</span>
                    </label>
                  </div>
                </div>
              )}

              {/* Destination Options */}
              <div className="grid grid-cols-1 sm:grid-cols-2 gap-3 p-3 rounded-xl border border-zinc-200 dark:border-zinc-800 bg-zinc-50/60 dark:bg-zinc-950/60">
                <div className="space-y-1.5">
                  <label className="font-semibold text-zinc-800 dark:text-zinc-200 block">
                    {t("Collection Destination")}
                  </label>
                  <select
                    value={destinationMode}
                    onChange={(e) =>
                      setDestinationMode(
                        e.target.value as "pack_collections" | "single_collection" | "all_only"
                      )
                    }
                    className="w-full px-2.5 py-1.5 rounded-lg bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-700"
                  >
                    <option value="pack_collections">
                      {t("Create/update pack collections ({count})", {
                        count: Math.max(1, preview.manifest.collections.length),
                      })}
                    </option>
                    <option value="single_collection">{t("Merge into existing collection...")}</option>
                    <option value="all_only">{t("All Icons only (no collection)")}</option>
                  </select>
                  {destinationMode === "single_collection" && (
                    <select
                      value={targetCollectionId}
                      onChange={(e) => setTargetCollectionId(e.target.value)}
                      className="w-full px-2.5 py-1.5 rounded-lg bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-700"
                    >
                      <option value="">{t("Choose target collection...")}</option>
                      {collections.map((c) => (
                        <option key={c.id} value={c.id}>
                          {c.name}
                        </option>
                      ))}
                    </select>
                  )}
                </div>

                <div className="space-y-2 flex flex-col justify-center">
                  <label className="inline-flex items-center gap-2 cursor-pointer">
                    <input
                      type="checkbox"
                      checked={skipDuplicates}
                      onChange={(e) => setSkipDuplicates(e.target.checked)}
                      className="accent-indigo-500"
                    />
                    <span>{t("Skip icons whose SHA-256 already exists in library")}</span>
                  </label>
                  <label className="inline-flex items-center gap-2 cursor-pointer">
                    <input
                      type="checkbox"
                      checked={markFavorites}
                      onChange={(e) => setMarkFavorites(e.target.checked)}
                      className="accent-indigo-500"
                    />
                    <span>{t("Also mark imported pack icons as Favorites")}</span>
                  </label>
                </div>
              </div>

              {/* Icon Grid Preview */}
              <div className="space-y-1.5">
                <div className="font-semibold text-zinc-800 dark:text-zinc-200">
                  {t("Validated Pack Icons ({count})", { count: preview.icons.length })}
                </div>
                <div className="max-h-48 overflow-y-auto grid grid-cols-2 sm:grid-cols-3 gap-2 pr-1">
                  {preview.icons.map((ic) => (
                    <div
                      key={ic.pack_icon_id}
                      className="p-2 rounded-lg border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-950 flex items-center gap-2"
                    >
                      <img
                        src={ic.preview_data_url}
                        alt={ic.name}
                        className="w-8 h-8 object-contain shrink-0"
                      />
                      <div className="min-w-0 flex-1">
                        <div className="font-medium truncate text-zinc-900 dark:text-zinc-100">
                          {ic.name}
                        </div>
                        <div className="text-[10px] text-zinc-500 truncate">
                          {t("{variants} sizes, {dim}px", {
                            variants: ic.variant_count,
                            dim: ic.max_dimension,
                          })}
                          {ic.is_duplicate_in_library ? ` (${t("duplicate")})` : ""}
                        </div>
                      </div>
                    </div>
                  ))}
                </div>
              </div>

              {isInstalling && progress && (
                <div className="p-2.5 rounded-xl bg-indigo-50 dark:bg-indigo-950/30 border border-indigo-200 dark:border-indigo-900 space-y-1.5">
                  <div className="flex justify-between text-[11px] font-medium text-indigo-800 dark:text-indigo-200">
                    <span className="truncate">
                      {t("Installing {item}...", { item: progress.current_item })}
                    </span>
                    <span>
                      {progress.processed} / {progress.total}
                    </span>
                  </div>
                  <div className="h-1.5 rounded-full bg-indigo-200 dark:bg-indigo-900 overflow-hidden">
                    <div
                      className="h-full bg-indigo-600 transition-all"
                      style={{
                        width: progress.total
                          ? `${Math.min(100, Math.round((progress.processed / progress.total) * 100))}%`
                          : "20%",
                      }}
                    />
                  </div>
                </div>
              )}
            </div>
          )}
        </div>

        {/* Footer */}
        <div className="px-5 py-3 border-t border-zinc-200 dark:border-zinc-800 bg-zinc-50 dark:bg-zinc-900/80 flex items-center justify-end gap-2">
          {isInstalling ? (
            <button
              type="button"
              onClick={() => void packCancelInstall()}
              className="px-3 py-1.5 rounded-lg border border-red-300 text-red-600 hover:bg-red-50 cursor-pointer font-medium"
            >
              {t("Cancel Installation")}
            </button>
          ) : (
            <button
              type="button"
              onClick={onClose}
              className="px-3 py-1.5 rounded-lg border border-zinc-200 dark:border-zinc-700 hover:bg-zinc-100 dark:hover:bg-zinc-800 cursor-pointer"
            >
              {t("Close")}
            </button>
          )}
          <button
            type="button"
            disabled={!preview || isValidating || isInstalling}
            onClick={handleInstall}
            className="px-3.5 py-1.5 rounded-lg bg-indigo-500 hover:bg-indigo-600 disabled:opacity-40 text-white font-semibold flex items-center gap-1.5 cursor-pointer"
          >
            {isInstalling ? <Loader2 className="w-3.5 h-3.5 animate-spin" /> : <Download className="w-3.5 h-3.5" />}
            <span>{preview?.conflict ? t("Update / Install Pack") : t("Install Pack")}</span>
          </button>
        </div>
    </Modal>
  );
}

interface PackExportModalProps {
  isOpen: boolean;
  collections: LibraryCollection[];
  selectedIconIds: string[];
  initialCollectionId: string | null;
  onClose: () => void;
  onShowStatus: (msg: StatusMessage) => void;
}

export function PackExportModal({
  isOpen,
  collections,
  selectedIconIds,
  initialCollectionId,
  onClose,
  onShowStatus,
}: PackExportModalProps) {
  const { t } = useLanguage();
  const defaultSource = useMemo(() => {
    if (selectedIconIds.length > 0) return "selected";
    if (initialCollectionId) return "collection";
    if (collections.length > 0) return "collection";
    return "library";
  }, [selectedIconIds.length, initialCollectionId, collections.length]);

  const [sourceKind, setSourceKind] = useState<"collection" | "selected" | "library">(
    defaultSource
  );
  const [collectionId, setCollectionId] = useState<string>(
    initialCollectionId || collections[0]?.id || ""
  );
  const [packName, setPackName] = useState("My Custom Folder Pack");
  const [packId, setPackId] = useState("my-custom-folder-pack");
  const [packIdEdited, setPackIdEdited] = useState(false);
  const [description, setDescription] = useState("Custom Windows folder icon collection.");
  const [version, setVersion] = useState("1.0.0");
  const [authorName, setAuthorName] = useState("");
  const [authorUrl, setAuthorUrl] = useState("");
  const [licenseId, setLicenseId] = useState("MIT");
  const [attribution, setAttribution] = useState("");
  const [homepage, setHomepage] = useState("");
  const [tagsRaw, setTagsRaw] = useState("folders, custom");
  const [ackLicense, setAckLicense] = useState(false);

  const [inspection, setInspection] = useState<PackExportInspection | null>(null);
  const [inspectError, setInspectError] = useState<string | null>(null);
  const [isExporting, setIsExporting] = useState(false);

  useEffect(() => {
    if (!isOpen) return;
    setSourceKind(defaultSource);
    const nextCol = initialCollectionId || collections[0]?.id || "";
    setCollectionId(nextCol);
    setAckLicense(false);
    setPackIdEdited(false);
  }, [isOpen, defaultSource, initialCollectionId, collections]);

  useEffect(() => {
    if (!isOpen) return;
    if (sourceKind === "collection" && !collectionId) {
      setInspection(null);
      return;
    }
    let cancelled = false;
    setInspectError(null);
    packInspectExport(
      sourceKind === "collection" ? collectionId : null,
      sourceKind === "selected" ? selectedIconIds : [],
      sourceKind === "library"
    )
      .then((res) => {
        if (!cancelled) setInspection(res);
      })
      .catch((err) => {
        if (!cancelled) {
          setInspection(null);
          setInspectError(typeof err === "string" ? err : String(err));
        }
      });
    return () => {
      cancelled = true;
    };
  }, [isOpen, sourceKind, collectionId, selectedIconIds]);

  if (!isOpen) return null;

  const handleNameChange = (val: string) => {
    setPackName(val);
    if (!packIdEdited) {
      setPackId(slugifyPackId(val));
    }
  };

  const handleExport = async () => {
    if (!inspection || isExporting) return;
    if (!authorName.trim() || !attribution.trim() || !packName.trim() || !packId.trim()) {
      onShowStatus({
        text: t("Pack name, slug ID, author name, and attribution are required."),
        type: "error",
      });
      return;
    }
    if (inspection.requires_license_acknowledgment && !ackLicense) {
      onShowStatus({
        text: t("Acknowledge the redistribution rights notice before exporting imported or third-party assets."),
        type: "error",
      });
      return;
    }

    const outPath = await savePackExportDialog(packId);
    if (!outPath) return;

    setIsExporting(true);
    try {
      const report = await packExportArchive({
        collection_id: sourceKind === "collection" ? collectionId : null,
        icon_ids: sourceKind === "selected" ? selectedIconIds : [],
        include_entire_library: sourceKind === "library",
        output_path: outPath,
        pack_id: packId.trim(),
        name: packName.trim(),
        description: description.trim(),
        version: version.trim(),
        author_name: authorName.trim(),
        author_url: authorUrl.trim() || null,
        license_id: licenseId.trim(),
        attribution: attribution.trim(),
        homepage: homepage.trim() || null,
        tags: tagsRaw
          .split(",")
          .map((t) => t.trim())
          .filter(Boolean),
        acknowledge_license_responsibility: ackLicense,
      });
      onShowStatus({
        text: t('Exported "{id}" v{version} ({assets} deduplicated icon assets, {size}) to {path}', {
          id: report.pack_id,
          version: report.version,
          assets: report.unique_asset_count,
          size: formatBytes(report.byte_size),
          path: report.output_path,
        }),
        type: "success",
      });
      onClose();
    } catch (err) {
      onShowStatus({
        text: typeof err === "string" ? err : t("Failed exporting .folderpack archive."),
        type: "error",
      });
    } finally {
      setIsExporting(false);
    }
  };

  return (
    <Modal
      isOpen={isOpen}
      onClose={onClose}
      canClose={!isExporting}
      labelledBy="pack-export-modal-title"
      maxWidthClass="max-w-xl"
      panelClassName="text-xs"
    >
        <div className="px-5 py-3.5 border-b border-zinc-200 dark:border-zinc-800 flex items-center justify-between">
          <div className="flex items-center gap-2.5">
            <PackageCheck className="w-4 h-4 text-emerald-500" />
            <div>
              <h3
                id="pack-export-modal-title"
                className="text-sm font-semibold text-zinc-900 dark:text-zinc-100"
              >
                {t("Export .folderpack Archive")}
              </h3>
              <p className="text-[11px] text-zinc-500">
                {t("Packages deduplicated multi-res ICO assets, preview, LICENSE, and manifest v1.0")}
              </p>
            </div>
          </div>
          <button
            type="button"
            disabled={isExporting}
            onClick={onClose}
            aria-label={t("Close")}
            className="p-1.5 rounded-lg text-zinc-400 hover:text-zinc-700 dark:hover:text-zinc-200 cursor-pointer"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="p-5 overflow-y-auto space-y-4 flex-1">
          {/* Export Source */}
          <div className="p-3 rounded-xl border border-zinc-200 dark:border-zinc-800 bg-zinc-50/70 dark:bg-zinc-950/60 space-y-2">
            <span className="font-semibold text-zinc-800 dark:text-zinc-200 block">
              {t("Icons to Include")}
            </span>
            <div className="flex flex-wrap gap-3">
              <label className="inline-flex items-center gap-1.5 cursor-pointer">
                <input
                  type="radio"
                  name="exportSource"
                  disabled={collections.length === 0}
                  checked={sourceKind === "collection"}
                  onChange={() => setSourceKind("collection")}
                  className="accent-indigo-500"
                />
                <span>{t("Collection")}</span>
              </label>
              <label className="inline-flex items-center gap-1.5 cursor-pointer">
                <input
                  type="radio"
                  name="exportSource"
                  disabled={selectedIconIds.length === 0}
                  checked={sourceKind === "selected"}
                  onChange={() => setSourceKind("selected")}
                  className="accent-indigo-500"
                />
                <span>{t("Selected ({count})", { count: selectedIconIds.length })}</span>
              </label>
              <label className="inline-flex items-center gap-1.5 cursor-pointer">
                <input
                  type="radio"
                  name="exportSource"
                  checked={sourceKind === "library"}
                  onChange={() => setSourceKind("library")}
                  className="accent-indigo-500"
                />
                <span>{t("Entire My Icons Collection")}</span>
              </label>
            </div>
            {sourceKind === "collection" && collections.length > 0 && (
              <select
                value={collectionId}
                onChange={(e) => setCollectionId(e.target.value)}
                className="w-full px-2.5 py-1.5 rounded-lg bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-700"
              >
                {collections.map((c) => (
                  <option key={c.id} value={c.id}>
                    {t("{name} ({count} icons)", { name: c.name, count: c.icon_count })}
                  </option>
                ))}
              </select>
            )}
          </div>

          {inspectError && (
            <div className="p-2.5 rounded-lg bg-red-50 dark:bg-red-950/40 border border-red-200 dark:border-red-900 text-red-700 dark:text-red-300">
              {inspectError}
            </div>
          )}

          {inspection && (
            <div className="space-y-2">
              <div className="grid grid-cols-3 gap-2 text-center">
                <div className="p-2 rounded-lg bg-zinc-50 dark:bg-zinc-950 border border-zinc-200 dark:border-zinc-800">
                  <div className="font-bold text-sm">{inspection.total_icons}</div>
                  <div className="text-[10px] text-zinc-500">{t("Icon Entries")}</div>
                </div>
                <div className="p-2 rounded-lg bg-zinc-50 dark:bg-zinc-950 border border-zinc-200 dark:border-zinc-800">
                  <div className="font-bold text-sm">{inspection.unique_asset_count}</div>
                  <div className="text-[10px] text-zinc-500">{t("Deduplicated .ico")}</div>
                </div>
                <div className="p-2 rounded-lg bg-zinc-50 dark:bg-zinc-950 border border-zinc-200 dark:border-zinc-800">
                  <div className="font-bold text-sm">
                    {formatBytes(inspection.estimated_asset_bytes)}
                  </div>
                  <div className="text-[10px] text-zinc-500">{t("Asset Size")}</div>
                </div>
              </div>

              {inspection.warnings.length > 0 && (
                <div className="p-3 rounded-xl bg-amber-50 dark:bg-amber-950/40 border border-amber-300 dark:border-amber-800 space-y-2 text-[11px] text-amber-800 dark:text-amber-200">
                  {inspection.warnings.map((w, i) => (
                    <div key={i} className="flex items-start gap-2">
                      <AlertTriangle className="w-3.5 h-3.5 shrink-0 mt-0.5" />
                      <span className="leading-relaxed">{w}</span>
                    </div>
                  ))}
                  <label className="flex items-start gap-2 pt-1 font-medium cursor-pointer">
                    <input
                      type="checkbox"
                      checked={ackLicense}
                      onChange={(e) => setAckLicense(e.target.checked)}
                      className="mt-0.5 accent-amber-600"
                    />
                    <span>
                      {t("I confirm I own or have permission to redistribute these icons under the chosen pack license.")}
                    </span>
                  </label>
                </div>
              )}
            </div>
          )}

          {/* Metadata Form */}
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <div>
              <label className="block text-[11px] font-medium text-zinc-500 mb-1">
                {t("Pack Name *")}
              </label>
              <input
                type="text"
                value={packName}
                onChange={(e) => handleNameChange(e.target.value)}
                className="w-full px-2.5 py-1.5 rounded-lg bg-white dark:bg-zinc-950 border border-zinc-200 dark:border-zinc-700"
              />
            </div>
            <div>
              <label className="block text-[11px] font-medium text-zinc-500 mb-1">
                {t("Unique Pack ID (slug) *")}
              </label>
              <input
                type="text"
                value={packId}
                onChange={(e) => {
                  setPackIdEdited(true);
                  setPackId(e.target.value);
                }}
                className="w-full px-2.5 py-1.5 rounded-lg bg-white dark:bg-zinc-950 border border-zinc-200 dark:border-zinc-700 font-mono"
              />
            </div>
            <div>
              <label className="block text-[11px] font-medium text-zinc-500 mb-1">
                {t("Version *")}
              </label>
              <input
                type="text"
                value={version}
                onChange={(e) => setVersion(e.target.value)}
                className="w-full px-2.5 py-1.5 rounded-lg bg-white dark:bg-zinc-950 border border-zinc-200 dark:border-zinc-700"
              />
            </div>
            <div>
              <label className="block text-[11px] font-medium text-zinc-500 mb-1">
                {t("Author Name *")}
              </label>
              <input
                type="text"
                value={authorName}
                placeholder={t("Your Name or Handle")}
                onChange={(e) => setAuthorName(e.target.value)}
                className="w-full px-2.5 py-1.5 rounded-lg bg-white dark:bg-zinc-950 border border-zinc-200 dark:border-zinc-700"
              />
            </div>
            <div>
              <label className="block text-[11px] font-medium text-zinc-500 mb-1">
                {t("License *")}
              </label>
              <select
                value={licenseId}
                onChange={(e) => setLicenseId(e.target.value)}
                className="w-full px-2.5 py-1.5 rounded-lg bg-white dark:bg-zinc-950 border border-zinc-200 dark:border-zinc-700"
              >
                <option value="MIT">MIT</option>
                <option value="CC0-1.0">{t("CC0-1.0 (Public Domain)")}</option>
                <option value="CC-BY-4.0">CC-BY-4.0</option>
                <option value="Apache-2.0">Apache-2.0</option>
                <option value="All Rights Reserved">{t("All Rights Reserved (Personal)")}</option>
              </select>
            </div>
            <div>
              <label className="block text-[11px] font-medium text-zinc-500 mb-1">
                {t("Attribution Text *")}
              </label>
              <input
                type="text"
                value={attribution}
                placeholder={t("e.g. Copyright (c) 2026 Author (MIT)")}
                onChange={(e) => setAttribution(e.target.value)}
                className="w-full px-2.5 py-1.5 rounded-lg bg-white dark:bg-zinc-950 border border-zinc-200 dark:border-zinc-700"
              />
            </div>
            <div>
              <label className="block text-[11px] font-medium text-zinc-500 mb-1">
                {t("Author Website / URL")}
              </label>
              <input
                type="url"
                value={authorUrl}
                placeholder="https://..."
                onChange={(e) => setAuthorUrl(e.target.value)}
                className="w-full px-2.5 py-1.5 rounded-lg bg-white dark:bg-zinc-950 border border-zinc-200 dark:border-zinc-700"
              />
            </div>
            <div>
              <label className="block text-[11px] font-medium text-zinc-500 mb-1">
                {t("Tags (comma-separated)")}
              </label>
              <input
                type="text"
                value={tagsRaw}
                onChange={(e) => setTagsRaw(e.target.value)}
                className="w-full px-2.5 py-1.5 rounded-lg bg-white dark:bg-zinc-950 border border-zinc-200 dark:border-zinc-700"
              />
            </div>
            <div className="sm:col-span-2">
              <label className="block text-[11px] font-medium text-zinc-500 mb-1">
                {t("Description & Homepage")}
              </label>
              <input
                type="text"
                value={description}
                onChange={(e) => setDescription(e.target.value)}
                className="w-full px-2.5 py-1.5 rounded-lg bg-white dark:bg-zinc-950 border border-zinc-200 dark:border-zinc-700 mb-2"
              />
              <input
                type="url"
                value={homepage}
                placeholder={t("Source repository or website (optional https://...)")}
                onChange={(e) => setHomepage(e.target.value)}
                className="w-full px-2.5 py-1.5 rounded-lg bg-white dark:bg-zinc-950 border border-zinc-200 dark:border-zinc-700"
              />
            </div>
          </div>
        </div>

        <div className="px-5 py-3 border-t border-zinc-200 dark:border-zinc-800 bg-zinc-50 dark:bg-zinc-900/80 flex items-center justify-end gap-2">
          <button
            type="button"
            disabled={isExporting}
            onClick={onClose}
            className="px-3 py-1.5 rounded-lg border border-zinc-200 dark:border-zinc-700 hover:bg-zinc-100 dark:hover:bg-zinc-800 cursor-pointer"
          >
            {t("Cancel")}
          </button>
          <button
            type="button"
            disabled={
              isExporting ||
              !inspection ||
              (inspection.requires_license_acknowledgment && !ackLicense)
            }
            onClick={handleExport}
            className="px-3.5 py-1.5 rounded-lg bg-emerald-600 hover:bg-emerald-700 disabled:opacity-40 text-white font-semibold flex items-center gap-1.5 cursor-pointer"
          >
            {isExporting ? (
              <Loader2 className="w-3.5 h-3.5 animate-spin" />
            ) : (
              <CheckCircle2 className="w-3.5 h-3.5" />
            )}
            <span>{t("Export .folderpack...")}</span>
          </button>
        </div>
    </Modal>
  );
}
