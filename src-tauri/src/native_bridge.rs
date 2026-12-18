//! Blocking Rust API shared by native UI workers. No Tauri state, registry
//! registration, remote catalog fetches, or untracked folder modifications.
//! Clone a single bridge for all workers; never block the GPUI event thread.

pub mod community_gallery;
pub mod gallery;
pub mod history_preview;
pub mod legacy_design;
pub mod library_edits;
pub mod local_packs;
pub mod saved_workspace;

#[cfg(feature = "bundled-catalog")]
pub mod catalog;

use crate::commands::{
    color_icons, folder_icon, icon_convert, icon_designer, icon_import, icon_library, packs, undo,
};
use crate::shell::attributes;
use crate::storage::{
    db::{StorageStore, canonical_folder_key},
    design::{compute_file_sha256, preserve_design_document_assets},
    library::{SaveIconInput, atomic_write_durable_ico, sha256_hex},
    paths::AppPaths,
    profile_writer::ProfileWriter,
};
use image::ImageEncoder;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard};

pub use crate::commands::{
    builtin_packs::BuiltinPackSummary,
    color_icons::PresetColor,
    folder_icon::FolderDesignInfo,
    icon_designer::{DesignOptions, MAX_STICKER_LAYERS, StickerLayer},
    icon_import::{BulkImportOptions, BulkImportReport},
    icon_library::OfflineDownloadedCollection,
    packs::PackInstallReport,
    undo::{BatchOperationResult, UndoActionOutcome, UndoStateInfo},
};
pub use crate::storage::library::{
    LibraryCollection, LibraryIconView, LibraryQuery, LibrarySettings,
};

#[derive(Clone)]
pub struct NativeBridge {
    service: Arc<undo::StorageService>,
    writing: Arc<Mutex<()>>,
    cancellation: undo::OperationCancelState,
    reviewed_scope: Option<ReviewedScope>,
    #[cfg(feature = "personal-community-testing")]
    personal_community_lab: bool,
}

#[derive(Clone)]
struct ReviewedScope {
    fingerprint: String,
    roots: Option<Arc<[PathBuf]>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeFolderResult {
    pub folder_path: String,
    pub status: String,
    pub error: Option<String>,
}

/// A saved design revision bound to an existing local library item.
#[derive(Debug, Clone)]
pub struct SavedDesignRevision {
    pub id: String,
    pub name: String,
    asset_id: String,
    document_hash: String,
}

struct ApplyIcon {
    path: String,
    document: Option<String>,
    library_id: Option<String>,
}

const PROFILE_BUSY: &str = "Another change is in progress. Wait for it to finish.";

struct NativeWriteGuard<'a> {
    _profile: ProfileWriter,
    _local: MutexGuard<'a, ()>,
}

impl NativeBridge {
    /// Preview data and its history must stay separate from the installed
    /// build. Portable launches still keep all data next to the executable.
    pub fn open_preview() -> Result<Self, String> {
        let paths = preview_paths(AppPaths::default_local()?);
        #[cfg(feature = "personal-community-testing")]
        {
            let paths = community_gallery::personal::isolated_preview_paths(paths)?;
            let mut bridge = Self::open_with_paths(paths)?;
            bridge.personal_community_lab = true;
            Ok(bridge)
        }
        #[cfg(not(feature = "personal-community-testing"))]
        Self::open_with_paths(paths)
    }

    /// Compatibility entry point, not for a preview build or a test.
    pub fn open_default() -> Result<Self, String> {
        Self::open_with_paths(AppPaths::default_local()?)
    }

    pub fn open_with_paths(paths: AppPaths) -> Result<Self, String> {
        // Unlike StorageService::open_default, do not panic or silently
        // redirect history into a temporary directory on initialization error.
        // Opening initializes the profile and can migrate it. Include those
        // writes, not only later user commands, in the same writer boundary.
        let _profile = Self::profile_writer(&paths.data_root)?;
        let store = StorageStore::open(paths)?;
        let startup_warning = match store.migrate_legacy_history() {
            Ok(_) => store.get_meta("last_migration_error")?,
            Err(err) => Some(err),
        };
        Ok(Self {
            service: Arc::new(undo::StorageService {
                store,
                startup_warning,
            }),
            writing: Arc::new(Mutex::new(())),
            cancellation: undo::OperationCancelState::default(),
            reviewed_scope: None,
            #[cfg(feature = "personal-community-testing")]
            personal_community_lab: false,
        })
    }

    fn store(&self) -> &StorageStore {
        &self.service.store
    }

    fn profile_writer(root: &Path) -> Result<ProfileWriter, String> {
        ProfileWriter::try_acquire(root)?.ok_or_else(|| PROFILE_BUSY.to_owned())
    }

