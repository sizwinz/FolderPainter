import type { AppLanguage } from "./i18n";

export interface PresetColor {
  name: string;
  hex: string;
  hue: number;
  saturation: number;
  lightness: number;
}

export interface GeneratedIconResult {
  icon_path: string;
  preview_data_url: string;
}

export interface ConvertedIconResult {
  icon_path: string;
  preview_data_url: string;
  preserved_original_ico: boolean;
  variant_count: number;
}

export interface FolderIconPreview {
  has_custom_icon: boolean;
  icon_path: string | null;
  preview_data_url: string;
}

export interface FolderDesignInfo extends FolderIconPreview {
  resolved_icon_path: string | null;
  ico_sha256: string | null;
  has_editable_design: boolean;
  design_json: string | null;
  source_icon_id: string | null;
  source_icon_name: string | null;
  is_library_icon_current: boolean;
}

export interface StagedDesignMeta {
  designJson: string;
  sourceIconId?: string | null;
}

export interface LoadedDesignerContext {
  name: string;
  designJson: string;
  nonce: number;
  libraryIconId?: string | null;
  libraryIconName?: string | null;
  isFlattenedFallback?: boolean;
}

export interface UndoEntry {
  id?: string;
  folder_path: string;
  folder_name?: string;
  previous_icon: string | null;
  new_icon: string | null;
  action_type?: string;
  recursive?: boolean;
  timestamp?: number;
  preview_data_url?: string | null;
  affected_count?: number;
  is_legacy_unrecoverable?: boolean;
  status?: string;
}

export interface InterruptedOperationInfo {
  id: string;
  action_type: string;
  root_folder_path: string;
  root_folder_name: string;
  recursive: boolean;
  created_at: number;
  total_items: number;
  applied_items: number;
}

export interface UndoStateInfo {
  can_undo: boolean;
  can_redo: boolean;
  undo_count: number;
  redo_count: number;
  last_undo?: UndoEntry | null;
  last_redo?: UndoEntry | null;
  undo_stack?: UndoEntry[];
  redo_stack?: UndoEntry[];
  interrupted_operations?: InterruptedOperationInfo[];
  storage_warning?: string | null;
}

export interface ConflictDetail {
  folder_path: string;
  reason: string;
  conflicting_operation_id?: string | null;
}

export interface BatchOperationResult {
  operation_id: string;
  status: string;
  succeeded: number;
  failed: number;
  skipped: number;
  rolled_back: number;
  cancelled: boolean;
  is_atomic: boolean;
  errors: string[];
  error_summary?: string | null;
}

export interface UndoActionOutcome {
  status: string;
  entry: UndoEntry | null;
  conflicts: ConflictDetail[];
  message?: string | null;
}

export interface OperationProgressPayload {
  processed: number;
  total: number;
  current_folder: string;
  phase: string;
}

export interface CollectionAuthor {
  name: string;
  url?: string;
}

export interface CollectionItem {
  id: string;
  title: string;
  author?: CollectionAuthor;
  contributors?: CollectionAuthor[];
  source_name?: string;
  source_url?: string;
  license_note?: string;
  icon_count?: number;
}

export interface IconAsset {
  size: number;
  url: string;
}

export interface IconItem {
  id: string;
  name: string;
  collectionId: string;
  library?: string;
  tags?: string[];
  assets: IconAsset[];
  preview_url?: string;
  author?: CollectionAuthor;
  source_name?: string;
  license_note?: string;
}

export interface CatalogResponse {
  offset: number;
  limit: number;
  total: number;
  collections?: CollectionItem[];
  items: IconItem[];
}

export interface CollectionsResponse {
  total: number;
  collections: CollectionItem[];
}

export interface DesignedIconResult {
  icon_path: string;
  preview_data_url: string;
}

