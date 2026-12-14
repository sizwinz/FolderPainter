import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import type {
  BatchOperationResult,
  BuiltinPackSummary,
  BulkImportOptions,
  BulkImportReport,
  CacheClearReport,
  CatalogBrowseResponse,
  CatalogResponse,
  CollectionsResponse,
  CommunityBrowseResponse,
  ContextMenuConfig,
  ContextMenuCustomizationState,
  ContextMenuMode,
  ContextMenuStatus,
  DeleteIconsResult,
  DeletionImpact,
  DesignOptions,
  DesignedIconResult,
  FolderDesignInfo,
  FolderIconPreview,
  GeneratedIconResult,
  ImportPreviewResponse,
  InstalledPackSummary,
  InstalledPackUninstallReport,
  LegacyDiscoveryReport,
  LegacyImportResult,
  LibraryCollection,
  LibraryIconView,
  LibraryQuery,
  LibrarySettings,
  OfflineDownloadedCollection,
  OfflineIconifySetBundle,
  OfflinePackDownloadReport,
  OnlineIconSearchResponse,
  OnlineIconSetSpec,
  PackExportInspection,
  PackExportOptions,
  PackExportReport,
  PackInstallOptions,
  PackInstallReport,
  PackPreviewResult,
  PortableStatusInfo,
  PresetColor,
  SavedIconOutcome,
  UndoActionOutcome,
  UndoStateInfo,
} from "./types";

export async function selectFolderDialog(): Promise<string | null> {
  const selected = await open({
    directory: true,
    multiple: false,
    title: "Select Folder to Customize",
  });
  if (typeof selected === "string") {
    return selected;
  }
  return null;
}

export async function selectFoldersDialog(): Promise<string[]> {
  const selected = await open({
    directory: true,
    multiple: true,
    title: "Select Folders to Customize",
  });
  if (Array.isArray(selected)) {
    return selected.filter((p): p is string => typeof p === "string" && p.trim().length > 0);
  }
  return [];
}

export async function selectImageDialog(): Promise<string | null> {
  const selected = await open({
    directory: false,
    multiple: false,
    title: "Select Icon or Image",
    filters: [
      {
        name: "Icons & Images (*.ico, *.png, *.jpg, *.bmp, *.webp)",
        extensions: ["ico", "png", "jpg", "jpeg", "bmp", "webp"],
      },
    ],
  });
  if (typeof selected === "string") {
    return selected;
  }
  return null;
}

export async function selectImportFilesDialog(): Promise<string[]> {
  const selected = await open({
    directory: false,
    multiple: true,
    title: "Select Icons or Images to Import",
    filters: [
      {
        name: "Icons & Images (*.ico, *.png, *.jpg, *.jpeg, *.bmp, *.webp)",
        extensions: ["ico", "png", "jpg", "jpeg", "bmp", "webp"],
      },
    ],
  });
  if (Array.isArray(selected)) {
    return selected;
  }
  if (typeof selected === "string") {
    return [selected];
  }
  return [];
}

export async function selectImportFolderDialog(): Promise<string[]> {
  const selected = await open({
    directory: true,
    multiple: true,
    title: "Select Folder(s) Containing Icons or Images",
  });
  if (Array.isArray(selected)) {
    return selected;
  }
  if (typeof selected === "string") {
    return [selected];
  }
  return [];
}

export async function listPresetColors(): Promise<PresetColor[]> {
  return await invoke<PresetColor[]>("list_preset_colors");
}

export async function getDefaultFolderPreview(): Promise<string> {
  return await invoke<string>("get_default_folder_preview");
}

export async function generateColorIcon(
  hue: number,
  saturation: number,
  lightness: number
): Promise<GeneratedIconResult> {
  return await invoke<GeneratedIconResult>("generate_color_icon", {
    hue,
    saturation,
    lightness,
  });
}

export async function generateDesignedIcon(
  options: DesignOptions
): Promise<DesignedIconResult> {
  return await invoke<DesignedIconResult>("generate_designed_icon", {
    options,
  });
}

export async function getIconPreviewDataUrl(iconPath: string): Promise<string> {
  return await invoke<string>("get_icon_preview_data_url", {
    iconPath,
  });
}

export async function fetchCollections(): Promise<CollectionsResponse> {
  return await invoke<CollectionsResponse>("fetch_collections");
}

export async function fetchIcons(
  offset: number,
  limit: number,
  query?: string,
  collectionId?: string
): Promise<CatalogResponse> {
  return await invoke<CatalogResponse>("fetch_icons", {
    offset,
    limit,
    query: query || null,
    collectionId: collectionId && collectionId !== "all" ? collectionId : null,
  });
}

