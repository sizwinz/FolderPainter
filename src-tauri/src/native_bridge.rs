//! Blocking Rust API shared by native UI workers. No Tauri state, registry
//! registration, remote catalog fetches, or untracked folder modifications.
//! Clone a single bridge for all workers; never block the GPUI event thread.

use crate::commands::{
    color_icons, folder_icon, icon_convert, icon_designer, icon_import, icon_library, packs, undo,
};
use crate::shell::attributes;
use crate::storage::{
    db::{StorageStore, canonical_folder_key},
    design::{compute_file_sha256, preserve_design_document_assets},
    library::{SaveIconInput, atomic_write_durable_ico, sha256_hex},
    paths::AppPaths,
};
use image::ImageEncoder;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::{cell::Cell, collections::HashSet, sync::atomic::Ordering};

pub use crate::commands::{
    builtin_packs::BuiltinPackSummary,
    color_icons::PresetColor,
    folder_icon::FolderDesignInfo,
    icon_designer::DesignOptions,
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
    reviewed_scope: Option<String>,
}

struct ApplyIcon {
    path: String,
    document: Option<String>,
    library_id: Option<String>,
}

impl NativeBridge {
    /// Preview data and its history must stay separate from the installed
    /// build. Portable launches still keep all data next to the executable.
    pub fn open_preview() -> Result<Self, String> {
        Self::open_with_paths(preview_paths(AppPaths::default_local()?))
    }

    /// Compatibility entry point, not for a preview build or a test.
    pub fn open_default() -> Result<Self, String> {
        Self::open_with_paths(AppPaths::default_local()?)
    }