export interface DesignOptions {
  hue: number;
  saturation: number;
  lightness: number;
  custom_cover_path?: string | null;
  custom_cover_data_url?: string | null;
  cover_fit_mode?: "cover" | "contain" | "custom" | null;
  cover_scale?: number | null;
  cover_offset_x?: number | null;
  cover_offset_y?: number | null;
  sticker_path?: string | null;
  sticker_data_url?: string | null;
  sticker_scale: number;
  sticker_offset_x: number;
  sticker_offset_y: number;
  sticker_opacity: number;
  sticker_tint_hex?: string | null;
  text_overlay_data_url?: string | null;
  show_base?: boolean;
  show_cover?: boolean;
  show_sticker?: boolean;
  show_text?: boolean;
}

export interface DesignerDocumentState {
  version: 1;
  hue: number;
  saturation: number;
  lightness: number;
  coverDataUrl?: string | null;
  customCoverPath?: string | null;
  coverFitMode?: "cover" | "contain" | "custom";
  coverScale?: number;
  coverOffsetX?: number;
  coverOffsetY?: number;
  selectedVectorId?: string | null;
  selectedEmoji?: string | null;
  customStickerPath?: string | null;
  customStickerDataUrl?: string | null;
  stickerScale?: number;
  stickerOffsetX?: number;
  stickerOffsetY?: number;
  stickerOpacity?: number;
  stickerTintHex?: string | null;
  badgeText?: string;
  badgeFont?: string;
  badgeBold?: boolean;
  badgeItalic?: boolean;
  badgeColor?: string;
  badgeScale?: number;
  badgeOffsetX?: number;
  badgeOffsetY?: number;
  showBase?: boolean;
  showCover?: boolean;
  showSticker?: boolean;
  showText?: boolean;
}

export type MainTabType = "my_library" | "presets" | "designer" | "catalog";
export type TabType = MainTabType;

export interface LibraryIconView {
  id: string;
  asset_id: string;
  display_name: string;
  source_type: string;
  provider_id: string;
  attribution?: string | null;
  is_favorite: boolean;
  pinned_order?: number | null;
  preview_data_url?: string | null;
  file_path: string;
  sha256: string;
  byte_size: number;
  variant_count: number;
  max_dimension: number;
  preserved_original_ico: boolean;
  is_legacy_preserved: boolean;
  source_format: string;
  use_count: number;
  last_used_at?: number | null;
  created_at: number;
  updated_at: number;
  collection_ids: string[];
  design_json?: string | null;
  file_exists?: boolean;
}

export interface LibraryCollection {
  id: string;
  name: string;
  description?: string | null;
  sort_order: number;
  icon_count: number;
  created_at: number;
  updated_at: number;
}

export interface LibraryQuery {
  search?: string | null;
  collection_id?: string | null;
  favorites_only?: boolean;
  recent_only?: boolean;
  pinned_only?: boolean;
  source_type?: string | null;
  sort_by?: string | null;
  provider_id?: string | null;
}

export interface SavedIconOutcome {
  icon: LibraryIconView;
  deduplicated_asset: boolean;
  already_in_collection: boolean;
}

export interface DeletionImpact {
  requested_count: number;
  referenced_in_history_count: number;
  pinned_count: number;
  shared_asset_count: number;
  legacy_file_count: number;
  unreferenced_managed_files: string[];
  warning_message: string;
}

export interface DeleteIconsResult {
  deleted_metadata_count: number;
  purged_files_count: number;
  preserved_files_count: number;
}

export interface ProviderRecord {
  id: string;
  name: string;
  kind: string;
  is_online: boolean;
  is_verified: boolean;
  enabled: boolean;
  hidden: boolean;
  license_name: string;
  attribution_text?: string | null;
  homepage_url?: string | null;
  updated_at: number;
}