export async function downloadAndConvertIcon(url: string): Promise<string> {
  return await invoke<string>("download_and_convert_icon", {
    url,
  });
}

export async function librarySaveGalleryIcon(
  url: string,
  name: string,
  attribution?: string | null,
  collectionId?: string | null
): Promise<SavedIconOutcome> {
  return await invoke<SavedIconOutcome>("library_save_gallery_icon", {
    url,
    name,
    attribution: attribution ?? null,
    collectionId: collectionId ?? null,
  });
}

export async function clearIconCache(): Promise<void> {
  await invoke("clear_icon_cache");
}

export async function repairIconCache(): Promise<string> {
  return await invoke<string>("repair_icon_cache");
}

export async function applyIcon(
  folderPath: string,
  iconPath: string,
  recursive?: boolean,
  portable?: boolean,
  designJson?: string | null,
  sourceIconId?: string | null
): Promise<BatchOperationResult> {
  return await invoke<BatchOperationResult>("apply_icon_tracked", {
    folderPath,
    iconPath,
    recursive: recursive ?? false,
    portable: portable ?? false,
    designJson: designJson ?? null,
    sourceIconId: sourceIconId ?? null,
  });
}

export async function applyIconBatch(
  folderPaths: string[],
  iconPath: string,
  recursive?: boolean,
  portable?: boolean,
  designJson?: string | null,
  sourceIconId?: string | null
): Promise<BatchOperationResult> {
  return await invoke<BatchOperationResult>("apply_icon_batch_tracked", {
    folderPaths,
    iconPath,
    recursive: recursive ?? false,
    portable: portable ?? false,
    designJson: designJson ?? null,
    sourceIconId: sourceIconId ?? null,
  });
}

export async function restoreIcon(
  folderPath: string,
  recursive?: boolean
): Promise<BatchOperationResult> {
  return await invoke<BatchOperationResult>("restore_icon_tracked", {
    folderPath,
    recursive: recursive ?? false,
  });
}

export async function restoreIconBatch(
  folderPaths: string[],
  recursive?: boolean
): Promise<BatchOperationResult> {
  return await invoke<BatchOperationResult>("restore_icon_batch_tracked", {
    folderPaths,
    recursive: recursive ?? false,
  });
}

export async function cancelCurrentOperation(): Promise<void> {
  await invoke("cancel_current_operation");
}

export async function getFolderCurrentIconPreview(
  folderPath: string
): Promise<FolderIconPreview> {
  return await invoke<FolderIconPreview>("get_folder_current_icon_preview", {
    folderPath,
  });
}

export async function getFolderCurrentDesign(folderPath: string): Promise<FolderDesignInfo> {
  return await invoke<FolderDesignInfo>("get_folder_current_design", {
    folderPath,
  });
}

export async function undoLast(force?: boolean): Promise<UndoActionOutcome> {
  return await invoke<UndoActionOutcome>("undo_last", {
    force: force ?? false,
  });
}

export async function undoSpecific(
  entryId: string,
  force?: boolean
): Promise<UndoActionOutcome> {
  return await invoke<UndoActionOutcome>("undo_specific", {
    entryId,
    force: force ?? false,
  });
}

export async function redoLast(force?: boolean): Promise<UndoActionOutcome> {
  return await invoke<UndoActionOutcome>("redo_last", {
    force: force ?? false,
  });
}

export async function recoverInterruptedOperation(
  operationId: string,
  strategy: "rollback" | "keep" | "dismiss"
): Promise<BatchOperationResult> {
  return await invoke<BatchOperationResult>("recover_interrupted_operation", {
    operationId,
    strategy,
  });
}

export async function dismissHistoryEntry(operationId: string): Promise<void> {
  await invoke("dismiss_history_entry", { operationId });
}

export async function getUndoState(): Promise<UndoStateInfo> {
  return await invoke<UndoStateInfo>("get_undo_state");
}

export async function setWindowTheme(theme: "dark" | "light" | "system"): Promise<void> {
  try {
    await invoke("set_window_theme", { theme });
  } catch (err) {
    console.warn("Failed to set window theme:", err);
  }
}

export async function takeLaunchFolder(): Promise<string | null> {
  return await invoke<string | null>("take_launch_folder");
}

export async function takeLaunchImportFolder(): Promise<string | null> {
  return await invoke<string | null>("take_launch_import_folder");
}

export async function getContextMenuStatus(): Promise<ContextMenuStatus> {
  return invoke<ContextMenuStatus>("get_context_menu_status");
}

