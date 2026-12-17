//! Explicit, offline .folderpack flows. Confirmation binds the immutable
//! archive and the current library state. A file that wasn't reviewed is
//! never installed, and a pack export never overwrites an existing file.
use super::{NativeBridge, path_text};
use crate::commands::{builtin_packs, packs};
use crate::shell::attributes::is_reparse_point_or_symlink;
use crate::storage::library::{LibraryIconView, LibraryQuery, sha256_hex};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, atomic::Ordering};

pub use crate::commands::packs::{
    InstalledPackSummary, InstalledPackUninstallReport, PackExportInspection, PackExportOptions,
    PackExportReport, PackInstallOptions, PackInstallReport, PackPreviewResult,
};

pub struct LocalPackReview {
    path: PathBuf,
    profile: PathBuf,
    bytes: Arc<[u8]>,
    digest: String,
    preview: PackPreviewResult,
    revision: String,
}

impl LocalPackReview {
    pub fn archive_path(&self) -> &Path {
        &self.path
    }
    pub fn preview(&self) -> &PackPreviewResult {
        &self.preview
    }
    pub fn sha256(&self) -> &str {
        &self.digest
    }
}

pub struct LocalPackExportReview {
    profile: PathBuf,
    collection: Option<String>,
    ids: Vec<String>,
    entire: bool,
    icons: Vec<ExportStamp>,
    inspection: PackExportInspection,
}