export interface LibrarySettings {
  default_workspace: string;
  disable_all_online_providers: boolean;
  hide_builtin_collections: boolean;
  hide_online_collections: boolean;
  community_catalog_url?: string | null;
  language?: AppLanguage;
  theme?: "light" | "dark" | "system";
  auto_check_updates?: boolean;
  confirm_before_destructive?: boolean;
  default_import_recursive?: boolean;
  default_skip_duplicates?: boolean;
  reduced_motion?: boolean;
  high_contrast_focus?: boolean;
  hide_legacy_discovery_banner?: boolean;
}

export interface BulkImportOptions {
  paths: string[];
  recursive: boolean;
  preserve_folder_collections: boolean;
  target_collection_id?: string | null;
  skip_duplicates: boolean;
}

export interface ImportItemOutcome {
  source_path: string;
  file_name: string;
  status: string;
  icon_id?: string | null;
  display_name?: string | null;
  collection_name?: string | null;
  preserved_original_ico: boolean;
  message?: string | null;
}

export interface BulkImportReport {
  total_discovered: number;
  imported_count: number;
  duplicate_count: number;
  failed_count: number;
  skipped_count: number;
  cancelled: boolean;
  created_collections: string[];
  items: ImportItemOutcome[];
  warnings: string[];
}

export interface ImportProgressPayload {
  processed: number;
  total: number;
  current_file: string;
  phase: string;
}

export interface ImportPreviewItem {
  source_path: string;
  file_name: string;
  detected_format: string;
  valid: boolean;
  error?: string | null;
  byte_size: number;
  width?: number | null;
  height?: number | null;
  variant_count?: number | null;
  preserved_original_ico: boolean;
  is_duplicate: boolean;
  preview_data_url?: string | null;
  target_collection_hint?: string | null;
}

export interface ImportPreviewResponse {
  items: ImportPreviewItem[];
  warnings: string[];
}

export interface CatalogCollectionSpec {
  id: string;
  provider_id: string;
  name: string;
  description?: string | null;
  license_name: string;
  is_online: boolean;
  item_count: number;
}

export interface CatalogItemSpec {
  id: string;
  provider_id: string;
  collection_id?: string | null;
  name: string;
  license_name: string;
  attribution: string;
  preview_data_url?: string | null;
  is_online: boolean;
  source_format: string;
  hue?: number | null;
  saturation?: number | null;
  lightness?: number | null;
}

export interface CatalogBrowseResponse {
  providers: ProviderRecord[];
  collections: CatalogCollectionSpec[];
  items: CatalogItemSpec[];
  notices: string[];
}

export interface CacheClearReport {
  removed_bytes: number;
  removed_files: number;
  preserved_library_assets: number;
}

export interface LegacyDiscoveredItem {
  file_path: string;
  file_name: string;
  display_name: string;
  source_bucket: string;
  source_type: string;
  provider_id: string;
  attribution: string;
  license_verified: boolean;
  already_in_library: boolean;
  byte_size: number;
  variant_count: number;
  preview_data_url?: string | null;
}

export interface LegacyDiscoveryReport {
  total_found: number;
  already_in_library_count: number;
  eligible_new_count: number;
  unverified_cache_count: number;
  items: LegacyDiscoveredItem[];
}

export interface LegacyImportResult {
  imported_count: number;
  already_present_count: number;
  skipped_invalid_count: number;
  imported_ids: string[];
}

export type ContextMenuMode = "off" | "classic" | "win11_modern";

export interface ContextMenuStatus {
  mode: ContextMenuMode;
  classic_enabled: boolean;
  win11_modern_enabled: boolean;
  classic_opt_out: boolean;
  win11_supported: boolean;
  developer_mode_enabled: boolean;
  has_msix_artifacts: boolean;
  exe_path: string;
  version: string;
  health_warning?: string | null;
  missing_pinned_count: number;
}

export interface ContextMenuSectionConfig {
  id: string;
  enabled: boolean;
  label: string;
}