export async function setContextMenuMode(
  mode: ContextMenuMode,
  trustCertIfNeeded?: boolean
): Promise<ContextMenuStatus> {
  return invoke<ContextMenuStatus>("set_context_menu_mode", {
    mode,
    trustCertIfNeeded,
  });
}

export async function getContextMenuCustomization(): Promise<ContextMenuCustomizationState> {
  return invoke<ContextMenuCustomizationState>("get_context_menu_customization");
}

export async function saveContextMenuCustomization(
  config: ContextMenuConfig
): Promise<ContextMenuStatus> {
  return invoke<ContextMenuStatus>("save_context_menu_customization", { config });
}

export async function reorderPinnedMenuIcons(orderedIconIds: string[]): Promise<void> {
  return invoke("reorder_pinned_menu_icons", { orderedIconIds });
}

export async function unpinMissingMenuIcons(): Promise<number> {
  return invoke<number>("unpin_missing_menu_icons");
}

export async function refreshExplorerShell(): Promise<void> {
  return invoke("refresh_explorer_shell");
}

// =========================================================================
// My Library, Collections, Importer & Providers IPC
// =========================================================================

export async function libraryQueryIcons(query?: LibraryQuery): Promise<LibraryIconView[]> {
  return invoke<LibraryIconView[]>("library_query_icons", { query: query ?? null });
}

export async function libraryRenameIcon(iconId: string, newName: string): Promise<void> {
  return invoke("library_rename_icon", { iconId, newName });
}

export async function librarySetFavorites(iconIds: string[], favorite: boolean): Promise<void> {
  return invoke("library_set_favorites", { iconIds, favorite });
}

export async function librarySetIconPinned(iconId: string, pinned: boolean): Promise<void> {
  return invoke("library_set_icon_pinned", { iconId, pinned });
}

export async function libraryGetDeletionImpact(iconIds: string[]): Promise<DeletionImpact> {
  return invoke<DeletionImpact>("library_get_deletion_impact", { iconIds });
}

export async function libraryDeleteIcons(
  iconIds: string[],
  purgeUnusedFile: boolean
): Promise<DeleteIconsResult> {
  return invoke<DeleteIconsResult>("library_delete_icons", { iconIds, purgeUnusedFile });
}

export async function libraryListCollections(): Promise<LibraryCollection[]> {
  return invoke<LibraryCollection[]>("library_list_collections");
}

export async function libraryCreateCollection(
  name: string,
  description?: string | null
): Promise<LibraryCollection> {
  return invoke<LibraryCollection>("library_create_collection", {
    name,
    description: description ?? null,
  });
}

export async function libraryUpdateCollection(
  collectionId: string,
  name: string,
  description?: string | null
): Promise<void> {
  return invoke("library_update_collection", {
    collectionId,
    name,
    description: description ?? null,
  });
}

export async function libraryReorderCollections(orderedIds: string[]): Promise<void> {
  return invoke("library_reorder_collections", { orderedIds });
}

export async function libraryDeleteCollection(collectionId: string): Promise<void> {
  return invoke("library_delete_collection", { collectionId });
}

export async function libraryAddToCollection(
  iconIds: string[],
  collectionId: string
): Promise<number> {
  return invoke<number>("library_add_to_collection", { iconIds, collectionId });
}

export async function libraryRemoveFromCollection(
  iconIds: string[],
  collectionId: string
): Promise<number> {
  return invoke<number>("library_remove_from_collection", { iconIds, collectionId });
}

export async function libraryMoveBetweenCollections(
  iconIds: string[],
  fromCollectionId: string,
  toCollectionId: string
): Promise<void> {
  return invoke("library_move_between_collections", {
    iconIds,
    fromCollectionId,
    toCollectionId,
  });
}

export async function librarySaveColorIcon(
  displayName: string,
  hue: number,
  saturation: number,
  lightness: number,
  sourceType?: string | null,
  collectionId?: string | null
): Promise<SavedIconOutcome> {
  return invoke<SavedIconOutcome>("library_save_color_icon", {
    displayName,
    hue,
    saturation,
    lightness,
    sourceType: sourceType ?? null,
    collectionId: collectionId ?? null,
  });
}

export async function librarySaveDesignedIcon(
  displayName: string,
  options: DesignOptions,
  collectionId?: string | null,
  designJson?: string | null
): Promise<SavedIconOutcome> {
  return invoke<SavedIconOutcome>("library_save_designed_icon", {
    displayName,
    options,
    collectionId: collectionId ?? null,
    designJson: designJson ?? null,
  });
}