    pub fn open_with_paths(paths: AppPaths) -> Result<Self, String> {
        // Unlike StorageService::open_default, do not panic or silently
        // redirect history into a temporary directory on initialization error.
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
        })
    }

    fn store(&self) -> &StorageStore {
        &self.service.store
    }

    fn lock(&self) -> Result<MutexGuard<'_, ()>, String> {
        self.writing.try_lock().map_err(|err| match err {
            std::sync::TryLockError::WouldBlock => {
                "Another change is in progress. Wait for it to finish.".to_string()
            }
            std::sync::TryLockError::Poisoned(_) => {
                "Restart FolderPainter before making more changes.".to_string()
            }
        })
    }

    fn folder_write(&self) -> Result<MutexGuard<'_, ()>, String> {
        let guard = self.lock()?;
        if !self.store().list_interrupted_operations()?.is_empty() {
            return Err(
                "Check History for an interrupted operation before changing more folders.".into(),
            );
        }
        Ok(guard)
    }

    pub fn cancel(&self) {
        self.cancellation.cancel();
    }

    pub fn presets() -> Vec<PresetColor> {
        color_icons::list_preset_colors()
    }

    /// Generate a PNG for GPUI without touching storage or the target.
    pub fn preview(color: &PresetColor) -> Result<Vec<u8>, String> {
        validate_hsl(color.hue, color.saturation, color.lightness)?;
        let canvas = color_icons::tint_windows_folder(color.hue, color.saturation, color.lightness);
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
        Self::validate(folder)?;
        let tree = folder_icon::collect_directories_safe(folder, recursive)?;
        Ok((tree.dirs.len(), tree.skipped_reparse.len()))
    }

    /// Compare membership, not just a count, if the tree changes while the
    /// user is viewing a recursive confirmation.
    pub fn scope_snapshot(
        folder: &Path,
        recursive: bool,
    ) -> Result<(usize, usize, String), String> {
        Self::validate(folder)?;
        let tree = folder_icon::collect_directories_safe(folder, recursive)?;
        let digest = scope_digest(&tree, recursive)?;
        Ok((tree.dirs.len(), tree.skipped_reparse.len(), digest))
    }

    /// Create before dispatching a worker. The Cancel button targets this
    /// job, not another operation started on the same application's bridge.
    pub fn for_scope(&self, fingerprint: &str) -> Self {
        Self {
            cancellation: undo::OperationCancelState::default(),
            reviewed_scope: Some(fingerprint.to_owned()),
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
        Self::validate(folder)?;
        let icon = prepare()?;
        check_cancel()?;
        const CHANGED: &str = "The folder selection has changed. Review it again before applying.";
        let approved: Option<HashSet<PathBuf>> = match self.reviewed_scope.as_deref() {
            Some(expected) => {
                let tree = folder_icon::collect_directories_safe(folder, recursive)?;
                if scope_digest(&tree, recursive)? != expected {
                    return Err(CHANGED.into());
                }
                Some(tree.dirs.into_iter().collect())
            }
            None => None,
        };
        check_cancel()?;
        // The engine walks again when journaling. Refuse any newly added
        // folder before touching it, so the engine can roll back safely.
        let changed = Cell::new(false);
        let before = |dir: &Path| {
            if changed.get() || approved.as_ref().is_some_and(|paths| !paths.contains(dir)) {
                return Err(CHANGED.into());
            }
            Self::validate(dir)
        };
        let progress = |_: usize, total: usize, _: &Path| {
            changed.set(approved.as_ref().is_some_and(|paths| paths.len() != total));
        };
        match icon {
            Some(selected) => undo::execute_tracked_apply_with_design_and_store(
                self.store(),
                folder,
                &selected.path,
                recursive,
                portable,
                selected.document.as_deref(),
                selected.library_id.as_deref(),
                &cancel,
                before,
                progress,
            ),
            None => undo::execute_tracked_restore_with_store(
                self.store(),
                folder,
                recursive,
                &cancel,
                before,
                progress,
            ),
        }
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
        let cancel = self.cancellation.reset();
        icon_import::execute_bulk_import_with_store(self.store(), options, &cancel, |_| {})
    }

    pub fn import_file(&self, path: &Path) -> Result<LibraryIconView, String> {
        if !path.is_file() {
            return Err("Choose a single image or ICO file.".into());
        }
        let report = self.import_files(&BulkImportOptions {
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
        let cancel = self.cancellation.reset();
        packs::install_builtin_pack_with_store(self.store(), pack_id, "skip_if_same", &cancel)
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
        let source: Value =
            serde_json::from_str(raw).map_err(|e| format!("Unreadable design: {e}"))?;
        if !source.is_object() || source.get("version").is_some_and(|v| v != 1) {
            return Err(
                "Unsupported design version. The original icon has not been changed.".into(),
            );
        }
        if (source["badgeText"].as_str().is_some_and(|s| !s.is_empty())
            && source["nativeBadgeVersion"] != 1)
            || ["selectedVectorId", "selectedEmoji"]
                .iter()
                .any(|key| source[key].as_str().is_some_and(|s| !s.is_empty()))
        {
            return Err("Open this emoji, vector or text design in the original editor to preserve its layers.".into());
        }
        let mut normalized =
            serde_json::to_value(DesignOptions::default()).map_err(|e| e.to_string())?;
        for &(field, key) in DESIGN_FIELDS {
            if let Some(value) = source.get(key).or_else(|| source.get(field)) {
                normalized[field] = value.clone();
            }
        }
        // The legacy editor persisted its vector brush color even when a
        // custom raster sticker was selected. Applying that brush to a PNG
        // would turn its colored pixels into a white silhouette on reopen.
        if source["nativeDesignerVersion"] != 1 && source.get("stickerTintHex").is_some() {
            normalized["sticker_tint_hex"] = Value::Null;
        }
        // Built-in packs predate the v1 desktop document layout.
        if source["base"].is_object() {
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
        if doc["nativeBadgeVersion"] != 1 {
            return None;
        }
        doc["badgeText"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    }

    /// Capture manually selected layer images once; the editor should use
    /// these same embedded bytes for preview, save and apply.
    pub fn prepare_design(options: &DesignOptions) -> Result<DesignOptions, String> {
        prepare_design(options)
    }

    pub fn preview_design(options: &DesignOptions) -> Result<Vec<u8>, String> {
        let (_, preview) = icon_designer::render_designed_icon_bytes(&prepare_design(options)?)?;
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
        let options = prepare_design(options)?;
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
            let options = prepare_design(options)?;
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

fn scope_digest(tree: &folder_icon::CollectedTree, recursive: bool) -> Result<String, String> {
    let normalize = |paths: &[PathBuf]| -> Result<Vec<String>, String> {
        let mut keys = paths
            .iter()
            .map(|p| path_text(p).map(canonical_folder_key))
            .collect::<Result<Vec<_>, _>>()?;
        keys.sort_unstable();
        Ok(keys)
    };
    let keys = (
        recursive,
        normalize(&tree.dirs)?,
        normalize(&tree.skipped_reparse)?,
    );
    let bytes = serde_json::to_vec(&keys).map_err(|e| e.to_string())?;
    Ok(sha256_hex(&bytes))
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
    ("sticker_data_url", "customStickerDataUrl"),
    ("sticker_scale", "stickerScale"),
    ("sticker_offset_x", "stickerOffsetX"),
    ("sticker_offset_y", "stickerOffsetY"),
    ("sticker_opacity", "stickerOpacity"),
    ("sticker_tint_hex", "stickerTintHex"),
    ("text_overlay_data_url", "textOverlayDataUrl"),
    ("show_base", "showBase"),
    ("show_cover", "showCover"),
    ("show_sticker", "showSticker"),
    ("show_text", "showText"),
];

fn design_document(options: &DesignOptions, badge_text: &str) -> Result<String, String> {
    let source = serde_json::to_value(options).map_err(|e| e.to_string())?;
    let mut doc = json!({"version":1, "nativeDesignerVersion":1});
    if !badge_text.is_empty() {
        if options.show_text && options.text_overlay_data_url.is_none() {
            return Err("Finish rendering the label before saving this design.".into());
        }
        doc["badgeText"] = json!(badge_text);
        doc["nativeBadgeVersion"] = json!(1);
    }
    for &(field, key) in DESIGN_FIELDS {
        doc[key] = source[field].clone();
    }
    Ok(doc.to_string())
}

fn prepare_design(options: &DesignOptions) -> Result<DesignOptions, String> {
    validate_hsl(options.hue, options.saturation, options.lightness)?;
    let mut prepared = options.clone();
    for (path, data, cover) in [
        (
            prepared.custom_cover_path.take(),
            &mut prepared.custom_cover_data_url,
            true,
        ),
        (
            prepared.sticker_path.take(),
            &mut prepared.sticker_data_url,
            false,
        ),
        (None, &mut prepared.text_overlay_data_url, false),
    ] {
        let rgba = if let Some(selected) = path {
            let file = Path::new(&selected);
            if !file.is_absolute() || attributes::is_reparse_point_or_symlink(file) {
                return Err("Choose a local image file, not a shortcut or link.".into());
            }
            icon_convert::decode_image_path_sniffed(file, icon_convert::MAX_IMPORT_FILE_BYTES)?
        } else if let Some(url) = data {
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
            continue;
        };
        // The renderer scales a 'cover' to fill the flap before cropping.
        // Bound intermediate image dimensions even for extreme panoramas.
        if cover && options.cover_fit_mode.as_deref() != Some("contain") {
            let (w, h) = rgba.dimensions();
            if w.max(h) > 16 * w.min(h) {
                return Err(
                    "This cover is too wide or tall. Choose Contain or crop the image first."
                        .into(),
                );
            }
        }
        *data = Some(icon_convert::encode_rgba_preview_data_url(&rgba)?);
    }
    Ok(prepared)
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