export interface ContextMenuConfig {
  section_order: ContextMenuSectionConfig[];
  max_pinned_icons: number;
  max_favorite_icons: number;
  max_recent_icons: number;
  sync_favorites_to_menu: boolean;
  enabled_presets: string[];
  include_restore_action: boolean;
  include_open_app_action: boolean;
  include_import_action: boolean;
  custom_pin_titles: Record<string, string>;
  menu_title: string;
}

export interface ContextMenuCustomizationState {
  config: ContextMenuConfig;
  pinned_icons: LibraryIconView[];
  missing_pinned_icons: LibraryIconView[];
  favorite_icons: LibraryIconView[];
  recent_icons: LibraryIconView[];
  eligible_icons: LibraryIconView[];
  preset_colors: PresetColor[];
}

export interface PackAuthor {
  name: string;
  url?: string | null;
  email?: string | null;
}

export interface PackLicense {
  id: string;
  text_file?: string | null;
  attribution: string;
}

export interface PackCollectionSpec {
  id: string;
  name: string;
  description?: string | null;
}

export interface PackIconEntry {
  id: string;
  name: string;
  path: string;
  sha256: string;
  collection_ids: string[];
  tags: string[];
  license?: string | null;
  attribution?: string | null;
  preview?: string | null;
}

export interface PackManifest {
  format_version: string;
  id: string;
  name: string;
  description: string;
  version: string;
  author: PackAuthor;
  license: PackLicense;
  homepage?: string | null;
  preview?: string | null;
  tags: string[];
  collections: PackCollectionSpec[];
  icons: PackIconEntry[];
}

export interface PackIconPreviewItem {
  pack_icon_id: string;
  name: string;
  archive_path: string;
  sha256: string;
  variant_count: number;
  max_dimension: number;
  byte_size: number;
  collection_names: string[];
  is_duplicate_in_library: boolean;
  preview_data_url: string;
}

export interface PackConflictInfo {
  existing_version: string;
  existing_source_kind: string;
  installed_icon_count: number;
  user_customized_count: number;
  relation: string;
}

export interface PackPreviewResult {
  valid: boolean;
  manifest: PackManifest;
  license_text?: string | null;
  preview_data_url?: string | null;
  total_uncompressed_bytes: number;
  icon_count: number;
  conflict?: PackConflictInfo | null;
  warnings: string[];
  icons: PackIconPreviewItem[];
}

export interface PackInstallOptions {
  archive_path: string;
  destination_mode: "pack_collections" | "single_collection" | "all_only";
  target_collection_id?: string | null;
  conflict_strategy: "update" | "skip_if_same";
  skip_duplicates: boolean;
  mark_favorites: boolean;
}

export interface PackInstallProgressPayload {
  processed: number;
  total: number;
  current_item: string;
  phase: string;
}

export interface PackInstallReport {
  pack_id: string;
  version: string;
  status: string;
  imported_count: number;
  updated_count: number;
  preserved_customized_count: number;
  skipped_count: number;
  created_collections: string[];
  warnings: string[];
}

export interface PackExportInspection {
  total_icons: number;
  unique_asset_count: number;
  estimated_asset_bytes: number;
  verified_mit_isc_count: number;
  pack_reexport_count: number;
  user_imported_count: number;
  unverified_legacy_count: number;
  requires_license_acknowledgment: boolean;
  warnings: string[];
}

export interface PackExportOptions {
  collection_id?: string | null;
  icon_ids: string[];
  include_entire_library: boolean;
  output_path: string;
  pack_id: string;
  name: string;
  description: string;
  version: string;
  author_name: string;
  author_url?: string | null;
  license_id: string;
  attribution: string;
  homepage?: string | null;
  tags: string[];
  acknowledge_license_responsibility: boolean;
}

export interface PackExportReport {
  output_path: string;
  pack_id: string;
  version: string;
  icon_count: number;
  unique_asset_count: number;
  pack_sha256: string;
  byte_size: number;
  warnings: string[];
}