export async function libraryUpdateDesignedIcon(
  iconId: string,
  displayName: string | null,
  options: DesignOptions,
  designJson: string
): Promise<SavedIconOutcome> {
  return invoke<SavedIconOutcome>("library_update_designed_icon", {
    iconId,
    displayName,
    options,
    designJson,
  });
}

export async function libraryPreviewImport(
  paths: string[],
  recursive = false,
  preserveFolderCollections = false
): Promise<ImportPreviewResponse> {
  return invoke<ImportPreviewResponse>("library_preview_import", {
    paths,
    recursive,
    preserveFolderCollections,
  });
}

export async function libraryBulkImport(options: BulkImportOptions): Promise<BulkImportReport> {
  return invoke<BulkImportReport>("library_bulk_import", { options });
}

export async function libraryCancelImport(): Promise<void> {
  return invoke("library_cancel_import");
}

export async function librarySetProviderPreferences(
  providerId: string,
  enabled: boolean,
  hidden: boolean
): Promise<void> {
  return invoke("library_set_provider_preferences", { providerId, enabled, hidden });
}

export async function libraryGetSettings(): Promise<LibrarySettings> {
  return invoke<LibrarySettings>("library_get_settings");
}

export async function librarySaveSettings(settings: LibrarySettings): Promise<void> {
  return invoke("library_save_settings", { settings });
}

export async function getPortableStatus(): Promise<PortableStatusInfo> {
  try {
    return await invoke<PortableStatusInfo>("get_portable_status");
  } catch {
    return { is_portable: false, ini_path: null, data_root: "" };
  }
}

export async function libraryBrowseCatalog(
  providerId?: string | null,
  collectionId?: string | null,
  search?: string | null
): Promise<CatalogBrowseResponse> {
  return invoke<CatalogBrowseResponse>("library_browse_catalog", {
    providerId: providerId ?? null,
    collectionId: collectionId ?? null,
    search: search ?? null,
  });
}

export async function librarySaveCatalogItem(
  providerId: string,
  itemId: string,
  collectionId?: string | null,
  displayName?: string | null
): Promise<SavedIconOutcome> {
  return invoke<SavedIconOutcome>("library_save_catalog_item", {
    providerId,
    itemId,
    collectionId: collectionId ?? null,
    displayName: displayName ?? null,
  });
}

export async function libraryGetCacheStats(): Promise<CacheClearReport> {
  return invoke<CacheClearReport>("library_get_cache_stats");
}

export async function libraryClearDisposableCache(): Promise<CacheClearReport> {
  return invoke<CacheClearReport>("library_clear_disposable_cache");
}

export async function listSystemFonts(): Promise<string[]> {
  return invoke<string[]>("list_system_fonts");
}

export async function libraryDiscoverLegacyIcons(): Promise<LegacyDiscoveryReport> {
  return invoke<LegacyDiscoveryReport>("library_discover_legacy_icons");
}

export async function libraryImportLegacyIcons(
  filePaths?: string[] | null
): Promise<LegacyImportResult> {
  return invoke<LegacyImportResult>("library_import_legacy_icons", {
    filePaths: filePaths ?? null,
  });
}

// =========================================================================
// Icon Pack Ecosystem IPC
// =========================================================================

export async function selectPackFileDialog(): Promise<string | null> {
  const selected = await open({
    directory: false,
    multiple: false,
    title: "Select FolderPainter Icon Pack (.folderpack)",
    filters: [{ name: "FolderPainter Icon Packs (*.folderpack)", extensions: ["folderpack", "zip"] }],
  });
  return typeof selected === "string" ? selected : null;
}

export async function selectCommunityIndexDialog(): Promise<string | null> {
  const selected = await open({
    directory: false,
    multiple: false,
    title: "Select Community Catalog Index (.json)",
    filters: [{ name: "Catalog Index JSON (*.json)", extensions: ["json"] }],
  });
  return typeof selected === "string" ? selected : null;
}

export async function savePackExportDialog(defaultSlug: string): Promise<string | null> {
  const clean = defaultSlug.trim() || "my-icons";
  const selected = await save({
    title: "Export FolderPainter Icon Pack",
    defaultPath: `${clean}.folderpack`,
    filters: [{ name: "FolderPainter Icon Pack (*.folderpack)", extensions: ["folderpack"] }],
  });
  return typeof selected === "string" ? selected : null;
}

export async function packPreviewArchive(archivePath: string): Promise<PackPreviewResult> {
  return invoke<PackPreviewResult>("pack_preview_archive", { archivePath });
}