impl LocalPackExportReview {
    pub fn inspection(&self) -> &PackExportInspection {
        &self.inspection
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ExportStamp {
    id: String,
    name: String,
    file: PathBuf,
    bytes: u64,
    sha: String,
    provider: String,
    source: String,
    attribution: Option<String>,
    design: Option<String>,
}

impl From<LibraryIconView> for ExportStamp {
    fn from(icon: LibraryIconView) -> Self {
        Self {
            id: icon.id,
            name: icon.display_name,
            file: PathBuf::from(icon.file_path),
            bytes: icon.byte_size,
            sha: icon.sha256,
            provider: icon.provider_id,
            source: icon.source_type,
            attribution: icon.attribution,
            design: icon.design_json,
        }
    }
}

fn has_extension(path: &Path, permitted: &[&str]) -> bool {
    path.extension()
        .and_then(|v| v.to_str())
        .is_some_and(|extension| {
            permitted
                .iter()
                .any(|entry| extension.eq_ignore_ascii_case(entry))
        })
}

fn read_regular(path: &Path, max: u64) -> Result<Vec<u8>, String> {
    let metadata =
        fs::symlink_metadata(path).map_err(|e| format!("Could not open the selected file: {e}"))?;
    if !metadata.is_file() || is_reparse_point_or_symlink(path) {
        return Err("Choose a regular file, not a link or shortcut.".into());
    }
    if metadata.len() == 0 || metadata.len() > max {
        return Err(format!(
            "The selected file must be nonempty and no larger than {max} bytes."
        ));
    }
    let file = File::open(path).map_err(|e| format!("Could not read the selected file: {e}"))?;
    let length = file.metadata().map_err(|e| e.to_string())?.len();
    if length == 0 || length > max {
        return Err("The selected file changed. Choose it again.".into());
    }
    let mut bytes = Vec::with_capacity(length as usize);
    file.take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Could not finish reading the selected file: {e}"))?;
    if bytes.len() as u64 != length {
        return Err("The selected file changed. Choose it again.".into());
    }
    Ok(bytes)
}

fn revision(preview: &PackPreviewResult) -> Result<String, String> {
    let mut duplicates = preview
        .icons
        .iter()
        .map(|icon| (icon.pack_icon_id.as_str(), icon.is_duplicate_in_library))
        .collect::<Vec<_>>();
    duplicates.sort_unstable();
    serde_json::to_vec(&(
        preview.manifest.id.as_str(),
        preview.manifest.version.as_str(),
        &preview.conflict,
        duplicates,
    ))
    .map(|revision| sha256_hex(&revision))
    .map_err(|e| e.to_string())
}

fn supported_pack(pack: &InstalledPackSummary) -> bool {
    pack.source_url.is_none() && matches!(pack.source_kind.as_str(), "builtin_pack" | "file_import")
}

impl NativeBridge {
    pub fn preview_local_pack(&self, path: &Path) -> Result<LocalPackReview, String> {
        if !has_extension(path, &["folderpack", "zip"]) || !path.is_absolute() {
            return Err("Choose a local .folderpack or .zip file.".into());
        }
        let bytes = read_regular(path, packs::MAX_PACK_ARCHIVE_BYTES)?;
        let preview = packs::preview_pack_bytes_with_store(self.store(), &bytes)?;
        if builtin_packs::list_builtin_pack_ids()
            .iter()
            .any(|id| *id == preview.manifest.id)
        {
            return Err(
                "This archive uses a built-in pack ID. Install the original from Built-in packs."
                    .into(),
            );
        }
        if preview
            .conflict
            .as_ref()
            .is_some_and(|c| c.existing_source_kind != "file_import")
        {
            return Err("This archive cannot replace a pack from another source.".into());
        }
        Ok(LocalPackReview {
            profile: self.store().paths.data_root.clone(),
            path: path.to_owned(),
            digest: sha256_hex(&bytes),
            revision: revision(&preview)?,
            bytes: Arc::from(bytes),
            preview,
        })
    }

    /// Clone before launching the worker so an immediate Cancel isn't lost.
    pub fn for_pack_install(&self) -> Self {
        Self {
            reviewed_scope: None,
            cancellation: Default::default(),
            ..self.clone()
        }
    }

    pub fn install_local_pack_with_progress(
        &self,
        review: &LocalPackReview,
        options: &PackInstallOptions,
        on_progress: impl FnMut(usize, usize, &str),
    ) -> Result<PackInstallReport, String> {
        if self.store().paths.data_root != review.profile
            || (!options.archive_path.is_empty() && Path::new(&options.archive_path) != review.path)
        {
            return Err("Review the pack again for this library.".into());
        }
        if !matches!(
            options.conflict_strategy.as_str(),
            "skip_if_same" | "update"
        ) || !matches!(
            options.destination_mode.as_str(),
            "pack_collections" | "single_collection" | "all_only"
        ) {
            return Err("Choose a supported destination and update policy.".into());
        }
        let _guard = self.lock()?;
        if options.destination_mode == "single_collection" {
            let exists = self
                .store()
                .list_collections()?
                .iter()
                .any(|c| Some(&c.id) == options.target_collection_id.as_ref());
            if !exists {
                return Err("The selected collection no longer exists.".into());
            }
        } else if options.target_collection_id.is_some() {
            return Err("A collection destination was not reviewed.".into());
        }
        let fresh = packs::preview_pack_bytes_with_store(self.store(), &review.bytes)?;
        if revision(&fresh)? != review.revision {
            return Err("The installed pack or duplicate matches changed. Review the file again before installing.".into());
        }
        if fresh
            .conflict
            .as_ref()
            .is_some_and(|c| c.relation == "downgrade")
        {
            return Err(
                "The installed pack is newer. Keep it or remove it before installing this archive."
                    .into(),
            );
        }
        packs::install_pack_bytes_with_store(
            self.store(),
            &review.bytes,
            options,
            "file_import",
            None,
            false,
            self.cancellation.0.as_ref(),
            on_progress,
        )
    }

    pub fn install_local_pack(
        &self,
        review: &LocalPackReview,
        options: &PackInstallOptions,
    ) -> Result<PackInstallReport, String> {
        self.install_local_pack_with_progress(review, options, |_, _, _| {})
    }

    pub fn installed_packs(&self) -> Result<Vec<InstalledPackSummary>, String> {
        Ok(packs::list_installed_packs_with_store(self.store())?
            .into_iter()
            .filter(supported_pack)
            .collect())
    }

    fn managed_pack(&self, id: &str) -> Result<InstalledPackSummary, String> {
        self.installed_packs()?
            .into_iter()
            .find(|p| p.pack_id == id)
            .ok_or_else(|| "This local pack is no longer installed.".into())
    }

    pub fn set_local_pack_state(
        &self,
        id: &str,
        enabled: bool,
        hidden: bool,
    ) -> Result<(), String> {
        let _guard = self.lock()?;
        self.managed_pack(id)?;
        packs::set_pack_state_with_store(self.store(), id, enabled, hidden)
    }

    pub fn detach_local_pack_icon(&self, icon_id: &str) -> Result<(), String> {
        let _guard = self.lock()?;
        let icon = self.library_icon(icon_id)?;
        let id = icon
            .provider_id
            .strip_prefix("pack:")
            .filter(|_| icon.source_type == "pack")
            .ok_or("This icon isn't owned by an installed pack.")?;
        self.managed_pack(id)?;
        packs::detach_pack_icon_with_store(self.store(), icon_id)
    }

    pub fn uninstall_local_pack(
        &self,
        reviewed: &InstalledPackSummary,
        keep_customized: bool,
    ) -> Result<InstalledPackUninstallReport, String> {
        let _guard = self.lock()?;
        let current = self.managed_pack(&reviewed.pack_id)?;
        if current.version != reviewed.version
            || current.pack_sha256 != reviewed.pack_sha256
            || current.installed_icon_count != reviewed.installed_icon_count
            || current.user_customized_count != reviewed.user_customized_count
        {
            return Err(
                "The installed pack changed since review. Review its current details first.".into(),
            );
        }
        packs::uninstall_pack_with_store(self.store(), &reviewed.pack_id, keep_customized)
    }

    fn export_stamps(
        &self,
        collection: Option<&str>,
        ids: &[String],
        entire: bool,
    ) -> Result<Vec<ExportStamp>, String> {
        if usize::from(collection.is_some()) + usize::from(!ids.is_empty()) + usize::from(entire)
            != 1
        {
            return Err("Choose one collection, selected icons, or all of My Icons.".into());
        }
        let mut icons = if !ids.is_empty() {
            let mut unique = HashSet::new();
            ids.iter()
                .filter(|id| unique.insert(id.as_str()))
                .map(|id| self.library_icon(id))
                .collect::<Result<Vec<_>, _>>()?
        } else {
            self.library(&LibraryQuery {
                collection_id: collection.map(str::to_owned),
                ..Default::default()
            })?
        };
        let local_builtin_packs = self
            .installed_packs()?
            .into_iter()
            .filter(|pack| pack.source_kind == "builtin_pack")
            .map(|pack| pack.provider_id)
            .collect::<HashSet<_>>();
        for icon in &icons {
            if !icon.file_exists
                || icon.is_legacy_preserved
                || matches!(
                    icon.provider_id.as_str(),
                    "upstream-github-gallery" | "folderico-catalog"
                )
                || matches!(
                    icon.source_type.as_str(),
                    "legacy_cached" | "gallery" | "downloaded_gallery"
                )
            {
                return Err(format!(
                    "{} has a missing or unverified source and can’t be included in a pack.",
                    icon.display_name
                ));
            }
            if icon.source_type == "pack" && !local_builtin_packs.contains(&icon.provider_id) {
                return Err(format!(
                    "{} belongs to another author’s pack. Use the original archive to preserve its license.",
                    icon.display_name
                ));
            }
        }
        icons.sort_unstable_by(|a, b| a.id.cmp(&b.id));
        Ok(icons.into_iter().map(ExportStamp::from).collect())
    }

    pub fn inspect_local_pack_export(
        &self,
        collection: Option<&str>,
        ids: &[String],
        entire: bool,
    ) -> Result<LocalPackExportReview, String> {
        let _guard = self.lock()?;
        let icons = self.export_stamps(collection, ids, entire)?;
        let inspection = packs::inspect_export_with_store(self.store(), collection, ids, entire)?;
        if inspection.total_icons != icons.len() || inspection.unverified_legacy_count != 0 {
            return Err(
                "The selected icons include a source that can’t be verified for export.".into(),
            );
        }
        if inspection.estimated_asset_bytes
            > packs::MAX_PACK_UNCOMPRESSED_BYTES.saturating_sub(2 * 1024 * 1024)
        {
            return Err("The pack would be too large. Select fewer icons.".into());
        }
        Ok(LocalPackExportReview {
            profile: self.store().paths.data_root.clone(),
            collection: collection.map(str::to_owned),
            ids: ids.to_vec(),
            entire,
            icons,
            inspection,
        })
    }

    pub fn export_local_pack(
        &self,
        review: &LocalPackExportReview,
        options: &PackExportOptions,
    ) -> Result<PackExportReport, String> {
        if self.store().paths.data_root != review.profile
            || options.collection_id != review.collection
            || options.icon_ids != review.ids
            || options.include_entire_library != review.entire
        {
            return Err("The selection no longer matches the reviewed export.".into());
        }
        if !options.acknowledge_license_responsibility {
            return Err(
                "Confirm that you can distribute these icons under the chosen license.".into(),
            );
        }
        let destination = Path::new(options.output_path.trim());
        if !destination.is_absolute() || !has_extension(destination, &["folderpack"]) {
            return Err("Choose a new .folderpack file in an existing directory.".into());
        }
        let parent = destination.parent().ok_or("Choose an output directory.")?;
        if !parent.is_dir() || destination.symlink_metadata().is_ok() {
            return Err(
                "Choose a new file in an existing directory. FolderPainter won’t replace a file."
                    .into(),
            );
        }
        let _guard = self.lock()?;
        if self.export_stamps(review.collection.as_deref(), &review.ids, review.entire)?
            != review.icons
        {
            return Err(
                "The icon selection changed. Review the pack again before exporting.".into(),
            );
        }
        let managed = self
            .store()
            .paths
            .library_assets_dir()
            .canonicalize()
            .map_err(|e| format!("Could not find the managed library assets: {e}"))?;
        let stamp_by_id = review
            .icons
            .iter()
            .map(|i| (i.id.as_str(), i))
            .collect::<HashMap<_, _>>();
        let mut authenticated_builtin = false;
        #[cfg(feature = "bundled-catalog")]
        let mut authenticated_symbol = false;
        for item in &review.icons {
            if item.source == "gallery_builtin" {
                let trusted = item
                    .design
                    .as_deref()
                    .ok_or("Folder artwork is missing its original source metadata.")?;
                let gallery = self
                    .gallery_saved_selection(trusted)?
                    .filter(|source| {
                        source.source_id.starts_with("builtin:") && source.sha256 == item.sha
                    })
                    .ok_or("Folder artwork no longer matches the verified built-in design.")?;
                if item.attribution.as_deref() != Some(&gallery.attribution) {
                    return Err("Folder artwork credits do not match its original source.".into());
                }
                authenticated_builtin = true;
            } else if item.provider.starts_with("pack:") {
                authenticated_builtin = true;
            }
            #[cfg(feature = "bundled-catalog")]
            if let Some(raw) = &item.design
                && super::catalog::saved_selection(raw)?.is_some()
            {
                if item.attribution.as_deref().is_none_or(str::is_empty) {
                    return Err("A bundled symbol is missing required attribution.".into());
                }
                authenticated_symbol = true;
            }
        }
        let mut notices = format!(
            "\n\nOriginal FolderPainter notice:\n{}\n",
            include_str!("../../../LICENSE")
        );
        if authenticated_builtin {
            notices.push_str("\nOriginal built-in folder artwork notices:\n");
            notices.push_str(builtin_packs::BUILTIN_DUAL_LICENSE_TEXT);
        }
        #[cfg(feature = "bundled-catalog")]
        if authenticated_symbol {
            for (name, notice) in super::catalog::license_notices() {
                notices.push_str(&format!("\n\n{name}\n{notice}"));
            }
        }
        let (archive, mut report) = packs::build_export_pack_bytes(
            self.store(),
            options,
            |icon| {
                if self.cancellation.0.load(Ordering::Relaxed) {
                    return Err("Export cancelled. No pack was written.".into());
                }
                let stamp = stamp_by_id
                    .get(icon.id.as_str())
                    .ok_or("The export selection changed.")?;
                if !stamp.file.is_absolute()
                    || is_reparse_point_or_symlink(&stamp.file)
                    || stamp
                        .file
                        .canonicalize()
                        .ok()
                        .and_then(|p| p.parent().map(Path::to_owned))
                        .as_ref()
                        != Some(&managed)
                {
                    return Err(format!(
                        "{} is not stored as a managed icon asset.",
                        stamp.name
                    ));
                }
                let bytes = read_regular(&stamp.file, packs::MAX_PACK_ICO_BYTES)?;
                if bytes.len() as u64 != stamp.bytes || sha256_hex(&bytes) != stamp.sha {
                    return Err(format!("{} changed. Review the export again.", stamp.name));
                }
                Ok(bytes)
            },
            &notices,
        )?;
        if archive.len() as u64 > packs::MAX_PACK_ARCHIVE_BYTES {
            return Err("The new pack is larger than the permitted archive size.".into());
        }
        let validated = packs::validate_and_extract_pack_bytes(&archive)?;
        if validated.manifest.icons.len() != review.icons.len() {
            return Err("The generated archive did not pass review. Nothing was written.".into());
        }
        let mut temporary = tempfile::NamedTempFile::new_in(parent)
            .map_err(|e| format!("Could not stage the new archive: {e}"))?;
        temporary
            .write_all(&archive)
            .and_then(|()| temporary.as_file().sync_all())
            .map_err(|e| format!("Could not finish the archive: {e}"))?;
        temporary.persist_noclobber(destination).map_err(|e| {
            format!(
                "Could not save the new pack without overwriting an existing file: {}",
                e.error
            )
        })?;
        report.output_path = path_text(destination)?.to_owned();
        Ok(report)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::paths::AppPaths;

    fn bridge(root: &Path) -> NativeBridge {
        NativeBridge::open_with_paths(AppPaths::with_roots(root.join("data"), root.join("legacy")))
            .unwrap()
    }
    fn export_options(file: &Path, version: &str) -> PackExportOptions {
        PackExportOptions {
            collection_id: None,
            icon_ids: vec![],
            include_entire_library: true,
            output_path: file.to_str().unwrap().into(),
            pack_id: "fixture-art".into(),
            name: "Fixture artwork".into(),
            description: "Original test artwork".into(),
            version: version.into(),
            author_name: "Fixture author".into(),
            author_url: None,
            license_id: "MIT".into(),
            attribution: "Original fixture attribution".into(),
            homepage: None,
            tags: vec![],
            acknowledge_license_responsibility: true,
        }
    }
    fn install_options() -> PackInstallOptions {
        PackInstallOptions {
            archive_path: String::new(),
            destination_mode: "pack_collections".into(),
            target_collection_id: None,
            conflict_strategy: "skip_if_same".into(),
            skip_duplicates: false,
            mark_favorites: true,
        }
    }
    fn export_sample(bridge: &NativeBridge, f: &Path, version: &str) -> PackExportReport {
        let review = bridge.inspect_local_pack_export(None, &[], true).unwrap();
        bridge
            .export_local_pack(&review, &export_options(f, version))
            .unwrap()
    }
    #[test]
    fn install_binds_reviewed_bytes_and_rechecks_library_conflicts() {
        let root = tempfile::tempdir().unwrap();
        let source = bridge(&root.path().join("source"));
        let target = bridge(&root.path().join("target"));
        source.save_color(&NativeBridge::presets()[2]).unwrap();
        let path = root.path().join("original.folderpack");
        let newer = root.path().join("newer.folderpack");
        let hash = export_sample(&source, &path, "1.0").pack_sha256;
        export_sample(&source, &newer, "2.0");
        let plan = target.preview_local_pack(&path).unwrap();
        assert_eq!(plan.sha256(), hash);
        fs::copy(&newer, &path).unwrap();
        let report = target
            .for_pack_install()
            .install_local_pack(&plan, &install_options())
            .unwrap();
        assert_eq!(report.version, "1.0");
        assert!(report.imported_count > 0);
        assert!(
            target
                .for_pack_install()
                .install_local_pack(&plan, &install_options())
                .unwrap_err()
                .contains("changed")
        );
        assert_eq!(
            target.installed_packs().unwrap()[0].pack_sha256.as_deref(),
            Some(hash.as_str())
        );
    }
    #[test]
    fn export_uses_exact_review_and_never_clobbers_an_existing_file() {
        let root = tempfile::tempdir().unwrap();
        let source = bridge(root.path());
        source.save_color(&NativeBridge::presets()[3]).unwrap();
        let file = root.path().join("present.folderpack");
        fs::write(&file, b"sentinel").unwrap();
        let review = source.inspect_local_pack_export(None, &[], true).unwrap();
        assert!(
            source
                .export_local_pack(&review, &export_options(&file, "1.0"))
                .is_err()
        );
        assert_eq!(fs::read(&file).unwrap(), b"sentinel");
        let path = root.path().join("new.folderpack");
        let mut unapproved = export_options(&path, "1.0");
        unapproved.acknowledge_license_responsibility = false;
        assert!(source.export_local_pack(&review, &unapproved).is_err());
        source
            .store()
            .rename_library_icon(&review.icons[0].id, "New item name")
            .unwrap();
        assert!(
            source
                .export_local_pack(&review, &export_options(&path, "1.0"))
                .unwrap_err()
                .contains("changed")
        );
        assert!(!path.exists());
        let report = export_sample(&source, &path, "1.0");
        let packed = source.preview_local_pack(&path).unwrap();
        assert_eq!(report.pack_sha256, packed.sha256());
        assert_eq!(packed.preview().manifest.icons[0].name, "New item name");
        assert!(
            packed
                .preview()
                .license_text
                .as_deref()
                .unwrap()
                .contains("Original fixture attribution")
        );
    }
    #[test]
    fn cancellation_visibility_detach_and_uninstall_are_explicit() {
        let root = tempfile::tempdir().unwrap();
        let source = bridge(&root.path().join("source"));
        source.save_color(&NativeBridge::presets()[1]).unwrap();
        let path = root.path().join("original.folderpack");
        export_sample(&source, &path, "1.0");
        let target = bridge(&root.path().join("target"));
        let review = target.preview_local_pack(&path).unwrap();
        let cancelled = target.for_pack_install();
        cancelled.cancel();
        assert_eq!(
            cancelled
                .install_local_pack(&review, &install_options())
                .unwrap()
                .status,
            "cancelled"
        );
        assert!(target.installed_packs().unwrap().is_empty());
        let report = target
            .for_pack_install()
            .install_local_pack(&review, &install_options())
            .unwrap();
        let summary = target.installed_packs().unwrap();
        assert_eq!(summary.len(), 1);
        let pack = &summary[0];
        assert_eq!(pack.pack_id, report.pack_id);
        target
            .set_local_pack_state(&pack.pack_id, true, true)
            .unwrap();
        assert!(target.installed_packs().unwrap()[0].hidden);
        target
            .set_local_pack_state(&pack.pack_id, true, false)
            .unwrap();
        let icons = target
            .library(&LibraryQuery {
                provider_id: Some(pack.provider_id.clone()),
                ..Default::default()
            })
            .unwrap();
        let id = &icons[0].id;
        let path = PathBuf::from(&icons[0].file_path);
        target.detach_local_pack_icon(id).unwrap();
        let after = target.installed_packs().unwrap();
        target.uninstall_local_pack(&after[0], true).unwrap();
        assert_eq!(
            target.library_icon(id).unwrap().provider_id,
            "local-library"
        );
        assert!(path.is_file());
        assert!(target.installed_packs().unwrap().is_empty());
    }
}