export interface InstalledPackSummary {
  pack_id: string;
  provider_id: string;
  name: string;
  description: string;
  version: string;
  author_name: string;
  author_url?: string | null;
  license_id: string;
  attribution_text: string;
  homepage_url?: string | null;
  tags: string[];
  source_kind: string;
  source_url?: string | null;
  pack_sha256?: string | null;
  preview_data_url?: string | null;
  is_builtin: boolean;
  enabled: boolean;
  hidden: boolean;
  installed_icon_count: number;
  user_customized_count: number;
  installed_at: number;
  updated_at: number;
}

export interface InstalledPackUninstallReport {
  pack_id: string;
  removed_icon_metadata_count: number;
  preserved_customized_count: number;
  preserved_asset_files_count: number;
  removed_collections: string[];
}

export interface BuiltinPackSummary {
  id: string;
  name: string;
  description: string;
  version: string;
  author_name: string;
  license_id: string;
  attribution: string;
  tags: string[];
  icon_count: number;
  preview_data_url: string;
  installed_version?: string | null;
  update_available: boolean;
}

export interface CommunityPackEntry {
  id: string;
  name: string;
  description: string;
  version: string;
  author_name: string;
  author_url?: string | null;
  license_id: string;
  attribution: string;
  homepage?: string | null;
  tags: string[];
  icon_count: number;
  download_url: string;
  preview_url?: string | null;
  sha256: string;
  byte_size: number;
  min_app_version?: string | null;
  installed_version?: string | null;
  update_available: boolean;
  preview_data_url?: string | null;
}

export interface CommunityBrowseResponse {
  catalog_name: string;
  source_label: string;
  from_cache: boolean;
  offline_blocked: boolean;
  trust_notice: string;
  warnings: string[];
  packs: CommunityPackEntry[];
}

export interface OnlineIconSetSpec {
  prefix: string;
  name: string;
  license: string;
  author: string;
}

export interface SafeSvgShape {
  tag: "path" | "circle" | "rect" | "ellipse" | "line" | "polyline" | "polygon";
  attrs: Record<string, string | number>;
}

export interface OnlineCatalogIcon {
  id: string;
  name: string;
  prefix: string;
  set_name: string;
  license: string;
  attribution: string;
  width: number;
  height: number;
  mode: number;
  shapes: SafeSvgShape[];
  category?: string | null;
}

export interface OnlineIconSearchResponse {
  query: string;
  total: number;
  from_cache: boolean;
  sets: OnlineIconSetSpec[];
  items: OnlineCatalogIcon[];
}

export interface OfflineDownloadedIcon {
  id: string;
  name: string;
  file_name: string;
  file_path: string;
  preview_data_url?: string | null;
  author?: CollectionAuthor | null;
  source_name?: string | null;
  license_note?: string | null;
}

export interface OfflineDownloadedCollection {
  collection_id: string;
  title: string;
  folder_path: string;
  source_name?: string | null;
  source_url?: string | null;
  license_note?: string | null;
  contributors: CollectionAuthor[];
  downloaded_at: number;
  icon_count: number;
  icons: OfflineDownloadedIcon[];
}

export interface OfflinePackProgressPayload {
  collection_id: string;
  title: string;
  processed: number;
  total: number;
  current_icon: string;
}

export interface OfflinePackDownloadReport {
  collection_id: string;
  title: string;
  folder_path: string;
  library_collection_id?: string | null;
  downloaded_count: number;
  skipped_existing_count: number;
  failed_count: number;
  cancelled: boolean;
  warnings: string[];
}

export interface OfflineIconifySetBundle {
  prefix: string;
  name: string;
  license: string;
  author: string;
  downloaded_at: number;
  icon_count: number;
  categories: string[];
  items: OnlineCatalogIcon[];
}

export interface PortableStatusInfo {
  is_portable: boolean;
  ini_path: string | null;
  data_root: string;
}