    fn lock(&self) -> Result<NativeWriteGuard<'_>, String> {
        let local = self.writing.try_lock().map_err(|err| match err {
            std::sync::TryLockError::WouldBlock => PROFILE_BUSY.to_owned(),
            std::sync::TryLockError::Poisoned(_) => {
                "Restart FolderPainter before making more changes.".to_string()
            }
        })?;
        let profile = Self::profile_writer(&self.store().paths.data_root)?;
        Ok(NativeWriteGuard {
            _profile: profile,
            _local: local,
        })
    }

    fn folder_write(&self) -> Result<NativeWriteGuard<'_>, String> {
        let guard = self.lock()?;
        if !self.store().list_interrupted_operations()?.is_empty() {
            return Err(
                "Check History for an interrupted operation before changing more folders.".into(),
            );
        }
        Ok(guard)
    }

    /// Requires a separately admitted installed Profile. Preview UI must
    /// never call it; the engine also verifies the exact installed app scope.
    pub fn explorer_status(
        &self,
    ) -> Result<crate::commands::context_menu::native::NativeExplorerStatus, String> {
        crate::commands::context_menu::native::inspect_admitted_explorer(self.store())
    }

    /// Execute only a mode/repair action explicitly reviewed in GPUI.
    pub fn change_explorer_menu(
        &self,
        shown: &crate::commands::context_menu::native::NativeExplorerStatus,
        action: crate::commands::context_menu::native::NativeExplorerAction,
    ) -> Result<crate::commands::context_menu::native::NativeExplorerStatus, String> {
        let _guard = self.lock()?;
        crate::commands::context_menu::native::change_admitted_explorer(self.store(), shown, action)
    }

    /// Prepare a fresh cancellation flag before a library write is queued.
    /// Share this one job with the UI's Cancel button, never reset it in the worker.
    pub fn for_library_job(&self) -> Self {
        Self {
            reviewed_scope: None,
            cancellation: Default::default(),
            ..self.clone()
        }
    }

    pub fn cancel(&self) {
        self.cancellation.cancel();
    }

    pub fn presets() -> Vec<PresetColor> {
        color_icons::list_preset_colors()
    }

    /// Preview the exact folder pixels without PNG/ICO serialization.
    pub fn preview_canvas(color: &PresetColor) -> Result<image::RgbaImage, String> {
        validate_hsl(color.hue, color.saturation, color.lightness)?;
        Ok(color_icons::tint_windows_folder(
            color.hue,
            color.saturation,
            color.lightness,
        ))
    }

    /// Generate a PNG without touching storage or the target.
    pub fn preview(color: &PresetColor) -> Result<Vec<u8>, String> {
        let canvas = Self::preview_canvas(color)?;
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(
                canvas.as_raw(),
                canvas.width(),
                canvas.height(),
                image::ExtendedColorType::Rgba8,
            )
            .map_err(|err| format!("Cannot create folder preview: {err}"))?;
        Ok(png)
    }

    pub fn decode_preview(data_url: &str) -> Result<Vec<u8>, String> {
        data_url
            .strip_prefix("data:image/png;base64,")
            .and_then(color_icons::base64_decode)
            .filter(|bytes| bytes.starts_with(b"\x89PNG\r\n\x1a\n"))
            .ok_or_else(|| "The icon has no valid PNG preview.".into())
    }

    pub fn validate(folder: &Path) -> Result<(), String> {
        if !folder.is_absolute() {
            return Err("Choose a folder using its full path.".into());
        }
        path_text(folder)?;
        folder_icon::validate_target_folder(folder)
    }

    /// Eligible folders and skipped junctions, using the same traversal as Apply.
    pub fn scope(folder: &Path, recursive: bool) -> Result<(usize, usize), String> {
        let (eligible, skipped, _) = Self::scope_snapshot(folder, recursive)?;
        Ok((eligible, skipped))
    }

    /// Compare membership, not just a count, if the tree changes while the
    /// user is viewing a recursive confirmation.
    pub fn scope_snapshot(
        folder: &Path,
        recursive: bool,
    ) -> Result<(usize, usize, String), String> {
        Self::scope_snapshot_many(&[folder.to_path_buf()], recursive)
    }

    /// Get the exact union of eligible directories. Duplicate roots, overlaps
    /// and excluded junctions count once. Explicit root order binds the
    /// primary name in confirmation and history.
    pub fn scope_snapshot_many(
        folders: &[PathBuf],
        recursive: bool,
    ) -> Result<(usize, usize, String), String> {
        let scope = collect_scope(folders, recursive, || Ok(()))?;
        Ok((scope.dirs.len(), scope.skipped_count, scope.fingerprint))
    }

    /// Create before dispatching a worker. The Cancel button targets this
    /// job, not another operation started on the same application's bridge.
    pub fn for_scope(&self, fingerprint: &str) -> Self {
        self.with_review(fingerprint, None)
    }

    /// Bind the entire selection to one tracked operation. Pass the first
    /// selected folder to Apply/Restore and the same recursive flag as the
    /// review. Apply/Restore reject changed selections before the first write.
    pub fn for_targets(&self, folders: &[PathBuf], fingerprint: &str) -> Self {
        self.with_review(fingerprint, Some(Arc::from(folders)))
    }

    fn with_review(&self, fingerprint: &str, roots: Option<Arc<[PathBuf]>>) -> Self {
        Self {
            cancellation: undo::OperationCancelState::default(),
            reviewed_scope: Some(ReviewedScope {
                fingerprint: fingerprint.to_owned(),
                roots,
            }),
            ..self.clone()
        }
    }

    pub fn current_icon_preview(&self, folder: &Path) -> Result<Option<Vec<u8>>, String> {
        Self::validate(folder)?;
        let current = folder_icon::get_folder_current_icon_preview_sync(path_text(folder)?)?;
        current
            .has_custom_icon
            .then(|| Self::decode_preview(&current.preview_data_url))
            .transpose()
    }

    pub fn current_design(&self, folder: &Path) -> Result<FolderDesignInfo, String> {
        Self::validate(folder)?;
        folder_icon::resolve_folder_design_with_store(self.store(), path_text(folder)?)
    }

    pub fn history(&self) -> Result<UndoStateInfo, String> {
        // Active operations are not interrupted operations. Don't let a
        // background refresh show a recovery prompt during a live write.
        let _guard = self.lock()?;
        undo::build_undo_state_info(&self.service)
    }

    /// Journaled, per-folder results in execution order. Excluded junctions
    /// never enter the journal; they are counted in the batch's skipped total.
    pub fn batch_results(&self, operation_id: &str) -> Result<Vec<NativeFolderResult>, String> {
        let _guard = self.lock()?;
        let items = self.store().get_operation_items(operation_id)?;
        if items.is_empty() {
            return Err("No folder changes were recorded for this operation.".into());
        }
        Ok(items
            .into_iter()
            .map(|item| NativeFolderResult {
                folder_path: item.folder_path,
                status: item.state,
                error: item.error_message,
            })
            .collect())
    }

    pub fn undo(&self, operation_id: Option<&str>) -> Result<UndoActionOutcome, String> {
        let _guard = self.folder_write()?;
        undo::execute_undo_op_with_store(self.store(), operation_id, false)
    }

    pub fn redo(&self) -> Result<UndoActionOutcome, String> {
        let _guard = self.folder_write()?;
        undo::execute_redo_with_store(self.store(), false)
    }

    /// Keep recorded changes only after explicit confirmation. The legacy
    /// recovery API treats unknown strategies as rollback; never pass those.
    pub fn recover_interrupted(
        &self,
        operation_id: &str,
        strategy: &str,
    ) -> Result<BatchOperationResult, String> {
        let _guard = self.lock()?;
        if strategy != "keep" {
            return Err("Only keeping recorded changes is supported in this preview.".into());
        }
        if !self
            .store()
            .list_interrupted_operations()?
            .iter()
            .any(|op| op.id == operation_id)
        {
            return Err("That operation is no longer awaiting recovery.".into());
        }
        // A pre-cutover journal records a path, not its durable identity.
        // A "pending" row may also have reached disk before its batch update.
        // Leave it visible for reconciliation; never call it a skipped change.
        if self
            .store()
            .get_operation_items(operation_id)?
            .iter()
            .any(|item| item.state == "pending")
        {
            return Err(
                "FolderPainter cannot verify the pending folder changes. The recovery record was left open."
                    .into(),
            );
        }
        undo::recover_interrupted_with_store(self.store(), operation_id, strategy)
    }

    pub fn restore(&self, folder: &Path, recursive: bool) -> Result<BatchOperationResult, String> {
        self.mutate(folder, recursive, false, || Ok(None))
    }

    pub fn apply_color(
        &self,
        folder: &Path,
        color: &PresetColor,
        recursive: bool,
        portable: bool,
    ) -> Result<BatchOperationResult, String> {
        validate_hsl(color.hue, color.saturation, color.lightness)?;
        self.mutate(folder, recursive, portable, || {
            let ico =
                color_icons::build_preset_ico_bytes(color.hue, color.saturation, color.lightness)?;
            let icon = persist_ico(&self.store().paths.icons_dir(), &ico)?;
            let document =
                color_icons::color_design_json(color.hue, color.saturation, color.lightness);
            Ok(Some(ApplyIcon {
                path: path_text(&icon)?.to_owned(),
                document: Some(document),
                library_id: None,
            }))
        })
    }

    pub fn apply_library(
        &self,
        folder: &Path,
        icon_id: &str,
        recursive: bool,
        portable: bool,
    ) -> Result<BatchOperationResult, String> {
        self.mutate(folder, recursive, portable, || {
            let icon = self.library_icon(icon_id)?;
            let path = Path::new(&icon.file_path);
            if !path.is_file()
                || attributes::is_reparse_point_or_symlink(path)
                || compute_file_sha256(path)? != icon.sha256
            {
                return Err(
                    "This icon is missing or has changed. Import it again before applying it."
                        .into(),
                );
            }
            // The design snapshotter persists assets from paths if present.
            // Never have it open arbitrary files named in a saved document.
            let document = icon
                .design_json
                .as_deref()
                .map(inline_snapshot)
                .transpose()?;
            Ok(Some(ApplyIcon {
                path: icon.file_path,
                document,
                library_id: Some(icon.id),
            }))
        })
    }

    fn mutate(
        &self,
        folder: &Path,
        recursive: bool,
        portable: bool,
        prepare: impl FnOnce() -> Result<Option<ApplyIcon>, String>,
    ) -> Result<BatchOperationResult, String> {
        let _guard = self.folder_write()?;
        let cancel = if self.reviewed_scope.is_some() {
            self.cancellation.0.clone()
        } else {
            self.cancellation.reset()
        };
        let check_cancel = || {
            if cancel.load(Ordering::Relaxed) {
                Err("Cancelled before changing any folder.".to_string())
            } else {
                Ok(())
            }
        };
        check_cancel()?;
        let single = [folder.to_path_buf()];
        let selected = self
            .reviewed_scope
            .as_ref()
            .and_then(|scope| scope.roots.as_deref())
            .unwrap_or(&single);
        if selected.first().map(PathBuf::as_path) != Some(folder) {
            return Err(SCOPE_CHANGED.into());
        }
        Self::validate(folder)?;
        let icon = prepare()?;
        let scope = collect_scope(selected, recursive, check_cancel)?;
        if let Some(approved) = &self.reviewed_scope
            && scope.fingerprint != approved.fingerprint
        {
            return Err(SCOPE_CHANGED.into());
        }
        check_cancel()?;
        let check_destination = |dir: &Path| scope.check(dir);
        undo::execute_collected_batch_with_store(
            self.store(),
            undo::CollectedBatch {
                roots: &scope.roots,
                dirs: &scope.dirs,
                recursive,
                skipped_reparse_count: scope.skipped_count as u32,
                check_destination: Some(&check_destination),
            },
            icon.as_ref().map(|selected| undo::TrackedIcon {
                path: &selected.path,
                portable,
                design_json: selected.document.as_deref(),
                source_icon_id: selected.library_id.as_deref(),
            }),
            &cancel,
            |_| Ok(()),
            |_, _, _| {},
        )
    }

    pub fn library(&self, query: &LibraryQuery) -> Result<Vec<LibraryIconView>, String> {
        self.store().query_library_icons(query)
    }

    fn library_icon(&self, id: &str) -> Result<LibraryIconView, String> {
        self.store()
            .get_library_icon(id)?
            .ok_or_else(|| "The selected icon is no longer in My Icons.".into())
    }

    pub fn collections(&self) -> Result<Vec<LibraryCollection>, String> {
        self.store().list_collections()
    }

    pub fn set_favorite(&self, icon_id: &str, favorite: bool) -> Result<(), String> {
        let _guard = self.lock()?;
        self.store()
            .set_icons_favorite(&[self.library_icon(icon_id)?.id], favorite)
    }

    pub fn settings(&self) -> Result<LibrarySettings, String> {
        self.store().get_library_settings()
    }

    pub fn save_settings(&self, settings: &LibrarySettings) -> Result<(), String> {
        let _guard = self.lock()?;
        self.store().save_library_settings(settings)
    }

    pub fn save_color(&self, color: &PresetColor) -> Result<(), String> {
        validate_hsl(color.hue, color.saturation, color.lightness)?;
        let _guard = self.lock()?;
        let canvas = color_icons::tint_windows_folder(color.hue, color.saturation, color.lightness);
        self.store().save_icon_to_library(SaveIconInput {
            display_name: color.name.clone(),
            ico_bytes: color_icons::encode_multi_res_ico(&canvas).map_err(|e| e.to_string())?,
            preview_data_url: Some(color_icons::encode_png_data_url(&canvas)?),
            design_json: Some(color_icons::color_design_json(
                color.hue,
                color.saturation,
                color.lightness,
            )),
            source_type: "generated_color".into(),
            provider_id: "builtin-presets".into(),
            attribution: Some(
                "Original procedural 3D folder artwork by FolderPainter (MIT)".into(),
            ),
            variant_count: 4,
            max_dimension: 256,
            source_format: "ico".into(),
            ..Default::default()
        })?;
        Ok(())
    }

    pub fn import_files(&self, options: &BulkImportOptions) -> Result<BulkImportReport, String> {
        let _guard = self.lock()?;
        icon_import::execute_bulk_import_with_store(
            self.store(),
            options,
            self.cancellation.0.as_ref(),
            |_| {},
        )
    }

    pub fn import_file(&self, path: &Path) -> Result<LibraryIconView, String> {
        if !path.is_file() {
            return Err("Choose a single image or ICO file.".into());
        }
        let report = self.for_library_job().import_files(&BulkImportOptions {
            paths: vec![path_text(path)?.to_owned()],
            skip_duplicates: self.settings()?.default_skip_duplicates,
            ..Default::default()
        })?;
        let item = report.items.into_iter().next().ok_or_else(|| {
            report
                .warnings
                .into_iter()
                .next()
                .unwrap_or_else(|| "No icon was imported.".into())
        })?;
        let id = item.icon_id.ok_or_else(|| {
            item.message
                .unwrap_or_else(|| "Could not import the selected file.".into())
        })?;
        self.library_icon(&id)
    }

    pub fn builtin_packs(&self) -> Result<Vec<BuiltinPackSummary>, String> {
        packs::list_builtin_packs_with_store(self.store())
    }

    pub fn install_builtin(&self, pack_id: &str) -> Result<PackInstallReport, String> {
        let _guard = self.lock()?;
        packs::install_builtin_pack_with_store(
            self.store(),
            pack_id,
            "skip_if_same",
            self.cancellation.0.as_ref(),
        )
    }

    /// Existing offline downloads stay usable even when Offline Lock is on.
    pub fn offline_gallery(&self) -> Result<Vec<OfflineDownloadedCollection>, String> {
        icon_library::list_offline_downloaded_collections_with_store(self.store())
    }

    pub fn save_offline_icon(
        &self,
        collection_id: &str,
        icon_id: &str,
    ) -> Result<LibraryIconView, String> {
        let _guard = self.lock()?;
        let collection = self
            .offline_gallery()?
            .into_iter()
            .find(|c| c.collection_id == collection_id)
            .ok_or_else(|| "The offline collection was not found.".to_string())?;
        let item = collection
            .icons
            .into_iter()
            .find(|i| i.id == icon_id)
            .ok_or_else(|| "That icon is no longer available offline.".to_string())?;
        // A manifest may move. Use only a simple file name in its actual
        // directory, never an arbitrary absolute path supplied by metadata.
        let root = Path::new(&collection.folder_path);
        let name = Path::new(&item.file_name);
        if name.file_name() != Some(name.as_os_str()) || item.file_name.contains(['/', '\\', ':']) {
            return Err("Invalid offline icon file name.".into());
        }
        let path = root.join(name);
        if attributes::is_reparse_point_or_symlink(root)
            || attributes::is_reparse_point_or_symlink(&path)
        {
            return Err("Offline icons cannot be links or junctions.".into());
        }
        let raw = icon_convert::read_validated_import_bytes(&path)?;
        let prepared = icon_convert::prepare_icon_payload_from_bytes(&raw)?;
        if !prepared.preserved_original_ico {
            return Err("Expected an ICO from this offline collection.".into());
        }
        let author = item
            .author
            .as_ref()
            .or_else(|| collection.contributors.first());
        let credit = [
            author.map(|a| a.name.as_str()),
            item.source_name
                .as_deref()
                .or(collection.source_name.as_deref()),
            item.license_note
                .as_deref()
                .or(collection.license_note.as_deref()),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
        self.store().ensure_provider_registered(
            "upstream-github-gallery",
            "Upstream GitHub Icon Gallery",
            "online",
            true,
            false,
            "Mixed (CC0-1.0 / Upstream Terms; Permission Pending)",
            None,
        )?;
        let result = self.store().save_icon_to_library(SaveIconInput {
            display_name: item.name,
            ico_bytes: prepared.ico_bytes,
            original_filename: Some(item.file_name),
            preview_data_url: Some(prepared.preview_data_url),
            source_sha256: Some(prepared.source_sha256),
            source_type: "online".into(),
            provider_id: "upstream-github-gallery".into(),
            attribution: Some(if credit.is_empty() {
                "Community Gallery".into()
            } else {
                credit
            }),
            source_format: prepared.source_format,
            preserved_original_ico: true,
            variant_count: prepared.variant_count,
            max_dimension: prepared.max_dimension,
            skip_if_duplicate: true,
            ..Default::default()
        })?;
        Ok(result.icon)
    }

    /// Saved designs only load inline raster data, never referenced paths or
    /// URLs. Manual file choices must come from the native file picker.
    pub fn load_design(raw: &str) -> Result<DesignOptions, String> {
        // v2 allows a bounded collection of embedded assets. Leave some
        // room for cover and badge images as well as old v1 documents.
        if raw.len() > 20 * 1024 * 1024 {
            return Err("This design is too large to open safely. Its icon is unchanged.".into());
        }
        let source: Value =
            serde_json::from_str(raw).map_err(|e| format!("Unreadable design: {e}"))?;
        let stacked = source["version"] == 2 && source["nativeDesignerVersion"] == 2;
        let legacy = source.get("version").is_none_or(|value| value == 1);
        let stack = source
            .get("stickerLayers")
            .or_else(|| source.get("sticker_layers"));
        let supported = source.is_object()
            && if stacked {
                stack.is_some_and(Value::is_array)
            } else {
                legacy && stack.is_none_or(Value::is_null)
            };
        if !supported {
            return Err(
                "Unsupported design version. The original icon has not been changed.".into(),
            );
        }
        let native = stacked || source["nativeDesignerVersion"] == 1;
        let has_vector = !stacked
            && source["selectedVectorId"]
                .as_str()
                .is_some_and(|s| !s.is_empty());
        let has_emoji = !stacked
            && source
                .get("selectedEmoji")
                .or_else(|| source.get("selected_emoji"))
                .and_then(Value::as_str)
                .is_some_and(|s| !s.is_empty());
        let has_badge_text = source["badgeText"]
            .as_str()
            .is_some_and(|text| !text.trim().is_empty());
        let badge_version = native.then(|| native_badge_version(&source)).flatten();
        let has_legacy_badge = has_badge_text && badge_version.is_none();
        if has_legacy_badge && native && source["nativeBadgeVersion"].is_number() {
            return Err(
                "This text badge needs a newer native editor. Its original icon is unchanged."
                    .into(),
            );
        }
        if has_vector || has_legacy_badge || (has_emoji && !native) {
            return Err("Open this emoji, vector or text design in the original editor to preserve its layers.".into());
        }
        let mut normalized =
            serde_json::to_value(DesignOptions::default()).map_err(|e| e.to_string())?;
        for &(field, key) in DESIGN_FIELDS {
            if stacked && is_single_sticker_field(field) {
                continue;
            }
            if let Some(value) = source.get(key).or_else(|| source.get(field)) {
                normalized[field] = value.clone();
            }
        }
        // The legacy editor persisted its vector brush color even when a
        // custom raster sticker was selected. Applying that brush to a PNG
        // would turn its colored pixels into a white silhouette on reopen.
        if !native && source.get("stickerTintHex").is_some() {
            normalized["sticker_tint_hex"] = Value::Null;
        }
        if !has_emoji {
            normalized["selected_emoji"] = Value::Null;
        }
        // The older WebView editor also wrote badgeColor. Only a native
        // editable label can use that metadata to regenerate its glyphs.
        // Frozen and recovered legacy rasters must keep their existing ink.
        if has_badge_text && let Some(version) = badge_version {
            let color = source.get("badgeColor").filter(|value| !value.is_null());
            if let Some(color) = color {
                let color = color.as_str().ok_or_else(invalid_text_color)?;
                normalized["text_color_hex"] = json!(Self::normalize_text_color(color)?);
            } else if version == 2 {
                return Err(
                    "This colored text badge is missing its fill. Its original icon is unchanged."
                        .into(),
                );
            }
        }
        // Built-in packs predate the v1 desktop document layout.
        if !stacked && source["base"].is_object() {
            for (key, field) in [
                ("hue", "hue"),
                ("sat", "saturation"),
                ("lit", "lightness"),
                ("saturation", "saturation"),
                ("lightness", "lightness"),
                ("showBase", "show_base"),
            ] {
                if let Some(v) = source["base"].get(key) {
                    normalized[field] = v.clone();
                }
            }
            for (key, field) in [
                ("dataUrl", "sticker_data_url"),
                ("scale", "sticker_scale"),
                ("offsetX", "sticker_offset_x"),
                ("offsetY", "sticker_offset_y"),
                ("opacity", "sticker_opacity"),
                ("tintHex", "sticker_tint_hex"),
                ("enabled", "show_sticker"),
            ] {
                if let Some(v) = source["sticker"].get(key) {
                    normalized[field] = v.clone();
                }
            }
        } else if !source["hue"].is_number() {
            return Err("The icon has no editable folder design.".into());
        }
        for (path, alias, embedded) in [
            (
                "customCoverPath",
                "custom_cover_path",
                "custom_cover_data_url",
            ),
            ("customStickerPath", "sticker_path", "sticker_data_url"),
        ] {
            if stacked && path == "customStickerPath" {
                continue;
            }
            if source
                .get(path)
                .or_else(|| source.get(alias))
                .and_then(Value::as_str)
                .is_some_and(|s| !s.is_empty())
                && normalized[embedded].is_null()
            {
                return Err(
                    "This older design needs a local image. Choose it again in the editor.".into(),
                );
            }
        }
        let options: DesignOptions =
            serde_json::from_value(normalized).map_err(|e| format!("Invalid design: {e}"))?;
        prepare_design(&options)
    }

    pub fn badge_text(raw: &str) -> Option<String> {
        let doc: Value = serde_json::from_str(raw).ok()?;
        native_badge_version(&doc)?;
        doc["badgeText"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .map(str::to_owned)
    }

    /// Canonical opaque text fill for the native renderer and document.
    /// Restrict to RGB hex so it is also safe to use as an SVG fill value.
    pub fn normalize_text_color(value: &str) -> Result<String, String> {
        let value = value.trim();
        let digits = value.strip_prefix('#').unwrap_or(value);
        if digits.len() != 6 || !digits.bytes().all(|ch| ch.is_ascii_hexdigit()) {
            return Err(invalid_text_color());
        }
        Ok(format!("#{}", digits.to_ascii_uppercase()))
    }

    /// Capture manually selected layer images once; the editor should use
    /// these same embedded bytes for preview, save and apply.
    pub fn prepare_design(options: &DesignOptions) -> Result<DesignOptions, String> {
        prepare_design(options)
    }

    /// Validate an imported or UI-rasterized sticker without flattening it.
    pub fn prepare_sticker_layer(layer: &StickerLayer) -> Result<StickerLayer, String> {
        icon_designer::validate_sticker_layer(layer)?;
        icon_designer::decode_sticker_png(layer)?;
        Ok(layer.clone())
    }

    /// Load a manually chosen image once. Only its name and embedded PNG
    /// are persisted; the filename is not followed when a design reopens.
    pub fn sticker_layer_from_file(path: &Path) -> Result<StickerLayer, String> {
        let data_url = prepare_design_image(Some(path_text(path)?), None, false)?
            .ok_or_else(|| "Choose an image file for this sticker.".to_string())?;
        let layer = StickerLayer {
            name: sticker_name(path.file_stem().and_then(|s| s.to_str())),
            data_url,
            ..Default::default()
        };
        icon_designer::validate_sticker_layer(&layer)?;
        Ok(layer)
    }

    /// Convert a loaded single-sticker document into editable entries. Copy
    /// its effective transform exactly and don't read unrelated assets.
    /// Set sticker_layers to Some(result) only when editing the stack.
    pub fn editable_sticker_layers(options: &DesignOptions) -> Result<Vec<StickerLayer>, String> {
        if let Some(layers) = &options.sticker_layers {
            icon_designer::validate_sticker_stack(layers)?;
            return Ok(layers.clone());
        }
        let Some(data_url) = prepare_design_image(
            options.sticker_path.as_deref(),
            options.sticker_data_url.as_deref(),
            false,
        )?
        else {
            return Ok(Vec::new());
        };
        let name = options.selected_emoji.as_deref().or_else(|| {
            options
                .sticker_path
                .as_deref()
                .and_then(|path| Path::new(path).file_stem().and_then(|stem| stem.to_str()))
        });
        let layer = StickerLayer {
            name: sticker_name(name),
            data_url,
            selected_emoji: options.selected_emoji.clone(),
            scale: options.sticker_scale.clamp(0.15, 1.0),
            offset_x: options.sticker_offset_x.clamp(-32_768.0, 32_768.0),
            offset_y: options.sticker_offset_y.clamp(-32_768.0, 32_768.0),
            opacity: options.sticker_opacity.clamp(0.0, 1.0),
            rotation_deg: options.sticker_rotation_deg,
            tint_hex: options
                .sticker_tint_hex
                .as_ref()
                .filter(|tint| icon_designer::parse_hex_color(tint).is_some())
                .cloned(),
        };
        Ok(vec![Self::prepare_sticker_layer(&layer)?])
    }

    /// The same composed pixels used for Apply and Save, with no encoding.
    pub fn preview_design_canvas(options: &DesignOptions) -> Result<image::RgbaImage, String> {
        icon_designer::render_designed_icon_canvas(&prepare_design_for_render(options)?)
    }

    pub fn preview_design(options: &DesignOptions) -> Result<Vec<u8>, String> {
        let (_, preview) =
            icon_designer::render_designed_icon_bytes(&prepare_design_for_render(options)?)?;
        Self::decode_preview(&preview)
    }

    pub fn save_design(&self, options: &DesignOptions) -> Result<LibraryIconView, String> {
        self.save_design_with_badge(options, "")
    }

    pub fn save_design_with_badge(
        &self,
        options: &DesignOptions,
        badge_text: &str,
    ) -> Result<LibraryIconView, String> {
        let _guard = self.lock()?;
        let options = prepare_design_for_render(options)?;
        let (ico_bytes, preview) = icon_designer::render_designed_icon_bytes(&options)?;
        let document = preserve_design_document_assets(
            &self.store().paths,
            &design_document(&options, badge_text)?,
        )?;
        let name = format!("Custom design {}", &sha256_hex(&ico_bytes)[..6]);
        let saved = self.store().save_icon_to_library(SaveIconInput {
            display_name: name,
            ico_bytes,
            preview_data_url: Some(preview),
            design_json: Some(document),
            source_type: "designed".into(),
            provider_id: "local-library".into(),
            attribution: Some("Designed locally in Icon Studio".into()),
            variant_count: 4,
            max_dimension: 256,
            source_format: "ico".into(),
            ..Default::default()
        })?;
        Ok(saved.icon)
    }

    pub fn open_saved_design(
        &self,
        icon_id: &str,
    ) -> Result<(String, Option<SavedDesignRevision>), String> {
        let icon = self.library_icon(icon_id)?;
        let document = icon
            .design_json
            .as_deref()
            .ok_or("There is no editable design for this icon.")?;
        let revision = Self::saved_design_revision(&icon);
        Ok((document.to_owned(), revision))
    }

    pub fn saved_design_revision(icon: &LibraryIconView) -> Option<SavedDesignRevision> {
        if icon.provider_id != "local-library"
            || icon.source_type != "designed"
            || !icon.file_exists
        {
            return None;
        }
        let document = icon.design_json.as_deref()?;
        let parsed: Value = serde_json::from_str(document).ok()?;
        if !matches!(
            parsed.get("nativeDesignerVersion").and_then(Value::as_u64),
            Some(1 | 2)
        ) || parsed.get("catalogSource").is_some()
            || parsed.get("gallerySource").is_some()
        {
            return None;
        }
        Some(SavedDesignRevision {
            id: icon.id.clone(),
            name: icon.display_name.clone(),
            asset_id: icon.asset_id.clone(),
            document_hash: sha256_hex(document.as_bytes()),
        })
    }

    /// Replace only the reviewed library entry. The database rechecks this
    /// revision inside the write transaction, even if another process edited it.
    pub fn update_reviewed_design(
        &self,
        revision: &SavedDesignRevision,
        options: &DesignOptions,
        badge_text: &str,
    ) -> Result<LibraryIconView, String> {
        let _guard = self.lock()?;
        let existing = self.library_icon(&revision.id)?;
        let current = Self::saved_design_revision(&existing)
            .ok_or("This entry is not an editable local design. Save a copy instead.")?;
        if current.asset_id != revision.asset_id || current.document_hash != revision.document_hash
        {
            return Err(
                "This saved design changed after you opened it. Reopen it or save a copy.".into(),
            );
        }
        Self::load_design(
            existing
                .design_json
                .as_deref()
                .ok_or("No editable design was found.")?,
        )?;
        let options = prepare_design_for_render(options)?;
        let document = design_document(&options, badge_text)?;
        let (ico, preview) = icon_designer::render_designed_icon_bytes(&options)?;
        let updated = self.store().update_designed_library_icon_if_current(
            &revision.id,
            &revision.asset_id,
            &revision.document_hash,
            ico,
            Some(preview),
            document,
        )?;
        Ok(updated.icon)
    }

    /// Move a local saved design to a new immutable icon asset. Folders
    /// already painted and Undo continue to use the previous bytes.
    pub fn update_saved_design(
        &self,
        icon_id: &str,
        options: &DesignOptions,
        badge_text: &str,
    ) -> Result<LibraryIconView, String> {
        let _guard = self.lock()?;
        let existing = self.library_icon(icon_id)?;
        if existing.provider_id != "local-library" || existing.source_type != "designed" {
            return Err("This icon is not a local design. Save a new copy instead.".into());
        }
        let original = existing.design_json.as_deref().ok_or_else(|| {
            "This icon has no editable design. Save a new copy instead.".to_string()
        })?;
        // Don't erase unsupported legacy layer styles by replacing a design
        // that could not be safely loaded in this editor.
        Self::load_design(original)?;
        let options = prepare_design_for_render(options)?;
        let doc = design_document(&options, badge_text)?;
        let (ico, preview) = icon_designer::render_designed_icon_bytes(&options)?;
        let updated =
            self.store()
                .update_designed_library_icon(icon_id, None, ico, Some(preview), doc)?;
        Ok(updated.icon)
    }

    pub fn apply_design(
        &self,
        folder: &Path,
        options: &DesignOptions,
        recursive: bool,
        portable: bool,
    ) -> Result<BatchOperationResult, String> {
        self.apply_design_with_badge(folder, options, "", recursive, portable)
    }

    pub fn apply_design_with_badge(
        &self,
        folder: &Path,
        options: &DesignOptions,
        badge_text: &str,
        recursive: bool,
        portable: bool,
    ) -> Result<BatchOperationResult, String> {
        self.mutate(folder, recursive, portable, || {
            let options = prepare_design_for_render(options)?;
            let (ico, _) = icon_designer::render_designed_icon_bytes(&options)?;
            let icon = persist_ico(&self.store().paths.designed_icons_dir(), &ico)?;
            let document = design_document(&options, badge_text)?;
            Ok(Some(ApplyIcon {
                path: path_text(&icon)?.to_owned(),
                document: Some(document),
                library_id: None,
            }))
        })
    }
}

const SCOPE_CHANGED: &str = "The folder selection has changed. Review it again before applying.";

#[derive(Debug, PartialEq, Eq, serde::Serialize)]
struct FolderStamp {
    location: String,
    // Windows and filesystems that expose the birth time can distinguish a
    // folder that was removed and replaced at the same path.
    created: Option<(u64, u32)>,
    #[cfg(unix)]
    device_and_inode: (u64, u64),
}

struct NativeScope {
    roots: Vec<PathBuf>,
    dirs: Vec<PathBuf>,
    skipped_count: usize,
    fingerprint: String,
    stamps: HashMap<PathBuf, FolderStamp>,
}

impl NativeScope {
    fn check(&self, dir: &Path) -> Result<(), String> {
        if self.stamps.get(dir) != Some(&folder_stamp(dir)?) {
            return Err(SCOPE_CHANGED.into());
        }
        for name in ["desktop.ini", undo::PORTABLE_ICON_FILENAME] {
            if attributes::is_reparse_point_or_symlink(&dir.join(name)) {
                return Err(format!(
                    "Refusing to change linked folder metadata ({name})."
                ));
            }
        }
        Ok(())
    }
}

fn folder_stamp(folder: &Path) -> Result<FolderStamp, String> {
    if attributes::is_reparse_point_or_symlink(folder) {
        return Err(format!(
            "Refusing to change a linked folder: {}",
            folder.display()
        ));
    }
    let location = std::fs::canonicalize(folder)
        .map_err(|e| format!("Could not resolve {}: {e}", folder.display()))?;
    let metadata = std::fs::metadata(&location)
        .map_err(|e| format!("Could not inspect {}: {e}", folder.display()))?;
    if !metadata.is_dir() {
        return Err(format!("Not a directory: {}", folder.display()));
    }
    #[cfg(unix)]
    use std::os::unix::fs::MetadataExt;
    Ok(FolderStamp {
        location: path_text(&location)?.to_owned(),
        created: metadata
            .created()
            .ok()
            .and_then(|when| when.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|since| (since.as_secs(), since.subsec_nanos())),
        #[cfg(unix)]
        device_and_inode: (metadata.dev(), metadata.ino()),
    })
}

fn friendly_location(location: &str) -> PathBuf {
    #[cfg(windows)]
    {
        // Use ordinary Explorer paths when they resolve to the same
        // destination. Keep the extended prefix where Windows requires it.
        let friendly = location
            .strip_prefix(r"\\?\UNC\")
            .map(|tail| format!(r"\\{tail}"))
            .or_else(|| location.strip_prefix(r"\\?\").map(str::to_owned));
        if let Some(candidate) = friendly
            && std::fs::canonicalize(&candidate).as_deref().ok() == Some(Path::new(location))
        {
            return PathBuf::from(candidate);
        }
    }
    PathBuf::from(location)
}

fn collect_scope(
    selected: &[PathBuf],
    recursive: bool,
    check_cancel: impl Fn() -> Result<(), String>,
) -> Result<NativeScope, String> {
    if selected.is_empty() {
        return Err("Choose at least one destination folder.".into());
    }
    let limit = folder_icon::MAX_RECURSIVE_DIRS;
    if selected.len() > limit {
        return Err(format!(
            "Choose no more than {limit} destination folders at once."
        ));
    }
    let mut roots = Vec::new();
    let mut root_keys = BTreeSet::new();
    let mut skipped_keys = BTreeSet::new();
    let mut stamps = HashMap::<PathBuf, FolderStamp>::new();
    let mut by_key = BTreeMap::<String, PathBuf>::new();
    let mut dirs = Vec::new();
    for root in selected {
        check_cancel()?;
        NativeBridge::validate(root)?;
        let root_stamp = folder_stamp(root)?;
        let location = friendly_location(&root_stamp.location);
        if !root_keys.insert(location.clone()) {
            continue;
        }
        let tree = folder_icon::collect_directories_checked(&location, recursive, &check_cancel)?;
        if folder_stamp(&location)? != root_stamp {
            return Err(SCOPE_CHANGED.into());
        }
        roots.push(location);
        for dir in tree.dirs {
            check_cancel()?;
            let stamp = folder_stamp(&dir)?;
            let key = canonical_folder_key(&stamp.location);
            if let Some(duplicate) = by_key.get(&key) {
                if stamps.get(duplicate) != Some(&stamp) {
                    return Err(format!(
                        "History cannot safely distinguish {} and {}.",
                        duplicate.display(),
                        dir.display()
                    ));
                }
                continue;
            }
            if dirs.len() == limit {
                return Err(format!(
                    "This selection exceeds the {limit}-folder batch limit."
                ));
            }
            let path = if canonical_folder_key(path_text(&dir)?) == key {
                dir
            } else {
                friendly_location(&stamp.location)
            };
            by_key.insert(key, path.clone());
            stamps.insert(path.clone(), stamp);
            dirs.push(path);
        }
        for link in tree.skipped_reparse {
            check_cancel()?;
            skipped_keys.insert(path_text(&link)?.to_owned());
        }
    }
    // Hash the exact writable paths, excluded junctions, explicit roots,
    // and mode. Sorted keys make overlap traversal order irrelevant.
    let unique = by_key
        .values()
        .map(|path| &stamps[path])
        .collect::<Vec<_>>();
    let bytes = serde_json::to_vec(&(recursive, &roots, unique, &skipped_keys))
        .map_err(|e| e.to_string())?;
    Ok(NativeScope {
        roots,
        dirs,
        skipped_count: skipped_keys.len(),
        fingerprint: sha256_hex(&bytes),
        stamps,
    })
}

fn inline_snapshot(raw: &str) -> Result<String, String> {
    let mut doc: Value = serde_json::from_str(raw).map_err(|e| format!("Invalid design: {e}"))?;
    let obj = doc
        .as_object_mut()
        .ok_or_else(|| "Invalid design document.".to_string())?;
    for (path, data) in [
        ("customCoverPath", "coverDataUrl"),
        ("customStickerPath", "customStickerDataUrl"),
    ] {
        if obj
            .remove(path)
            .is_some_and(|v| v.as_str().is_some_and(|s| !s.is_empty()))
            && !obj
                .get(data)
                .and_then(Value::as_str)
                .is_some_and(|s| s.starts_with("data:image/"))
        {
            return Err(
                "This design is missing an embedded image. Reopen it in the original editor."
                    .into(),
            );
        }
    }
    Ok(doc.to_string())
}

fn preview_paths(installed: AppPaths) -> AppPaths {
    let root = installed.data_root.join("gpui-preview");
    AppPaths {
        legacy_root: root.join("legacy"),
        portable_ini_path: installed
            .portable_ini_path
            .map(|_| root.join("portable.ini")),
        data_root: root,
    }
}

fn path_text(path: &Path) -> Result<&str, String> {
    path.to_str()
        .ok_or_else(|| "This path cannot be saved without losing characters.".into())
}

fn invalid_text_color() -> String {
    "Enter a text color as six hex digits, for example #60A5FA.".into()
}

fn native_badge_version(doc: &Value) -> Option<u64> {
    match doc["nativeBadgeVersion"].as_u64() {
        Some(version @ (1 | 2)) => Some(version),
        _ => None,
    }
}

fn validate_hsl(hue: f32, saturation: f32, lightness: f32) -> Result<(), String> {
    if !(0.0..=360.0).contains(&hue)
        || !(0.0..=1.0).contains(&saturation)
        || !(0.0..=1.0).contains(&lightness)
    {
        return Err("Choose hue 0–360 and saturation and lightness between 0% and 100%.".into());
    }
    Ok(())
}

fn persist_ico(directory: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
    let digest = sha256_hex(bytes);
    let path = directory.join(format!("native_{digest}.ico"));
    atomic_write_durable_ico(&path, bytes)?;
    if attributes::is_reparse_point_or_symlink(&path) || compute_file_sha256(&path)? != digest {
        return Err(
            "The stored icon has changed. Check the icon folder before trying again.".into(),
        );
    }
    Ok(path)
}

// Match the on-disk DesignerDocumentState schema, not serde's snake_case
// command DTO. Only safe raster data crosses this boundary, never saved paths.
const DESIGN_FIELDS: &[(&str, &str)] = &[
    ("hue", "hue"),
    ("saturation", "saturation"),
    ("lightness", "lightness"),
    ("custom_cover_data_url", "coverDataUrl"),
    ("cover_fit_mode", "coverFitMode"),
    ("cover_scale", "coverScale"),
    ("cover_offset_x", "coverOffsetX"),
    ("cover_offset_y", "coverOffsetY"),
    ("cover_rotation_deg", "coverRotationDeg"),
    ("sticker_layers", "stickerLayers"),
    ("sticker_data_url", "customStickerDataUrl"),
    ("selected_emoji", "selectedEmoji"),
    ("sticker_scale", "stickerScale"),
    ("sticker_offset_x", "stickerOffsetX"),
    ("sticker_offset_y", "stickerOffsetY"),
    ("sticker_opacity", "stickerOpacity"),
    ("sticker_tint_hex", "stickerTintHex"),
    ("sticker_rotation_deg", "stickerRotationDeg"),
    ("text_overlay_data_url", "textOverlayDataUrl"),
    ("text_scale", "textScale"),
    ("text_offset_x", "textOffsetX"),
    ("text_offset_y", "textOffsetY"),
    ("text_rotation_deg", "textRotationDeg"),
    ("show_base", "showBase"),
    ("show_cover", "showCover"),
    ("show_sticker", "showSticker"),
    ("show_text", "showText"),
];

fn is_single_sticker_field(field: &str) -> bool {
    matches!(
        field,
        "sticker_data_url"
            | "selected_emoji"
            | "sticker_scale"
            | "sticker_offset_x"
            | "sticker_offset_y"
            | "sticker_opacity"
            | "sticker_tint_hex"
            | "sticker_rotation_deg"
    )
}

fn sticker_name(name: Option<&str>) -> String {
    let clean: String = name
        .unwrap_or("Sticker")
        .trim()
        .chars()
        .filter(|ch| !ch.is_control())
        .take(32)
        .collect();
    if clean.trim().is_empty() {
        "Sticker".into()
    } else {
        clean
    }
}

fn design_document(options: &DesignOptions, badge_text: &str) -> Result<String, String> {
    let source = serde_json::to_value(options).map_err(|e| e.to_string())?;
    // Earlier native builds refuse v2 documents instead of silently opening
    // or replacing a multilayer sticker design as a singleton.
    let stacked = options.sticker_layers.is_some();
    let version = if stacked { 2 } else { 1 };
    let mut doc = json!({"version":version, "nativeDesignerVersion":version});
    if !badge_text.trim().is_empty() {
        if options.show_text && options.text_overlay_data_url.is_none() {
            return Err("Finish rendering the label before saving this design.".into());
        }
        doc["badgeText"] = json!(badge_text);
        let color = options
            .text_color_hex
            .as_deref()
            .map(NativeBridge::normalize_text_color)
            .transpose()?;
        // Older native builds regenerate editable v1 labels in white. A
        // colored v2 badge makes them decline editing instead of flattening
        // the color on the next save. The enclosing design version stays.
        let badge_version = if color.as_deref().is_some_and(|c| c != "#FFFFFF") {
            2
        } else {
            1
        };
        doc["nativeBadgeVersion"] = json!(badge_version);
        if let Some(color) = color {
            doc["badgeColor"] = json!(color);
        }
    }
    for &(field, key) in DESIGN_FIELDS {
        if (stacked && is_single_sticker_field(field)) || (!stacked && field == "sticker_layers") {
            continue;
        }
        doc[key] = source[field].clone();
    }
    Ok(doc.to_string())
}

fn prepare_design(options: &DesignOptions) -> Result<DesignOptions, String> {
    prepare_design_impl(options, true)
}

fn prepare_design_for_render(options: &DesignOptions) -> Result<DesignOptions, String> {
    // Visible stack images are decoded and checked by the renderer itself.
    // Don't decode every sticker twice for each preview frame.
    prepare_design_impl(options, false)
}

fn prepare_design_impl(
    options: &DesignOptions,
    validate_stack_images: bool,
) -> Result<DesignOptions, String> {
    validate_hsl(options.hue, options.saturation, options.lightness)?;
    icon_designer::validate_layer_transforms(options)?;
    let mut prepared = options.clone();
    prepared.text_color_hex = options
        .text_color_hex
        .as_deref()
        .map(NativeBridge::normalize_text_color)
        .transpose()?;
    if let Some(layers) = &prepared.sticker_layers {
        if validate_stack_images || !prepared.show_sticker {
            for layer in layers {
                icon_designer::decode_sticker_png(layer)?;
            }
        }
        // Stack is authoritative even when empty; drop old path references
        // rather than re-read, serialize or accidentally render them.
        prepared.sticker_path = None;
        prepared.sticker_data_url = None;
        prepared.selected_emoji = None;
    }
    for (path, data, restrict_aspect) in [
        (
            prepared.custom_cover_path.take(),
            &mut prepared.custom_cover_data_url,
            options.cover_fit_mode.as_deref() != Some("contain"),
        ),
        (
            prepared.sticker_path.take(),
            &mut prepared.sticker_data_url,
            false,
        ),
        (None, &mut prepared.text_overlay_data_url, false),
    ] {
        *data = prepare_design_image(path.as_deref(), data.as_deref(), restrict_aspect)?;
    }
    if let Some(emoji) = prepared.selected_emoji.as_deref() {
        if emoji.len() > 128 || emoji.trim().is_empty() || emoji.chars().any(char::is_control) {
            return Err("Choose a single emoji sticker.".into());
        }
        if prepared.sticker_data_url.is_none() {
            return Err("Render the emoji sticker before saving or applying this design.".into());
        }
    }
    Ok(prepared)
}

fn prepare_design_image(
    path: Option<&str>,
    data_url: Option<&str>,
    restrict_aspect: bool,
) -> Result<Option<String>, String> {
    let rgba = if let Some(selected) = path {
        let file = Path::new(selected);
        if !file.is_absolute() || attributes::is_reparse_point_or_symlink(file) {
            return Err("Choose a local image file, not a shortcut or link.".into());
        }
        icon_convert::decode_image_path_sniffed(file, icon_convert::MAX_IMPORT_FILE_BYTES)?
    } else if let Some(url) = data_url {
        let (mime, encoded) = url.split_once(";base64,").ok_or_else(|| {
            "Only embedded images are supported. Choose a local image.".to_string()
        })?;
        if !matches!(
            mime,
            "data:image/png"
                | "data:image/jpeg"
                | "data:image/webp"
                | "data:image/bmp"
                | "data:image/x-icon"
        ) || encoded.len() > (icon_convert::MAX_IMPORT_FILE_BYTES as usize).div_ceil(3) * 4
        {
            return Err("Choose a PNG, JPEG, WebP, BMP or ICO file under 10 MiB.".into());
        }
        let bytes = color_icons::base64_decode(encoded)
            .ok_or_else(|| "Could not decode the embedded image.".to_string())?;
        icon_convert::decode_image_bytes_sniffed(&bytes)?
    } else {
        return Ok(None);
    };
    if restrict_aspect {
        let (w, h) = rgba.dimensions();
        if w.max(h) > 16 * w.min(h) {
            return Err(
                "This cover is too wide or tall. Choose Contain or crop the image first.".into(),
            );
        }
    }
    icon_convert::encode_rgba_preview_data_url(&rgba).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::desktop_ini;
    use std::fs;
    use tempfile::tempdir;

    fn isolated() -> (tempfile::TempDir, NativeBridge, PathBuf) {
        let temp = tempdir().unwrap();
        let paths = AppPaths::with_roots(temp.path().join("db"), temp.path().join("old"));
        let target = temp.path().join("Project ૧");
        fs::create_dir_all(&target).unwrap();
        (temp, NativeBridge::open_with_paths(paths).unwrap(), target)
    }

    #[test]
    fn preview_storage_is_isolated_in_portable_and_installed_modes() {
        let tmp = tempdir().unwrap();
        let main_ini = tmp.path().join("portable.ini");
        fs::write(&main_ini, "[Settings]\ntheme=dark\n").unwrap();
        for stable in [
            AppPaths::portable(tmp.path(), main_ini.clone()),
            AppPaths::with_roots(tmp.path().join("installed"), tmp.path().join("legacy")),
        ] {
            let paths = preview_paths(stable.clone());
            let bridge = NativeBridge::open_with_paths(paths.clone()).unwrap();
            assert!(bridge.settings().unwrap().disable_all_online_providers);
            assert_ne!(paths.legacy_root, stable.legacy_root);
            assert!(paths.db_path().exists());
            assert!(!stable.db_path().exists());
            assert_eq!(
                paths.portable_ini_path.is_some(),
                stable.portable_ini_path.is_some()
            );
            let mut settings = bridge.settings().unwrap();
            settings.reduced_motion = true;
            bridge.save_settings(&settings).unwrap();
            assert!(
                NativeBridge::open_with_paths(paths)
                    .unwrap()
                    .settings()
                    .unwrap()
                    .reduced_motion
            );
        }
        assert_eq!(
            fs::read_to_string(main_ini).unwrap(),
            "[Settings]\ntheme=dark\n"
        );
    }

    #[test]
    fn preview_never_changes_target_and_invalid_input_never_mutates() {
        let (_tmp, bridge, folder) = isolated();
        let mut color = NativeBridge::presets()[1].clone();
        let bytes = NativeBridge::preview(&color).unwrap();
        assert_eq!(image::load_from_memory(&bytes).unwrap().width(), 256);
        assert_eq!(bridge.current_icon_preview(&folder).unwrap(), None);
        assert!(NativeBridge::validate(Path::new("relative")).is_err());
        assert!(
            bridge
                .apply_library(&folder, "absent", false, false)
                .is_err()
        );
        color.hue = f32::NAN;
        assert!(NativeBridge::preview(&color).is_err());
        assert!(bridge.apply_color(&folder, &color, false, false).is_err());
        assert_eq!(fs::read_dir(folder).unwrap().count(), 0);
        assert_eq!(
            fs::read_dir(bridge.store().paths.icons_dir())
                .unwrap()
                .count(),
            0
        );
        assert_eq!(bridge.history().unwrap().undo_count, 0);
    }

    #[test]
    fn journal_and_editable_design_survive_restart_and_undo_is_not_restore() {
        let (_tmp, bridge, folder) = isolated();
        let child = folder.join("Not selected");
        fs::create_dir(&child).unwrap();
        let preset = &NativeBridge::presets()[3];
        let reviewed = NativeBridge::scope_snapshot(&folder, false).unwrap();
        assert_eq!(reviewed.0, 1);
        let result = bridge
            .for_scope(&reviewed.2)
            .apply_color(&folder, preset, false, false)
            .unwrap();
        assert_eq!(result.status, "completed");
        assert_eq!(result.succeeded, 1);
        assert!(!child.join("desktop.ini").exists());
        let paths = bridge.store().paths.clone();
        drop(bridge);
        let bridge = NativeBridge::open_with_paths(paths).unwrap();
        assert_eq!(
            bridge.history().unwrap().last_undo.unwrap().id,
            result.operation_id
        );
        let doc = bridge.current_design(&folder).unwrap().design_json.unwrap();
        assert_eq!(NativeBridge::load_design(&doc).unwrap().hue, preset.hue);
        assert_eq!(
            bridge.current_icon_preview(&folder).unwrap().unwrap(),
            NativeBridge::preview(preset).unwrap()
        );
        assert_eq!(bridge.restore(&folder, false).unwrap().status, "completed");
        assert!(!bridge.current_design(&folder).unwrap().has_custom_icon);
        assert_eq!(
            bridge.undo(Some(&result.operation_id)).unwrap().status,
            "conflict"
        );
        assert_eq!(bridge.undo(None).unwrap().status, "completed");
        assert!(bridge.current_design(&folder).unwrap().has_custom_icon);
        assert_eq!(bridge.redo().unwrap().status, "completed");
        assert!(!bridge.current_design(&folder).unwrap().has_custom_icon);
    }

    #[test]
    fn recursive_portable_apply_and_undo_restore_previous_files() {
        let (_tmp, bridge, folder) = isolated();
        let child = folder.join("Nested");
        fs::create_dir(&child).unwrap();
        let original = desktop_ini::encode_utf16le_bom("[ViewState]\r\nMode=1\r\n");
        fs::write(child.join("desktop.ini"), &original).unwrap();
        let (count, skipped, digest) = NativeBridge::scope_snapshot(&folder, true).unwrap();
        assert_eq!((count, skipped), (2, 0));
        let result = bridge
            .for_scope(&digest)
            .apply_color(&folder, &NativeBridge::presets()[4], true, true)
            .unwrap();
        assert_eq!(result.succeeded, 2);
        for dir in [&folder, &child] {
            assert!(dir.join(undo::PORTABLE_ICON_FILENAME).is_file());
            assert_eq!(
                desktop_ini::read_icon_resource(dir).unwrap().as_deref(),
                Some(undo::PORTABLE_ICON_FILENAME)
            );
        }
        assert_eq!(
            bridge.undo(Some(&result.operation_id)).unwrap().status,
            "completed"
        );
        assert_eq!(fs::read(child.join("desktop.ini")).unwrap(), original);
        assert!(!folder.join("desktop.ini").exists());
        assert!(!child.join(undo::PORTABLE_ICON_FILENAME).exists());
    }

    #[test]
    fn rejects_scope_changes_even_at_equal_count_and_remembers_early_cancel() {
        let (_tmp, bridge, folder) = isolated();
        fs::create_dir(folder.join("A")).unwrap();
        let (count, _, digest) = NativeBridge::scope_snapshot(&folder, true).unwrap();
        fs::rename(folder.join("A"), folder.join("B")).unwrap();
        let after = NativeBridge::scope_snapshot(&folder, true).unwrap();
        assert_eq!(count, after.0);
        assert_ne!(digest, after.2);
        let result = bridge.for_scope(&digest).apply_color(
            &folder,
            &NativeBridge::presets()[2],
            true,
            false,
        );
        assert!(result.unwrap_err().contains("Review"));
        let job = bridge.for_scope(&after.2);
        job.clone().cancel();
        assert!(
            job.restore(&folder, true)
                .unwrap_err()
                .contains("Cancelled")
        );
        assert!(!folder.join("desktop.ini").exists());
        assert!(!folder.join("B").join("desktop.ini").exists());
        assert!(!bridge.history().unwrap().can_undo);
    }

    #[test]
    fn rejects_concurrent_writers_and_only_keeps_interrupted_records() {
        let (_tmp, bridge, folder) = isolated();
        let guard = bridge.lock().unwrap();
        assert!(bridge.clone().restore(&folder, false).is_err());
        drop(guard);
        let journal = bridge
            .store()
            .begin_operation(
                "restore",
                path_text(&folder).unwrap(),
                "Project",
                None,
                false,
                None,
                &[crate::storage::db::NewOperationItem {
                    folder_path: path_text(&folder).unwrap().to_owned(),
                    ..Default::default()
                }],
            )
            .unwrap();
        assert!(bridge.restore(&folder, false).is_err());
        assert!(
            bridge
                .recover_interrupted(&journal.operation_id, "typo")
                .is_err()
        );
        // A durable skip is known not to have started. A pending item is not.
        bridge
            .store()
            .update_items_batch(&[(journal.item_ids[0], "skipped", None, None)])
            .unwrap();
        let kept = bridge
            .recover_interrupted(&journal.operation_id, "keep")
            .unwrap();
        assert_eq!((kept.succeeded, kept.skipped), (0, 1));
        assert!(
            bridge
                .recover_interrupted(&journal.operation_id, "keep")
                .is_err()
        );
        assert!(bridge.history().unwrap().interrupted_operations.is_empty());
    }

    fn legacy_pending_item(
        folder: &Path,
        original_ini: &[u8],
    ) -> crate::storage::db::NewOperationItem {
        crate::storage::db::NewOperationItem {
            folder_path: path_text(folder).unwrap().to_owned(),
            original_desktop_ini_existed: true,
            original_desktop_ini_raw: Some(original_ini.to_vec()),
            ..Default::default()
        }
    }

    fn assert_keep_is_quarantined(bridge: &NativeBridge, operation_id: &str) {
        let result = bridge.recover_interrupted(operation_id, "keep");
        assert!(
            result.is_err(),
            "unproven changes must not be finalized or counted as skipped: {result:?}"
        );
        let stored = bridge.store().get_operation(operation_id).unwrap().unwrap();
        assert_eq!(stored.status, "in_progress");
        assert_eq!(stored.stack_state, "journal");
        assert_eq!(
            (
                stored.succeeded_count,
                stored.failed_count,
                stored.skipped_count
            ),
            (0, 0, 0)
        );
        let history = bridge.history().unwrap();
        assert!(!history.can_undo);
        assert!(
            history
                .interrupted_operations
                .iter()
                .any(|op| op.id == operation_id)
        );
    }

    #[test]
    fn interrupted_keep_retains_pending_ini_change_even_with_an_applied_sibling() {
        let (temp, bridge, folder) = isolated();
        let completed = temp.path().join("Already completed");
        fs::create_dir(&completed).unwrap();
        let path = folder.join("desktop.ini");
        let original = b"[.ShellClassInfo]\r\nIconResource=old.ico,0\r\n[ViewState]\r\nMode=1\r\n";
        let changed = b"[ViewState]\r\nMode=1\r\n";
        fs::write(&path, original).unwrap();
        let journal = bridge
            .store()
            .begin_operation(
                "restore",
                path_text(&folder).unwrap(),
                "Crash fixture",
                None,
                false,
                None,
                &[
                    crate::storage::db::NewOperationItem {
                        folder_path: path_text(&completed).unwrap().to_owned(),
                        ..Default::default()
                    },
                    legacy_pending_item(&folder, original),
                ],
            )
            .unwrap();
        bridge
            .store()
            .update_items_batch(&[(journal.item_ids[0], "applied", None, None)])
            .unwrap();

        // A regular metadata write completed before its journal update.
        // There is no subprocess, Explorer call, or actual profile involved.
        fs::write(&path, changed).unwrap();
        assert_keep_is_quarantined(&bridge, &journal.operation_id);
        let items = bridge
            .store()
            .get_operation_items(&journal.operation_id)
            .unwrap();
        assert_eq!(
            (items[0].state.as_str(), items[1].state.as_str()),
            ("applied", "pending")
        );
        assert_eq!(
            items[1].original_desktop_ini_raw.as_deref(),
            Some(original.as_slice())
        );
        assert_eq!(fs::read(&path).unwrap(), changed);
    }

    #[test]
    fn interrupted_keep_retains_unproven_directory_even_when_bytes_match() {
        for replace in [false, true] {
            let (temp, bridge, folder) = isolated();
            let path = folder.join("desktop.ini");
            let original = b"[ViewState]\r\nMode=1\r\n";
            fs::write(&path, original).unwrap();
            let journal = bridge
                .store()
                .begin_operation(
                    "restore",
                    path_text(&folder).unwrap(),
                    "Crash fixture",
                    None,
                    false,
                    None,
                    &[legacy_pending_item(&folder, original)],
                )
                .unwrap();

            let parked = temp.path().join("Original directory");
            fs::rename(&folder, &parked).unwrap();
            if replace {
                fs::create_dir(&folder).unwrap();
                fs::write(&path, original).unwrap();
            }

            // A missing path and a replacement with identical bytes both
            // lack durable evidence that the journal names the same directory.
            assert_keep_is_quarantined(&bridge, &journal.operation_id);
            let items = bridge
                .store()
                .get_operation_items(&journal.operation_id)
                .unwrap();
            assert_eq!(items[0].state, "pending");
            assert_eq!(fs::read(parked.join("desktop.ini")).unwrap(), original);
            if replace {
                assert_eq!(fs::read(&path).unwrap(), original);
            } else {
                assert!(!folder.exists());
            }
        }
    }

    #[test]
    fn test_profile_writer_independent_bridges_serialize_same_profile() {
        let (tmp, primary, target) = isolated();
        let paths = primary.store().paths.clone();
        let peer = NativeBridge::open_with_paths(paths.clone()).unwrap();
        let other_target = tmp.path().join("Another profile");
        fs::create_dir(&other_target).unwrap();
        let other = NativeBridge::open_with_paths(AppPaths::with_roots(
            tmp.path().join("other-db"),
            tmp.path().join("other-legacy"),
        ))
        .unwrap();
        let color = NativeBridge::presets()[2].clone();

        let writer = primary.lock().unwrap();
        let err = peer.apply_color(&target, &color, false, true).unwrap_err();
        assert!(err.contains("in progress"), "{err}");
        assert!(!target.join("desktop.ini").exists());
        assert!(!target.join(undo::PORTABLE_ICON_FILENAME).exists());
        assert_eq!(fs::read_dir(paths.icons_dir()).unwrap().count(), 0);
        assert!(peer.history().err().unwrap().contains("in progress"));
        assert!(
            NativeBridge::open_with_paths(paths.clone())
                .err()
                .unwrap()
                .contains("in progress")
        );
        assert!(
            peer.store()
                .list_interrupted_operations()
                .unwrap()
                .is_empty()
        );
        assert!(
            peer.store()
                .list_operations_by_stack("undo")
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            other
                .apply_color(&other_target, &color, false, true)
                .unwrap()
                .status,
            "completed"
        );

        drop(writer);
        assert_eq!(
            peer.apply_color(&target, &color, false, true)
                .unwrap()
                .status,
            "completed"
        );
        assert!(target.join("desktop.ini").is_file());
        assert_eq!(primary.history().unwrap().undo_count, 1);
    }

    #[test]
    fn test_profile_writer_malformed_path_leaves_sqlite_uninitialized() {
        let tmp = tempdir().unwrap();
        let paths = AppPaths::with_roots(tmp.path().join("profile"), tmp.path().join("legacy"));
        fs::create_dir_all(paths.data_root.join(".folderpainter-writer.lock")).unwrap();
        let result = NativeBridge::open_with_paths(paths.clone());
        assert!(result.is_err());
        assert!(!paths.db_path().exists());
    }

    fn selected_roots(root: &Path) -> Vec<PathBuf> {
        let two = root.with_file_name("Separate \u{82b1}");
        std::fs::create_dir(&two).unwrap();
        vec![root.to_path_buf(), two]
    }

    #[test]
    fn multiple_targets_are_one_operation_and_history_survives_reopen() {
        let (_tmp, bridge, first) = isolated();
        let mut roots = selected_roots(&first);
        let second = roots[1].clone();
        let nested = first.join("Nested");
        fs::create_dir(&nested).unwrap();
        roots.extend([nested.clone(), first.clone()]);
        let outside = first.with_file_name("Unselected");
        fs::create_dir(&outside).unwrap();
        let ini = desktop_ini::encode_utf16le_bom("[ViewState]\r\nMode=1\r\n");
        fs::write(nested.join("desktop.ini"), &ini).unwrap();

        let (eligible, skipped, fingerprint) =
            NativeBridge::scope_snapshot_many(&roots, true).unwrap();
        assert_eq!((eligible, skipped), (3, 0));
        let design = DesignOptions {
            hue: 125.,
            ..Default::default()
        };
        let result = bridge
            .for_targets(&roots, &fingerprint)
            .apply_design(&first, &design, true, true)
            .unwrap();
        assert_eq!((result.succeeded, result.failed), (3, 0));
        assert!(!outside.join("desktop.ini").exists());
        let journal = bridge.batch_results(&result.operation_id).unwrap();
        assert_eq!(journal.len(), 3);
        assert!(journal.iter().all(|item| item.status == "applied"));
        let paths = bridge.store().paths.clone();
        drop(bridge);

        let bridge = NativeBridge::open_with_paths(paths).unwrap();
        let before = bridge.history().unwrap();
        assert_eq!(before.undo_count, 1);
        let entry = before.last_undo.unwrap();
        assert_eq!(entry.id, result.operation_id);
        assert_eq!(entry.affected_count, 3);
        assert!(entry.folder_name.ends_with("(+2)"));
        for folder in [&first, &nested, &second] {
            assert!(folder.join(undo::PORTABLE_ICON_FILENAME).exists());
            let raw = bridge.current_design(folder).unwrap().design_json.unwrap();
            assert_eq!(NativeBridge::load_design(&raw).unwrap().hue, design.hue);
        }

        assert_eq!(bridge.undo(Some(&entry.id)).unwrap().status, "completed");
        assert_eq!(fs::read(nested.join("desktop.ini")).unwrap(), ini);
        for folder in [&first, &nested, &second] {
            assert!(!folder.join(undo::PORTABLE_ICON_FILENAME).exists());
            assert!(desktop_ini::read_icon_resource(folder).unwrap().is_none());
        }
        assert_eq!(bridge.redo().unwrap().status, "completed");
        let (_, _, review) = NativeBridge::scope_snapshot_many(&roots, true).unwrap();
        let restore = bridge
            .for_targets(&roots, &review)
            .restore(&first, true)
            .unwrap();
        assert_eq!(restore.succeeded, 3);
        assert_eq!(bridge.history().unwrap().undo_count, 2);
        assert_eq!(
            bridge.undo(Some(&restore.operation_id)).unwrap().status,
            "completed"
        );
        for folder in [&first, &nested, &second] {
            assert!(folder.join(undo::PORTABLE_ICON_FILENAME).exists());
        }
    }

    #[test]
    fn multiple_targets_require_same_root_order_and_reviewed_membership() {
        let (_tmp, bridge, first) = isolated();
        let roots = selected_roots(&first);
        let second = &roots[1];
        fs::create_dir(second.join("Old child")).unwrap();
        let (eligible, _, review) = NativeBridge::scope_snapshot_many(&roots, true).unwrap();
        assert_eq!(eligible, 3);
        let job = bridge.for_targets(&roots, &review);
        let color = &NativeBridge::presets()[0];

        assert!(
            job.apply_color(second, color, true, false)
                .unwrap_err()
                .contains("Review")
        );
        assert!(
            job.apply_color(&first, color, false, false)
                .unwrap_err()
                .contains("Review")
        );
        let reversed = [second.clone(), first.clone()];
        assert!(
            bridge
                .for_targets(&reversed, &review)
                .apply_color(second, color, true, false)
                .unwrap_err()
                .contains("Review")
        );

        fs::rename(second.join("Old child"), second.join("New child")).unwrap();
        let (next_count, _, next) = NativeBridge::scope_snapshot_many(&roots, true).unwrap();
        assert_eq!(next_count, eligible);
        assert_ne!(next, review);
        assert!(
            job.apply_color(&first, color, true, false)
                .unwrap_err()
                .contains("Review")
        );

        let cancelled = bridge.for_targets(&roots, &next);
        cancelled.clone().cancel();
        assert!(
            cancelled
                .restore(&first, true)
                .unwrap_err()
                .contains("Cancelled")
        );
        for folder in [&first, second, &second.join("New child")] {
            assert!(!folder.join("desktop.ini").exists());
        }
        assert!(NativeBridge::scope_snapshot_many(&[], false).is_err());
        assert!(!bridge.history().unwrap().can_undo);
    }

    #[test]
    fn older_multi_target_undo_refuses_to_overwrite_newer_single_edit() {
        let (_tmp, bridge, first) = isolated();
        let roots = selected_roots(&first);
        let second = &roots[1];
        let original = &NativeBridge::presets()[0];
        let (_, _, review) = NativeBridge::scope_snapshot_many(&roots, false).unwrap();
        let applied = bridge
            .for_targets(&roots, &review)
            .apply_color(&first, original, false, false)
            .unwrap();
        let newer = bridge
            .apply_color(second, &NativeBridge::presets()[2], false, false)
            .unwrap();
        let before_first = bridge.current_icon_preview(&first).unwrap().unwrap();
        let before_second = bridge.current_icon_preview(second).unwrap().unwrap();
        let clash = bridge.undo(Some(&applied.operation_id)).unwrap();
        assert_eq!(clash.status, "conflict");
        assert_eq!(clash.conflicts.len(), 1);
        // On Windows the temp directory may be spelled with an 8.3 alias.
        // Compare resolved destinations, not lexical Windows path keys.
        assert_eq!(
            folder_stamp(Path::new(&clash.conflicts[0].folder_path)).unwrap(),
            folder_stamp(second).unwrap(),
        );
        assert!(
            bridge.current_icon_preview(&first).unwrap().as_deref()
                == Some(before_first.as_slice()),
            "a conflicted undo must leave the other folder untouched"
        );
        assert!(
            bridge.current_icon_preview(second).unwrap().as_deref()
                == Some(before_second.as_slice()),
            "a conflicted undo must not overwrite the newer icon"
        );
        assert_eq!(
            bridge.undo(Some(&newer.operation_id)).unwrap().status,
            "completed"
        );
        assert_eq!(
            bridge.undo(Some(&applied.operation_id)).unwrap().status,
            "completed"
        );
        assert!(bridge.current_icon_preview(&first).unwrap().is_none());
        assert!(bridge.current_icon_preview(second).unwrap().is_none());
    }

    #[cfg(unix)]
    #[test]
    fn exact_scope_rejects_replacement_and_deduplicates_excluded_symlinks() {
        use std::os::unix::fs::symlink;
        let (_tmp, bridge, first) = isolated();
        let child = first.join("Child");
        let extra = first.with_file_name("Out of scope");
        fs::create_dir(&child).unwrap();
        fs::create_dir(&extra).unwrap();
        symlink(&extra, child.join("Link")).unwrap();
        let roots = [first.clone(), child.clone(), first.clone()];
        let (eligible, skipped, before) = NativeBridge::scope_snapshot_many(&roots, true).unwrap();
        assert_eq!((eligible, skipped), (2, 1));
        let skipped_job = bridge
            .for_targets(&roots, &before)
            .apply_color(&first, &NativeBridge::presets()[4], true, false)
            .unwrap();
        assert_eq!(skipped_job.skipped, 1);
        assert!(!extra.join("desktop.ini").exists());
        assert_eq!(bridge.undo(None).unwrap().status, "completed");

        fs::rename(&child, extra.join("Old child")).unwrap();
        fs::create_dir(&child).unwrap();
        symlink(&extra, child.join("Link")).unwrap();
        let (eligible, skipped, after) = NativeBridge::scope_snapshot_many(&roots, true).unwrap();
        assert_eq!((eligible, skipped), (2, 1));
        assert_ne!(before, after);
        assert!(
            bridge
                .for_targets(&roots, &before)
                .apply_color(&first, &NativeBridge::presets()[4], true, false)
                .unwrap_err()
                .contains("Review")
        );
        assert!(!child.join("desktop.ini").exists());
    }

    #[test]
    fn preflight_names_unwritable_target_without_touching_another() {
        let (_tmp, bridge, first) = isolated();
        let roots = selected_roots(&first);
        let denied = &roots[1];
        // A directory where Windows expects the ini file fails the snapshot
        // before either of the selected folders is changed.
        fs::create_dir(denied.join("desktop.ini")).unwrap();
        let (_, _, review) = NativeBridge::scope_snapshot_many(&roots, false).unwrap();
        let err = bridge
            .for_targets(&roots, &review)
            .apply_color(&first, &NativeBridge::presets()[0], false, true)
            .unwrap_err();
        assert!(err.contains(denied.file_name().unwrap().to_str().unwrap()));
        assert!(!first.join("desktop.ini").exists());
        assert!(!first.join(undo::PORTABLE_ICON_FILENAME).exists());
        assert!(!bridge.history().unwrap().can_undo);
        assert!(bridge.history().unwrap().interrupted_operations.is_empty());
    }

    #[test]
    fn saved_colors_and_imported_ico_use_durable_library_and_favorites() {
        let (tmp, bridge, folder) = isolated();
        bridge.save_color(&NativeBridge::presets()[1]).unwrap();
        let ico = color_icons::build_preset_ico_bytes(201., 0.9, 0.46).unwrap();
        let path = tmp.path().join("User.ico");
        fs::write(&path, &ico).unwrap();
        let imported = bridge.import_file(&path).unwrap();
        assert!(imported.preserved_original_ico);
        assert_eq!(bridge.import_file(&path).unwrap().id, imported.id);
        fs::remove_file(&path).unwrap();
        assert_eq!(fs::read(&imported.file_path).unwrap(), ico);
        assert_eq!(bridge.library(&LibraryQuery::default()).unwrap().len(), 2);
        bridge.set_favorite(&imported.id, true).unwrap();
        let favorites = bridge
            .library(&LibraryQuery {
                favorites_only: true,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(favorites[0].id, imported.id);
        assert_eq!(
            bridge
                .apply_library(&folder, &imported.id, false, false)
                .unwrap()
                .succeeded,
            1
        );
        fs::write(&imported.file_path, b"not an icon").unwrap();
        assert!(
            bridge
                .apply_library(&folder, &imported.id, false, false)
                .is_err()
        );
    }

    #[test]
    fn reviewed_library_update_preserves_previous_asset_and_rejects_stale_editors() {
        let t = tempfile::tempdir().unwrap();
        let b = NativeBridge::open_with_paths(AppPaths::with_roots(
            t.path().join("data"),
            t.path().join("legacy"),
        ))
        .unwrap();
        let mut options = DesignOptions::default();
        let saved = b.save_design(&options).unwrap();
        let mut legacy = saved.clone();
        let mut legacy_doc: Value =
            serde_json::from_str(saved.design_json.as_deref().unwrap()).unwrap();
        legacy_doc
            .as_object_mut()
            .unwrap()
            .remove("nativeDesignerVersion");
        legacy.design_json = Some(legacy_doc.to_string());
        assert!(NativeBridge::saved_design_revision(&legacy).is_none());
        let (_, rev) = b.open_saved_design(&saved.id).unwrap();
        let rev = rev.unwrap();
        let bytes = std::fs::read(&saved.file_path).unwrap();
        options.hue = 199.25;
        let updated = b.update_reviewed_design(&rev, &options, "").unwrap();
        assert_eq!(saved.id, updated.id);
        assert_ne!(saved.asset_id, updated.asset_id);
        assert_eq!(std::fs::read(&saved.file_path).unwrap(), bytes);
        options.hue = 23.75;
        assert!(
            b.update_reviewed_design(&rev, &options, "")
                .unwrap_err()
                .contains("changed")
        );
        assert_eq!(b.library_icon(&saved.id).unwrap().sha256, updated.sha256);
    }

    #[test]
    fn design_keeps_its_label_and_exact_preview_when_original_image_moves() {
        let (tmp, bridge, folder) = isolated();
        let image_path = tmp.path().join("sticker.png");
        let sticker = image::RgbaImage::from_pixel(40, 40, image::Rgba([255, 64, 22, 255]));
        sticker.save(&image_path).unwrap();
        let options = NativeBridge::prepare_design(&DesignOptions {
            sticker_path: Some(path_text(&image_path).unwrap().to_owned()),
            sticker_scale: 0.4,
            sticker_opacity: 0.85,
            sticker_offset_x: -3.,
            text_overlay_data_url: Some(color_icons::encode_png_data_url(&sticker).unwrap()),
            ..Default::default()
        })
        .unwrap();
        fs::remove_file(&image_path).unwrap();
        assert!(options.sticker_path.is_none());
        let expected = NativeBridge::preview_design(&options).unwrap();
        let icon = bridge.save_design_with_badge(&options, "v1").unwrap();
        let raw = icon.design_json.as_deref().unwrap();
        assert_eq!(NativeBridge::badge_text(raw).as_deref(), Some("v1"));
        let reloaded = NativeBridge::load_design(raw).unwrap();
        assert_eq!(NativeBridge::preview_design(&reloaded).unwrap(), expected);
        assert_eq!(
            bridge
                .apply_library(&folder, &icon.id, false, false)
                .unwrap()
                .succeeded,
            1
        );
        let design = bridge.current_design(&folder).unwrap();
        assert_eq!(design.source_icon_id.as_deref(), Some(icon.id.as_str()));
        assert_eq!(
            NativeBridge::decode_preview(&design.preview_data_url).unwrap(),
            expected
        );
        assert_eq!(
            bridge
                .apply_design_with_badge(&folder, &options, "v1", false, false)
                .unwrap()
                .succeeded,
            1
        );
        let doc = bridge.current_design(&folder).unwrap().design_json.unwrap();
        assert_eq!(NativeBridge::badge_text(&doc).as_deref(), Some("v1"));
    }

    fn synthetic_badge_design(color: Option<&str>, ink: image::Rgba<u8>) -> DesignOptions {
        let mut raster = image::RgbaImage::new(256, 256);
        raster.put_pixel(116, 154, ink);
        raster.put_pixel(125, 171, image::Rgba([0, 0, 0, 96])); // Existing shadow.
        raster.put_pixel(138, 156, image::Rgba([253, 198, 54, 255])); // Other embedded ink.
        DesignOptions {
            show_base: false,
            show_cover: false,
            show_sticker: false,
            text_color_hex: color.map(str::to_owned),
            text_overlay_data_url: Some(color_icons::encode_png_data_url(&raster).unwrap()),
            ..Default::default()
        }
    }

    #[test]
    fn native_text_fill_round_trips_through_preview_save_reopen_update_apply_and_undo() {
        let (_tmp, bridge, folder) = isolated();
        let blue = image::Rgba([0x12, 0xA4, 0xEF, 255]);
        let design = synthetic_badge_design(Some("  #12a4ef  "), blue);
        assert_eq!(
            NativeBridge::prepare_design(&design)
                .unwrap()
                .text_color_hex
                .as_deref(),
            Some("#12A4EF")
        );
        let preview = NativeBridge::preview_design_canvas(&design).unwrap();
        assert_eq!(*preview.get_pixel(116, 154), blue);
        assert_eq!(*preview.get_pixel(125, 171), image::Rgba([0, 0, 0, 96]));
        assert_eq!(
            *preview.get_pixel(138, 156),
            image::Rgba([253, 198, 54, 255])
        );

        let saved = bridge.save_design_with_badge(&design, "Roadmap").unwrap();
        let (raw, revision) = bridge.open_saved_design(&saved.id).unwrap();
        let document: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(document["version"], 1);
        assert_eq!(document["nativeBadgeVersion"], 2);
        assert_eq!(document["badgeColor"], "#12A4EF");
        assert_eq!(NativeBridge::badge_text(&raw).as_deref(), Some("Roadmap"));
        let restored = NativeBridge::load_design(&raw).unwrap();
        assert_eq!(restored.text_overlay_data_url, design.text_overlay_data_url);
        assert_eq!(restored.text_color_hex.as_deref(), Some("#12A4EF"));
        assert_eq!(
            NativeBridge::preview_design_canvas(&restored).unwrap(),
            preview
        );
        let original = fs::read(&saved.file_path).unwrap();
        assert_eq!(
            icon_convert::decode_image_bytes_sniffed(&original).unwrap(),
            preview
        );

        let applied = bridge
            .apply_design_with_badge(&folder, &restored, "Roadmap", false, true)
            .unwrap();
        assert_eq!(applied.status, "completed");
        let current = bridge.current_design(&folder).unwrap().design_json.unwrap();
        assert_eq!(
            NativeBridge::load_design(&current)
                .unwrap()
                .text_color_hex
                .as_deref(),
            Some("#12A4EF")
        );
        let folder_ico = folder.join(undo::PORTABLE_ICON_FILENAME);
        assert_eq!(fs::read(&folder_ico).unwrap(), original);

        let green = image::Rgba([20, 180, 120, 255]);
        let recolored = synthetic_badge_design(Some("14b478"), green);
        let changes = bridge
            .update_reviewed_design(&revision.unwrap(), &recolored, "Roadmap")
            .unwrap();
        assert_eq!(changes.id, saved.id);
        let reloaded = NativeBridge::load_design(changes.design_json.as_deref().unwrap()).unwrap();
        assert_eq!(reloaded.text_color_hex.as_deref(), Some("#14B478"));
        assert_eq!(
            *NativeBridge::preview_design_canvas(&reloaded)
                .unwrap()
                .get_pixel(116, 154),
            green
        );
        assert_eq!(fs::read(&folder_ico).unwrap(), original);
        assert_eq!(
            bridge.undo(Some(&applied.operation_id)).unwrap().status,
            "completed"
        );
        assert!(!folder_ico.exists());
    }

    #[test]
    fn text_fill_keeps_old_white_badges_editable_and_frozen_rasters_unchanged() {
        let white = image::Rgba([255, 255, 255, 255]);
        let existing = synthetic_badge_design(None, white);
        let old_native = design_document(&existing, "Existing white").unwrap();
        let parsed: Value = serde_json::from_str(&old_native).unwrap();
        assert_eq!(parsed["nativeBadgeVersion"], 1);
        assert!(parsed.get("badgeColor").is_none());
        assert_eq!(
            NativeBridge::badge_text(&old_native).as_deref(),
            Some("Existing white")
        );
        assert_eq!(
            NativeBridge::load_design(&old_native)
                .unwrap()
                .text_color_hex,
            None
        );
        let selected_white =
            design_document(&synthetic_badge_design(Some("#ffffff"), white), "White").unwrap();
        let selected_white: Value = serde_json::from_str(&selected_white).unwrap();
        assert_eq!(selected_white["nativeBadgeVersion"], 1);
        assert_eq!(selected_white["badgeColor"], "#FFFFFF");

        // Legacy docs carry a historical style field. It is not an
        // instruction to recolor an exact recovered PNG without editable text.
        let baked = synthetic_badge_design(None, image::Rgba([150, 21, 42, 255]));
        let mut frozen: Value =
            serde_json::from_str(&design_document(&baked, "").unwrap()).unwrap();
        frozen["badgeColor"] = json!("#FFF000");
        let recovered = NativeBridge::load_design(&frozen.to_string()).unwrap();
        assert!(recovered.text_color_hex.is_none());
        assert_eq!(recovered.text_overlay_data_url, baked.text_overlay_data_url);
        assert_eq!(
            NativeBridge::preview_design_canvas(&recovered).unwrap(),
            NativeBridge::preview_design_canvas(&baked).unwrap()
        );
        frozen["badgeText"] = json!("Styled WebView badge");
        frozen
            .as_object_mut()
            .unwrap()
            .remove("nativeDesignerVersion");
        assert!(
            NativeBridge::load_design(&frozen.to_string())
                .unwrap_err()
                .contains("original editor")
        );
    }

    #[test]
    fn invalid_or_missing_colored_text_fill_never_falls_back_to_white() {
        for bad in ["#abc", "#ff000080", "white", "rgb(1, 2, 3)", "#ababag"] {
            assert!(NativeBridge::normalize_text_color(bad).is_err());
            let options = synthetic_badge_design(Some(bad), image::Rgba([255, 0, 0, 255]));
            assert!(NativeBridge::prepare_design(&options).is_err());
        }
        let red = synthetic_badge_design(Some("#ff0000"), image::Rgba([255, 0, 0, 255]));
        let mut doc: Value =
            serde_json::from_str(&design_document(&red, "Red label").unwrap()).unwrap();
        doc.as_object_mut().unwrap().remove("badgeColor");
        assert!(
            NativeBridge::load_design(&doc.to_string())
                .unwrap_err()
                .contains("missing its fill")
        );
        doc["badgeColor"] = json!("#FF0000");
        doc["nativeBadgeVersion"] = json!(3);
        assert!(
            NativeBridge::load_design(&doc.to_string())
                .unwrap_err()
                .contains("newer native editor")
        );
    }

    fn png_pixels(data: &[u8]) -> image::RgbaImage {
        image::load_from_memory(data).unwrap().to_rgba8()
    }

    #[test]
    fn legacy_sticker_promotes_once_without_changing_pixels_and_can_be_deleted() {
        let image = image::RgbaImage::from_pixel(93, 59, image::Rgba([170, 44, 200, 255]));
        let url = color_icons::encode_png_data_url(&image).unwrap();
        let old = json!({
            "version": 1, "nativeDesignerVersion": 1, "hue": 170.0,
            "customStickerDataUrl": url,
            "selectedEmoji": "🧪",
            "stickerScale": 0.62,
            "stickerOffsetX": 13.5,
            "stickerOffsetY": -11.25,
            "stickerOpacity": 0.59,
            "stickerRotationDeg": -27.0,
            "stickerTintHex": "#ffffff",
            "showBase": false
        });
        let mut loaded = NativeBridge::load_design(&old.to_string()).unwrap();
        assert!(loaded.sticker_layers.is_none());
        let before = NativeBridge::preview_design_canvas(&loaded).unwrap();
        let sticker_layers = NativeBridge::editable_sticker_layers(&loaded).unwrap();
        assert_eq!(sticker_layers.len(), 1);
        assert_eq!(sticker_layers[0].selected_emoji.as_deref(), Some("🧪"));
        assert_eq!(sticker_layers[0].opacity, 0.59);
        assert_eq!(sticker_layers[0].rotation_deg, Some(-27.0));
        loaded.sticker_layers = Some(sticker_layers.clone());
        // A leftover untrusted path must neither be read nor override the
        // stack. The opaque icon and the legacy input document are unchanged.
        loaded.sticker_path = Some("unused-legacy-path.png".into());
        assert_eq!(
            NativeBridge::preview_design_canvas(&loaded).unwrap(),
            before
        );
        let saved = design_document(&loaded, "").unwrap();
        let doc: Value = serde_json::from_str(&saved).unwrap();
        assert_eq!(doc["version"], 2);
        assert!(
            !doc.as_object()
                .unwrap()
                .contains_key("customStickerDataUrl")
        );
        let reopened = NativeBridge::load_design(&saved).unwrap();
        assert_eq!(reopened.sticker_layers, Some(sticker_layers));

        loaded.sticker_layers = Some(vec![]);
        let erased = design_document(&loaded, "").unwrap();
        let reopened = NativeBridge::load_design(&erased).unwrap();
        assert_eq!(reopened.sticker_layers, Some(vec![]));
        let empty = NativeBridge::preview_design_canvas(&reopened).unwrap();
        assert!(empty.pixels().all(|p| p[3] == 0));

        let mut old_no_opacity = old;
        old_no_opacity
            .as_object_mut()
            .unwrap()
            .remove("stickerOpacity");
        let migrated = NativeBridge::load_design(&old_no_opacity.to_string()).unwrap();
        assert_eq!(
            NativeBridge::editable_sticker_layers(&migrated).unwrap()[0].opacity,
            1.0
        );
    }

    #[test]
    fn stack_requires_native_v2_and_never_accepts_paths_or_unreadable_hidden_layers() {
        let image = image::RgbaImage::from_pixel(16, 16, image::Rgba([1, 2, 3, 255]));
        let data_url = color_icons::encode_png_data_url(&image).unwrap();
        let mut doc = json!({
            "version": 1, "nativeDesignerVersion": 1, "hue": 44.0,
            "stickerLayers": [{"name":"Sticker","dataUrl":data_url}]
        });
        assert!(
            NativeBridge::load_design(&doc.to_string())
                .unwrap_err()
                .contains("Unsupported")
        );
        doc["version"] = 2.into();
        doc["nativeDesignerVersion"] = 2.into();
        assert!(NativeBridge::load_design(&doc.to_string()).is_ok());
        doc["stickerLayers"][0]["path"] = json!("should-not-read.png");
        assert!(NativeBridge::load_design(&doc.to_string()).is_err());
        let (_temp, bridge, target) = isolated();
        let options = DesignOptions {
            sticker_layers: Some(vec![StickerLayer {
                data_url: "data:image/png;base64,AAAA".into(),
                ..Default::default()
            }]),
            show_sticker: false,
            ..Default::default()
        };
        assert!(
            bridge
                .save_design(&options)
                .unwrap_err()
                .contains("readable PNG")
        );
        assert!(
            bridge
                .apply_design(&target, &options, false, true)
                .unwrap_err()
                .contains("readable PNG")
        );
        assert!(!target.join("desktop.ini").exists());
        assert!(!bridge.history().unwrap().can_undo);
    }

    #[test]
    fn sticker_stack_roundtrips_preview_library_apply_update_and_undo() {
        let (temp, bridge, folder) = isolated();
        let path = temp.path().join("First art.png");
        image::RgbaImage::from_pixel(70, 52, image::Rgba([220, 51, 49, 255]))
            .save(&path)
            .unwrap();
        let mut first = NativeBridge::sticker_layer_from_file(&path).unwrap();
        assert_eq!(first.name, "First art");
        fs::remove_file(path).unwrap();
        first.offset_x = -10.5;
        first.offset_y = 2.5;
        first.rotation_deg = Some(-37.0);
        first.opacity = 0.81;
        let second = NativeBridge::prepare_sticker_layer(&StickerLayer {
            name: "Test emoji".into(),
            data_url: color_icons::encode_png_data_url(&image::RgbaImage::from_pixel(
                56,
                76,
                image::Rgba([63, 69, 224, 255]),
            ))
            .unwrap(),
            selected_emoji: Some("🧪".into()),
            scale: 0.29,
            offset_x: 8.0,
            offset_y: 0.5,
            rotation_deg: Some(63.0),
            ..Default::default()
        })
        .unwrap();
        let mut design = DesignOptions {
            sticker_layers: Some(vec![first, second]),
            ..Default::default()
        };
        let before = NativeBridge::preview_design_canvas(&design).unwrap();
        let saved = bridge.save_design(&design).unwrap();
        let ico_bytes = fs::read(&saved.file_path).unwrap();
        assert_eq!(
            icon_convert::decode_image_bytes_sniffed(&ico_bytes).unwrap(),
            before
        );
        let applied = bridge.apply_design(&folder, &design, false, true).unwrap();
        assert_eq!(applied.succeeded, 1);
        assert_eq!(
            fs::read(folder.join(undo::PORTABLE_ICON_FILENAME)).unwrap(),
            ico_bytes
        );
        let paths = bridge.store().paths.clone();
        drop(bridge);

        let bridge = NativeBridge::open_with_paths(paths).unwrap();
        let applied_state = bridge.current_design(&folder).unwrap();
        let reloaded =
            NativeBridge::load_design(applied_state.design_json.as_deref().unwrap()).unwrap();
        assert_eq!(reloaded.sticker_layers, design.sticker_layers);
        assert_eq!(
            NativeBridge::preview_design_canvas(&reloaded).unwrap(),
            before
        );

        let stack = design.sticker_layers.as_mut().unwrap();
        stack.swap(0, 1);
        stack[1].offset_x = -18.0;
        let after = NativeBridge::preview_design_canvas(&design).unwrap();
        assert_ne!(after, before);
        let updated = bridge.update_saved_design(&saved.id, &design, "").unwrap();
        assert_eq!(updated.id, saved.id);
        assert_eq!(fs::read(&saved.file_path).unwrap(), ico_bytes);
        assert_eq!(
            fs::read(folder.join(undo::PORTABLE_ICON_FILENAME)).unwrap(),
            ico_bytes
        );
        let result = bridge
            .apply_library(&folder, &updated.id, false, true)
            .unwrap();
        assert_eq!(
            png_pixels(&bridge.current_icon_preview(&folder).unwrap().unwrap()),
            after
        );
        assert_eq!(
            bridge.undo(Some(&result.operation_id)).unwrap().status,
            "completed"
        );
        assert_eq!(
            png_pixels(&bridge.current_icon_preview(&folder).unwrap().unwrap()),
            before
        );
    }

    #[test]
    fn native_layers_reopen_with_exact_preview_save_apply_and_undo_pixels() {
        let (temp, bridge, folder) = isolated();
        let cover_path = temp.path().join("wide cover.png");
        let cover = image::RgbaImage::from_fn(80, 40, |x, y| {
            image::Rgba([x as u8 * 3, y as u8 * 6, 170, 255])
        });
        cover.save(&cover_path).unwrap();
        let sticker = image::RgbaImage::from_pixel(40, 40, image::Rgba([240, 150, 22, 245]));
        let text = image::RgbaImage::from_fn(256, 256, |x, y| {
            if (140..157).contains(&x) && (125..155).contains(&y) {
                image::Rgba([245, 249, 255, 255])
            } else {
                image::Rgba([0, 0, 0, 0])
            }
        });
        let design = NativeBridge::prepare_design(&DesignOptions {
            custom_cover_path: Some(path_text(&cover_path).unwrap().to_owned()),
            cover_fit_mode: Some("contain".into()),
            cover_scale: Some(1.25),
            cover_offset_x: Some(5.0),
            cover_rotation_deg: Some(35.5),
            sticker_data_url: Some(color_icons::encode_png_data_url(&sticker).unwrap()),
            selected_emoji: Some("🧪".into()),
            sticker_rotation_deg: Some(22.0),
            text_overlay_data_url: Some(color_icons::encode_png_data_url(&text).unwrap()),
            text_scale: Some(1.7),
            text_offset_x: Some(4.5),
            text_offset_y: Some(12.75),
            text_rotation_deg: Some(-47.0),
            ..Default::default()
        })
        .unwrap();
        fs::remove_file(cover_path).unwrap();

        let before = NativeBridge::preview_design_canvas(&design).unwrap();
        assert_eq!(
            png_pixels(&NativeBridge::preview_design(&design).unwrap()),
            before
        );
        let saved = bridge.save_design_with_badge(&design, "Roadmap").unwrap();
        bridge.set_favorite(&saved.id, true).unwrap();
        let saved_ico = fs::read(&saved.file_path).unwrap();
        assert_eq!(
            icon_convert::decode_image_bytes_sniffed(&saved_ico).unwrap(),
            before
        );
        let applied = bridge
            .apply_library(&folder, &saved.id, false, true)
            .unwrap();
        assert_eq!(applied.status, "completed");
        assert_eq!(
            fs::read(folder.join(undo::PORTABLE_ICON_FILENAME)).unwrap(),
            saved_ico
        );
        let paths = bridge.store().paths.clone();
        drop(bridge);

        let bridge = NativeBridge::open_with_paths(paths).unwrap();
        let reopened = bridge.current_design(&folder).unwrap();
        let document = reopened.design_json.as_deref().unwrap();
        let mut reloaded = NativeBridge::load_design(document).unwrap();
        assert_eq!(
            NativeBridge::badge_text(document).as_deref(),
            Some("Roadmap")
        );
        assert_eq!(reloaded.selected_emoji.as_deref(), Some("🧪"));
        assert_eq!(reloaded.cover_rotation_deg, Some(35.5));
        assert_eq!(reloaded.sticker_rotation_deg, Some(22.0));
        assert_eq!(reloaded.text_offset_y, Some(12.75));
        assert_eq!(reloaded.text_rotation_deg, Some(-47.0));
        assert_eq!(reloaded.text_overlay_data_url, design.text_overlay_data_url);
        assert_eq!(
            NativeBridge::preview_design_canvas(&reloaded).unwrap(),
            before
        );

        reloaded.text_rotation_deg = Some(75.0);
        reloaded.text_scale = Some(2.2);
        let after = NativeBridge::preview_design_canvas(&reloaded).unwrap();
        assert_ne!(before, after);
        let updated = bridge
            .update_saved_design(&saved.id, &reloaded, "Roadmap")
            .unwrap();
        assert_eq!(updated.id, saved.id);
        assert!(updated.is_favorite);
        assert_ne!(updated.file_path, saved.file_path);
        assert_eq!(fs::read(&saved.file_path).unwrap(), saved_ico);
        assert_eq!(
            fs::read(folder.join(undo::PORTABLE_ICON_FILENAME)).unwrap(),
            saved_ico
        );
        let current = bridge.current_design(&folder).unwrap().design_json.unwrap();
        assert_eq!(
            NativeBridge::load_design(&current)
                .unwrap()
                .text_rotation_deg,
            Some(-47.0)
        );

        let applied = bridge
            .apply_library(&folder, &updated.id, false, true)
            .unwrap();
        assert_eq!(
            png_pixels(&bridge.current_icon_preview(&folder).unwrap().unwrap()),
            after
        );
        assert_eq!(
            bridge.undo(Some(&applied.operation_id)).unwrap().status,
            "completed"
        );
        assert_eq!(
            png_pixels(&bridge.current_icon_preview(&folder).unwrap().unwrap()),
            before
        );
        let restored = bridge.current_design(&folder).unwrap().design_json.unwrap();
        assert_eq!(
            NativeBridge::load_design(&restored)
                .unwrap()
                .text_rotation_deg,
            Some(-47.0)
        );
        assert_eq!(bridge.redo().unwrap().status, "completed");
        assert_eq!(
            png_pixels(&bridge.current_icon_preview(&folder).unwrap().unwrap()),
            after
        );
    }

    #[test]
    fn legacy_transform_defaults_remain_neutral_without_inventing_legacy_text_art() {
        let image = image::RgbaImage::from_pixel(20, 30, image::Rgba([170, 44, 200, 255]));
        let url = color_icons::encode_png_data_url(&image).unwrap();
        let mut doc = json!({
            "version": 1, "hue": 170.0,
            "coverDataUrl": url,
            "coverScale": 1.4, "coverOffsetX": 17.0, "coverOffsetY": -12.0,
            "selectedEmoji": null
        });
        let legacy = NativeBridge::load_design(&doc.to_string()).unwrap();
        assert_eq!(legacy.cover_scale, Some(1.4));
        assert_eq!(legacy.cover_offset_x, Some(17.0));
        assert_eq!(legacy.cover_offset_y, Some(-12.0));
        assert_eq!(legacy.cover_rotation_deg, None);
        assert_eq!(legacy.text_scale, None);
        assert_eq!(legacy.text_rotation_deg, None);
        doc["badgeText"] = json!("Legacy Type");
        doc["badgeFont"] = json!("A user-selected system font");
        doc["badgeItalic"] = json!(true);
        assert!(
            NativeBridge::load_design(&doc.to_string())
                .unwrap_err()
                .contains("original editor")
        );

        let native_emoji_without_raster = json!({
            "version": 1, "nativeDesignerVersion": 1, "hue": 170.0,
            "selectedEmoji": "🧪"
        });
        assert!(
            NativeBridge::load_design(&native_emoji_without_raster.to_string())
                .unwrap_err()
                .contains("Render the emoji")
        );
    }

    #[test]
    fn invalid_transforms_do_not_create_an_icon_or_an_undo_entry() {
        let (_tmp, bridge, folder) = isolated();
        let design = DesignOptions {
            text_scale: Some(0.0),
            ..Default::default()
        };
        assert!(bridge.apply_design(&folder, &design, false, true).is_err());
        assert!(bridge.save_design(&design).is_err());
        assert!(!folder.join("desktop.ini").exists());
        assert!(!folder.join(undo::PORTABLE_ICON_FILENAME).exists());
        assert!(!bridge.history().unwrap().can_undo);
        assert!(bridge.library(&LibraryQuery::default()).unwrap().is_empty());
    }

    #[test]
    fn legacy_brush_color_is_not_a_raster_tint_but_native_tint_roundtrips() {
        let legacy = json!({
            "version": 1, "hue": 240.0, "stickerTintHex": "#FFFFFF",
            "customStickerDataUrl": color_icons::get_default_folder_preview().unwrap()
        });
        let mut design = NativeBridge::load_design(&legacy.to_string()).unwrap();
        assert!(design.sticker_tint_hex.is_none());
        design.sticker_tint_hex = Some("#FF5533".to_owned());
        let saved = design_document(&design, "").unwrap();
        let loaded = NativeBridge::load_design(&saved).unwrap();
        assert_eq!(loaded.sticker_tint_hex, design.sticker_tint_hex);
    }

    #[test]
    fn stored_design_never_dereferences_paths_or_fetches_urls() {
        let mut doc = json!({"version":1,"hue":44.0,"customCoverPath":"not-allowed.png"});
        assert!(NativeBridge::load_design(&doc.to_string()).is_err());
        assert!(inline_snapshot(&doc.to_string()).is_err());
        doc["coverDataUrl"] = json!("https://example.invalid/photo.png");
        assert!(NativeBridge::load_design(&doc.to_string()).is_err());
        doc["coverDataUrl"] = json!(color_icons::get_default_folder_preview().unwrap());
        let design = NativeBridge::load_design(&doc.to_string()).unwrap();
        assert!(design.custom_cover_path.is_none());
        assert!(
            !inline_snapshot(&doc.to_string())
                .unwrap()
                .contains("not-allowed")
        );
        doc["badgeText"] = json!("Legacy layout");
        assert!(NativeBridge::load_design(&doc.to_string()).is_err());
    }

    #[test]
    fn offline_lock_still_allows_local_pack_with_provenance() {
        let (_tmp, bridge, _folder) = isolated();
        assert!(bridge.settings().unwrap().disable_all_online_providers);
        let dir = bridge.store().paths.offline_packs_dir().join("offline");
        fs::create_dir(&dir).unwrap();
        let path = dir.join("art.ico");
        fs::write(
            &path,
            color_icons::build_preset_ico_bytes(168., 0.5, 0.5).unwrap(),
        )
        .unwrap();
        let mut manifest = json!({
            "collection_id":"saved", "title":"Offline pack", "folder_path":dir, "downloaded_at":0, "icon_count":1,
            "source_name":"Original artwork", "license_note":"MIT", "icons":[
                {"id":"art","name":"Art","file_name":"art.ico","file_path":path}
            ]
        });
        fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
        let saved = bridge.save_offline_icon("saved", "art").unwrap();
        assert!(saved.attribution.unwrap().contains("MIT"));
        assert!(bridge.settings().unwrap().disable_all_online_providers);
        manifest["icons"][0]["file_name"] = json!("../art.ico");
        fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
        assert!(bridge.save_offline_icon("saved", "art").is_err());
    }

    #[test]
    fn bulk_import_cancel_before_worker_start_keeps_library_unchanged() {
        let (tmp, bridge, _) = isolated();
        let source = tmp.path().join("incoming");
        fs::create_dir(&source).unwrap();
        let icon = source.join("work.png");
        image::RgbaImage::from_pixel(32, 32, image::Rgba([40, 80, 120, 255]))
            .save(&icon)
            .unwrap();
        let options = BulkImportOptions {
            paths: vec![path_text(&source).unwrap().to_owned()],
            preserve_folder_collections: true,
            ..Default::default()
        };
        let initial_collections = bridge.collections().unwrap().len();

        // Model an immediate UI click before the background worker is polled.
        let job = bridge.for_library_job();
        job.clone().cancel();
        let report = job.import_files(&options).unwrap();
        assert!(
            report.cancelled,
            "worker ignored early cancellation: {report:?}"
        );
        assert_eq!(report.total_discovered, 0);
        assert_eq!(report.imported_count, 0);
        assert!(report.created_collections.is_empty());
        assert!(bridge.library(&LibraryQuery::default()).unwrap().is_empty());
        assert_eq!(bridge.collections().unwrap().len(), initial_collections);

        // A previously cancelled job must not poison a fresh request.
        let next = bridge.for_library_job().import_files(&options).unwrap();
        assert!(!next.cancelled);
        assert_eq!(next.imported_count, 1);
    }

    #[test]
    fn builtin_install_cancel_before_worker_start_keeps_packs_unchanged() {
        let (_tmp, bridge, _) = isolated();
        let pack_id = "developer-essentials";
        let initial_collections = bridge.collections().unwrap().len();

        let job = bridge.for_library_job();
        job.clone().cancel();
        let report = job.install_builtin(pack_id).unwrap();
        assert_eq!(report.status, "cancelled");
        assert_eq!(report.imported_count, 0);
        assert!(bridge.installed_packs().unwrap().is_empty());
        assert!(bridge.library(&LibraryQuery::default()).unwrap().is_empty());
        assert_eq!(bridge.collections().unwrap().len(), initial_collections);

        let next = bridge.for_library_job().install_builtin(pack_id).unwrap();
        assert_eq!(next.status, "installed");
        assert!(next.imported_count > 0);
    }

    #[test]
    fn installing_a_builtin_twice_does_not_duplicate_the_collection() {
        let (_tmp, bridge, _folder) = isolated();
        let packs = bridge.builtin_packs().unwrap();
        let pack = &packs[0];
        assert_eq!(
            bridge.install_builtin(&pack.id).unwrap().status,
            "installed"
        );
        assert_eq!(bridge.install_builtin(&pack.id).unwrap().status, "skipped");
        assert_eq!(
            bridge.library(&LibraryQuery::default()).unwrap().len(),
            pack.icon_count
        );
        assert!(!bridge.collections().unwrap().is_empty());
    }
}
