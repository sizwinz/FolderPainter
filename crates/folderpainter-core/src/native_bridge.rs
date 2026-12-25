//! Blocking Rust API shared by native UI workers. No Tauri state, registry
//! registration, remote catalog fetches, or untracked folder modifications.
//! Clone a single bridge for all workers; never block the GPUI event thread.

pub mod community_gallery;
pub mod gallery;
pub mod history_preview;
pub mod legacy_design;
pub mod library_edits;
pub mod local_packs;
pub mod png_export;
pub mod saved_workspace;
pub mod system_accent;

mod design;
mod scope;
#[cfg(test)]
mod tests;

use design::{
    DESIGN_FIELDS, design_document, inline_snapshot, invalid_text_color, is_single_sticker_field,
    native_badge_version, prepare_design, prepare_design_for_render, prepare_design_image,
    sticker_name,
};
use scope::{SCOPE_CHANGED, collect_scope};
#[cfg(feature = "bundled-catalog")]
pub mod catalog;

use crate::commands::{
    color_icons, folder_icon, icon_convert, icon_designer, icon_import, icon_library, packs, undo,
};
use crate::shell::attributes;
pub use crate::storage::library::{ContextMenuConfig, ContextMenuSectionConfig};
use crate::storage::{
    db::{StorageStore, canonical_folder_key},
    design::{compute_file_sha256, preserve_design_document_assets},
    library::{SaveIconInput, atomic_write_durable_ico, sha256_hex},
    paths::AppPaths,
    profile_writer::ProfileWriter,
};
use image::ImageEncoder;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard};

pub use crate::commands::{
    builtin_packs::BuiltinPackSummary,
    color_icons::PresetColor,
    folder_icon::FolderDesignInfo,
    icon_designer::{
        DesignOptions, GradientKind, GradientOptions, GradientStop, MAX_STICKER_LAYERS,
        StickerLayer,
    },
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

    #[cfg(feature = "personal-community-testing")]
    pub fn enable_personal_community(&mut self) {
        self.personal_community_lab = true;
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

    pub fn context_menu_config(&self) -> Result<ContextMenuConfig, String> {
        self.store().get_context_menu_config()
    }

    pub fn save_context_menu_config(
        &self,
        config: &ContextMenuConfig,
    ) -> Result<ContextMenuConfig, String> {
        let _guard = self.lock()?;
        self.store().save_context_menu_config(config)?;
        self.store().get_context_menu_config()
    }

    pub fn set_icon_pinned(&self, icon_id: &str, pinned: bool) -> Result<(), String> {
        let _guard = self.lock()?;
        self.store().set_icon_pinned(icon_id, pinned)
    }

    pub fn reorder_pinned_icons(&self, ordered_icon_ids: &[String]) -> Result<(), String> {
        let _guard = self.lock()?;
        self.store().reorder_pinned_icons(ordered_icon_ids)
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