export async function packInstallArchive(options: PackInstallOptions): Promise<PackInstallReport> {
  return invoke<PackInstallReport>("pack_install_archive", { options });
}

export async function packCancelInstall(): Promise<void> {
  return invoke("pack_cancel_install");
}

export async function packInspectExport(
  collectionId: string | null,
  iconIds: string[],
  includeEntireLibrary: boolean
): Promise<PackExportInspection> {
  return invoke<PackExportInspection>("pack_inspect_export", {
    collectionId,
    iconIds,
    includeEntireLibrary,
  });
}

export async function packExportArchive(options: PackExportOptions): Promise<PackExportReport> {
  return invoke<PackExportReport>("pack_export_archive", { options });
}

export async function packListInstalled(): Promise<InstalledPackSummary[]> {
  return invoke<InstalledPackSummary[]>("pack_list_installed");
}

export async function packSetState(
  packId: string,
  enabled: boolean,
  hidden: boolean
): Promise<void> {
  return invoke("pack_set_state", { packId, enabled, hidden });
}

export async function packDetachIcon(iconId: string): Promise<void> {
  return invoke("pack_detach_icon", { iconId });
}

export async function packUninstall(
  packId: string,
  keepCustomized = true
): Promise<InstalledPackUninstallReport> {
  return invoke<InstalledPackUninstallReport>("pack_uninstall", {
    packId,
    keepCustomized,
  });
}

export async function packListBuiltin(): Promise<BuiltinPackSummary[]> {
  return invoke<BuiltinPackSummary[]>("pack_list_builtin");
}

export async function packInstallBuiltin(
  packId: string,
  conflictStrategy = "update"
): Promise<PackInstallReport> {
  return invoke<PackInstallReport>("pack_install_builtin", { packId, conflictStrategy });
}

export async function packBrowseCommunity(
  indexSource?: string | null,
  search?: string | null,
  tag?: string | null
): Promise<CommunityBrowseResponse> {
  return invoke<CommunityBrowseResponse>("pack_browse_community", {
    indexSource: indexSource ?? null,
    search: search ?? null,
    tag: tag ?? null,
  });
}

export async function packInstallCommunity(
  packId: string,
  indexSource?: string | null,
  conflictStrategy = "update"
): Promise<PackInstallReport> {
  return invoke<PackInstallReport>("pack_install_community", {
    packId,
    indexSource: indexSource ?? null,
    conflictStrategy,
  });
}

export async function onlineListIconSets(): Promise<OnlineIconSetSpec[]> {
  return invoke<OnlineIconSetSpec[]>("online_list_icon_sets");
}

export async function onlineSearchIcons(
  query: string,
  prefix?: string | null,
  limit = 48
): Promise<OnlineIconSearchResponse> {
  return invoke<OnlineIconSearchResponse>("online_search_icons", {
    query,
    prefix: prefix ?? null,
    limit,
  });
}

export async function selectOfflinePackRootDialog(): Promise<string | null> {
  const selected = await open({
    directory: true,
    multiple: false,
    title: "Select Destination Folder for Offline Icon Pack",
  });
  return typeof selected === "string" ? selected : null;
}

export async function downloadGalleryCollectionOffline(
  collectionId: string,
  destinationDir?: string | null,
  registerInLibrary = true
): Promise<OfflinePackDownloadReport> {
  return invoke<OfflinePackDownloadReport>("download_gallery_collection_offline", {
    collectionId,
    destinationDir: destinationDir ?? null,
    registerInLibrary,
  });
}

export async function cancelOfflinePackDownload(): Promise<void> {
  return invoke("cancel_offline_pack_download");
}

export async function listOfflineDownloadedCollections(): Promise<OfflineDownloadedCollection[]> {
  return invoke<OfflineDownloadedCollection[]>("list_offline_downloaded_collections");
}

export async function deleteOfflineDownloadedCollection(collectionId: string): Promise<void> {
  return invoke("delete_offline_downloaded_collection", { collectionId });
}

export async function openOfflinePackFolder(collectionId: string): Promise<void> {
  return invoke("open_offline_pack_folder", { collectionId });
}

export async function downloadIconifySetOffline(prefix: string): Promise<OfflineIconifySetBundle> {
  return invoke<OfflineIconifySetBundle>("download_iconify_set_offline", { prefix });
}

export async function listOfflineIconifySets(): Promise<OfflineIconifySetBundle[]> {
  return invoke<OfflineIconifySetBundle[]>("list_offline_iconify_sets");
}

export async function deleteOfflineIconifySet(prefix: string): Promise<void> {
  return invoke("delete_offline_iconify_set", { prefix });
}
