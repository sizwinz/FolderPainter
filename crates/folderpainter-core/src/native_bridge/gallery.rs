//! Browse fixed, full-color folder designs without reading remote catalogs.
//! Official rows come from the app's existing starter packs. Locally imported
//! packs can only be browsed after one such source is selected by ID.

use super::{ApplyIcon, NativeBridge, path_text, persist_ico};
use crate::commands::builtin_packs;
use crate::commands::color_icons::encode_png_data_url;
use crate::commands::icon_convert::validate_ico_container;
use crate::commands::packs::{
    InstalledPackSummary, MAX_MANIFEST_BYTES, MAX_PACK_ICO_BYTES, PackManifest,
    list_installed_packs_with_store, validate_and_extract_pack_bytes,
};
use crate::commands::undo::BatchOperationResult;
use crate::shell::attributes::is_reparse_point_or_symlink;
use crate::storage::library::{LibraryIconView, SaveIconInput, sha256_hex};
use rusqlite::OptionalExtension;
use serde_json::{Value, json};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

const BUILTIN: &str = "builtin:";
const LOCAL: &str = "local:";
const PAGE_LIMIT: usize = 48;
const DOCUMENT_VERSION: u64 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GalleryCollection {
    pub id: String,
    pub name: String,
    pub description: String,
    pub author: String,
    pub license: String,
    pub attribution: String,
    pub icon_count: usize,
    pub preview_data_url: Option<String>,
    pub is_builtin: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GalleryItem {
    pub source_id: String,
    pub id: String,
    pub name: String,
    pub collection_name: String,
    pub author: String,
    pub license: String,
    pub attribution: String,
    pub preview_data_url: String,
    pub sha256: String,
    /// Full artwork is applied as-is, not rebuilt from a symbol or layer.
    pub editable: bool,
}

struct OfficialPack {
    summary: GalleryCollection,
    icons: Vec<Asset>,
}

struct Asset {
    row: GalleryItem,
    bytes: Vec<u8>,
    variant_count: u32,
    max_dimension: u32,
    // Set only for a user-installed local pack icon already in My Icons.
    local_library_id: Option<String>,
    local_recorded_path: Option<PathBuf>,
}

static OFFICIAL: LazyLock<Result<Vec<OfficialPack>, String>> = LazyLock::new(|| {
    builtin_packs::list_builtin_pack_ids()
        .into_iter()
        .map(|id| {
            let bytes = builtin_packs::build_builtin_pack_archive_bytes(id)?;
            let payload = validate_and_extract_pack_bytes(&bytes)?;
            let manifest = payload.manifest;
            let summary = GalleryCollection {
                id: format!("{BUILTIN}{}", manifest.id),
                name: manifest.name,
                description: manifest.description,
                author: manifest.author.name,
                license: manifest.license.id,
                attribution: manifest.license.attribution,
                icon_count: payload.icons.len(),
                preview_data_url: payload.preview_data_url,
                is_builtin: true,
            };
            let icons = payload
                .icons
                .into_iter()
                .map(|item| {
                    let row = GalleryItem {
                        source_id: summary.id.clone(),
                        id: item.spec.id,
                        name: item.spec.name,
                        collection_name: summary.name.clone(),
                        author: summary.author.clone(),
                        license: item.spec.license.unwrap_or_else(|| summary.license.clone()),
                        attribution: item
                            .spec
                            .attribution
                            .unwrap_or_else(|| summary.attribution.clone()),
                        preview_data_url: item.preview_data_url,
                        sha256: item.spec.sha256,
                        editable: false,
                    };
                    Asset {
                        row,
                        bytes: item.ico_bytes,
                        variant_count: item.variant_count,
                        max_dimension: item.max_dimension,
                        local_library_id: None,
                        local_recorded_path: None,
                    }
                })
                .collect();
            Ok(OfficialPack { summary, icons })
        })
        .collect()
});

fn official() -> Result<&'static [OfficialPack], String> {
    OFFICIAL.as_ref().map(Vec::as_slice).map_err(String::clone)
}

// License declarations in imported files are not proof of ownership. These
// gates restrict the *local display* lane to manually imported, visible packs
// declaring an open license; do not use this lane as a redistributable feed.
fn display_license(value: &str) -> bool {
    matches!(
        value,
        "MIT" | "ISC" | "MIT AND ISC" | "Apache-2.0" | "CC0-1.0" | "CC-BY-4.0" | "CC-BY-SA-4.0"
    )
}

/// A manually installed, visible local pack eligible for the opted-in Gallery lane.
pub fn is_gallery_pack(pack: &InstalledPackSummary) -> bool {
    pack.source_kind == "file_import"
        && pack.source_url.is_none()
        && !pack.is_builtin
        && !builtin_packs::list_builtin_pack_ids().contains(&pack.pack_id.as_str())
        && pack.enabled
        && !pack.hidden
        && display_license(&pack.license_id)
}

struct LocalItem {
    id: String,
    name: String,
    license: String,
    attribution: String,
    sha256: String,
    library_id: String,
    recorded_path: PathBuf,
}

fn valid_sha(sha: &str) -> bool {
    sha.len() == 64
        && sha
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn local_asset_file(assets_dir: &Path, sha: &str) -> Result<PathBuf, String> {
    if !valid_sha(sha) || !assets_dir.is_absolute() {
        return Err("The pack icon has invalid storage metadata.".into());
    }
    #[cfg(windows)]
    if !matches!(
        assets_dir.components().next(),
        Some(std::path::Component::Prefix(prefix))
            if matches!(prefix.kind(), std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_))
    ) {
        return Err("The local Gallery cannot read a network share or device path.".into());
    }
    let path = assets_dir.join(format!("{}.ico", &sha[..24]));
    if path.ancestors().any(is_reparse_point_or_symlink) {
        return Err(
            "The pack icon is stored through a link or junction. Re-import it locally.".into(),
        );
    }
    Ok(path)
}

fn read_local_ico(path: &Path, sha: &str) -> Result<Vec<u8>, String> {
    let metadata = fs::metadata(path)
        .map_err(|_| "A managed pack icon is missing. Re-import the local pack.")?;
    if !metadata.is_file() || metadata.len() > MAX_PACK_ICO_BYTES {
        return Err("A managed pack icon is not a readable ICO under 10 MiB.".into());
    }
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(MAX_PACK_ICO_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|err| format!("Can't read the local pack icon: {err}"))?;
    if bytes.len() as u64 > MAX_PACK_ICO_BYTES || sha256_hex(&bytes) != sha {
        return Err("The pack icon changed on disk. Re-import it before applying.".into());
    }
    Ok(bytes)
}

fn match_terms(name: &str, collection: &str, author: &str, terms: &[String]) -> bool {
    let haystack = format!("{name} {collection} {author}").to_lowercase();
    terms.iter().all(|term| haystack.contains(term))
}

impl NativeBridge {
    /// Three collections of original full-color folder designs, no libraries
    /// or disk manifests scanned.
    pub fn gallery_collections(&self) -> Result<Vec<GalleryCollection>, String> {
        Ok(official()?
            .iter()
            .map(|pack| pack.summary.clone())
            .collect())
    }

    /// Optional local registry, intended for an explicit "Installed packs"
    /// chooser. This call reads only installed, nonremote pack metadata.
    pub fn gallery_installed_collections(&self) -> Result<Vec<GalleryCollection>, String> {
        list_installed_packs_with_store(self.store())?
            .into_iter()
            .filter(is_gallery_pack)
            .map(|pack| {
                let items = self.gallery_local_items(&pack)?;
                let summary = GalleryCollection {
                    id: format!("{LOCAL}{}", pack.pack_id),
                    name: pack.name,
                    description: pack.description,
                    author: pack.author_name,
                    license: pack.license_id,
                    attribution: pack.attribution_text,
                    icon_count: items.len(),
                    // Don't surface any stored preview path or URL.
                    preview_data_url: None,
                    is_builtin: false,
                };
                Ok(summary)
            })
            .collect()
    }

    fn gallery_local_pack(&self, id: &str) -> Result<InstalledPackSummary, String> {
        list_installed_packs_with_store(self.store())?
            .into_iter()
            .find(|pack| pack.pack_id == id && is_gallery_pack(pack))
            .ok_or_else(|| "This pack is not an enabled local Gallery source.".into())
    }

    fn gallery_local_items(&self, pack: &InstalledPackSummary) -> Result<Vec<LocalItem>, String> {
        let conn = self.store().connect()?;
        let raw: Option<String> = conn
            .query_row(
                "SELECT manifest_json FROM installed_packs
             WHERE pack_id = ?1 AND length(CAST(manifest_json AS BLOB)) <= ?2",
                rusqlite::params![pack.pack_id, MAX_MANIFEST_BYTES as i64],
                |row| row.get(0),
            )
            .optional()
            .map_err(|err| err.to_string())?;
        let manifest: PackManifest = serde_json::from_str(
            raw.as_deref()
                .ok_or("The installed pack manifest is unavailable.")?,
        )
        .map_err(|err| format!("Can't read the local pack manifest: {err}"))?;
        if manifest.id != pack.pack_id || manifest.license.id != pack.license_id {
            return Err("The local pack metadata does not match its installation.".into());
        }

        // Don't use query_library_icons here: it probes paths from record
        // metadata. Derive the actual managed file path from the validated
        // asset hash instead, even when the library was relocated.
        let mut stmt = conn
            .prepare(
                "SELECT pi.pack_icon_id, i.id, i.display_name, i.attribution,
                    a.sha256, a.file_path
             FROM pack_icons pi JOIN icons i ON i.id = pi.icon_id
             JOIN icon_assets a ON i.asset_id = a.id
             WHERE pi.pack_id = ?1 AND i.provider_id = ?2 AND i.source_type = 'pack'
               AND pi.detached_by_user = 0 AND a.is_legacy_preserved = 0
             ORDER BY LOWER(i.display_name), pi.pack_icon_id LIMIT 250",
            )
            .map_err(|err| err.to_string())?;
        let mut results = stmt
            .query(rusqlite::params![pack.pack_id, pack.provider_id])
            .map_err(|err| err.to_string())?;
        let mut items = Vec::new();
        while let Some(row) = results.next().map_err(|err| err.to_string())? {
            let id: String = row.get(0).map_err(|err| err.to_string())?;
            let sha256: String = row.get(4).map_err(|err| err.to_string())?;
            let Some(entry) = manifest
                .icons
                .iter()
                .find(|item| item.id == id && item.sha256 == sha256)
            else {
                continue;
            };
            let license = entry.license.as_deref().unwrap_or(&pack.license_id);
            if !display_license(license) || !valid_sha(&sha256) {
                continue;
            }
            let attribution: Option<String> = row.get(3).map_err(|err| err.to_string())?;
            items.push(LocalItem {
                id,
                name: row.get(2).map_err(|err| err.to_string())?,
                license: license.to_owned(),
                attribution: attribution.unwrap_or_else(|| pack.attribution_text.clone()),
                sha256,
                library_id: row.get(1).map_err(|err| err.to_string())?,
                recorded_path: PathBuf::from(
                    row.get::<_, String>(5).map_err(|err| err.to_string())?,
                ),
            });
        }
        Ok(items)
    }

    fn gallery_load_local_item(
        &self,
        pack: &InstalledPackSummary,
        item: LocalItem,
    ) -> Result<Asset, String> {
        let path = local_asset_file(&self.store().paths.library_assets_dir(), &item.sha256)?;
        let bytes = read_local_ico(&path, &item.sha256)?;
        let (variant_count, max_dimension, image) = validate_ico_container(&bytes)?;
        Ok(Asset {
            row: GalleryItem {
                source_id: format!("{LOCAL}{}", pack.pack_id),
                id: item.id,
                name: item.name,
                collection_name: pack.name.clone(),
                author: pack.author_name.clone(),
                license: item.license,
                attribution: item.attribution,
                preview_data_url: encode_png_data_url(&image)?,
                sha256: item.sha256,
                editable: false,
            },
            bytes,
            variant_count,
            max_dimension,
            local_library_id: Some(item.library_id),
            local_recorded_path: Some(item.recorded_path),
        })
    }

    fn gallery_asset(&self, source: &str, id: &str) -> Result<Asset, String> {
        if source == super::community_gallery::SAMEERA_PROVIDER_ID {
            let (row, bytes, variant_count, max_dimension) = self.cached_community_artwork(id)?;
            return Ok(Asset {
                row,
                bytes,
                variant_count,
                max_dimension,
                local_library_id: None,
                local_recorded_path: None,
            });
        }
        if let Some(pack_id) = source.strip_prefix(LOCAL) {
            let pack = self.gallery_local_pack(pack_id)?;
            let item = self
                .gallery_local_items(&pack)?
                .into_iter()
                .find(|item| item.id == id)
                .ok_or("This local Gallery icon has moved or is no longer installed.")?;
            return self.gallery_load_local_item(&pack, item);
        }
        official()?
            .iter()
            .find(|pack| pack.summary.id == source)
            .and_then(|pack| pack.icons.iter().find(|icon| icon.row.id == id))
            .map(|icon| Asset {
                row: icon.row.clone(),
                bytes: icon.bytes.clone(),
                variant_count: icon.variant_count,
                max_dimension: icon.max_dimension,
                local_library_id: None,
                local_recorded_path: None,
            })
            .ok_or_else(|| "That icon is not in this Gallery collection.".into())
    }

    /// Query all official collections, or one identified installed collection.
    /// Only the current page's local ICO files are ever opened.
    pub fn gallery_items(
        &self,
        source: Option<&str>,
        query: &str,
        offset: usize,
        limit: usize,
    ) -> Result<(usize, Vec<GalleryItem>), String> {
        let terms: Vec<_> = query
            .split_whitespace()
            .take(12)
            .map(|term| term.to_lowercase())
            .collect();
        let limit = limit.min(PAGE_LIMIT);
        if let Some(pack_id) = source.and_then(|source| source.strip_prefix(LOCAL)) {
            let pack = self.gallery_local_pack(pack_id)?;
            let matches: Vec<_> = self
                .gallery_local_items(&pack)?
                .into_iter()
                .filter(|item| match_terms(&item.name, &pack.name, &pack.author_name, &terms))
                .collect();
            let count = matches.len();
            let page = matches
                .into_iter()
                .skip(offset)
                .take(limit)
                .map(|item| {
                    self.gallery_load_local_item(&pack, item)
                        .map(|asset| asset.row)
                })
                .collect::<Result<Vec<_>, _>>()?;
            return Ok((count, page));
        }
        let packs = official()?;
        if source.is_some_and(|source| !packs.iter().any(|pack| pack.summary.id == source)) {
            return Err("That Gallery collection is not available.".into());
        }
        let matches: Vec<_> = packs
            .iter()
            .filter(|pack| source.is_none_or(|source| pack.summary.id == source))
            .flat_map(|pack| &pack.icons)
            .filter(|icon| {
                match_terms(
                    &icon.row.name,
                    &icon.row.collection_name,
                    &icon.row.author,
                    &terms,
                )
            })
            .collect();
        Ok((
            matches.len(),
            matches
                .into_iter()
                .skip(offset)
                .take(limit)
                .map(|asset| asset.row.clone())
                .collect(),
        ))
    }

    pub fn gallery_item(&self, source: &str, id: &str) -> Result<GalleryItem, String> {
        Ok(self.gallery_asset(source, id)?.row)
    }

    fn checked_gallery_item(&self, chosen: &GalleryItem) -> Result<Asset, String> {
        let asset = self.gallery_asset(&chosen.source_id, &chosen.id)?;
        if &asset.row != chosen {
            return Err(
                "This Gallery icon changed after you previewed it. Select it again.".into(),
            );
        }
        Ok(asset)
    }

    pub fn save_gallery_item(
        &self,
        chosen: &GalleryItem,
        collection_id: Option<&str>,
    ) -> Result<LibraryIconView, String> {
        if chosen.source_id == super::community_gallery::SAMEERA_PROVIDER_ID {
            self.checked_gallery_item(chosen)?;
            return self.save_community_icon(&chosen.id);
        }
        let _guard = self.lock()?;
        let asset = self.checked_gallery_item(chosen)?;
        if let Some(id) = asset.local_library_id.as_ref() {
            // This icon is already owned by the installed local pack. Add a
            // collection membership, not a second asset or a provenance reset.
            let path =
                local_asset_file(&self.store().paths.library_assets_dir(), &asset.row.sha256)?;
            if asset.local_recorded_path.as_deref() != Some(path.as_path()) {
                return Err("Re-import this relocated pack to bookmark it in My Icons.".into());
            }
            if let Some(collection_id) = collection_id {
                self.store()
                    .add_icons_to_collection(std::slice::from_ref(id), collection_id)?;
            }
            return self.library_icon(id);
        }
        let result = self.store().save_icon_to_library(SaveIconInput {
            display_name: asset.row.name.clone(),
            design_json: Some(fixed_design(&asset.row)),
            ico_bytes: asset.bytes,
            provider_id: "local-library".into(),
            source_type: "gallery_builtin".into(),
            source_sha256: Some(asset.row.sha256),
            source_format: "ico".into(),
            preserved_original_ico: true,
            attribution: Some(asset.row.attribution),
            preview_data_url: Some(asset.row.preview_data_url),
            variant_count: asset.variant_count,
            max_dimension: asset.max_dimension,
            collection_id: collection_id.map(str::to_owned),
            ..SaveIconInput::default()
        })?;
        Ok(result.icon)
    }

    pub fn apply_gallery_item(
        &self,
        folder: &Path,
        chosen: &GalleryItem,
        recursive: bool,
        portable: bool,
    ) -> Result<BatchOperationResult, String> {
        self.mutate(folder, recursive, portable, || {
            let asset = self.checked_gallery_item(chosen)?;
            let icon = persist_ico(&self.store().paths.designed_icons_dir(), &asset.bytes)?;
            Ok(Some(ApplyIcon {
                path: path_text(&icon)?.into(),
                document: Some(fixed_design(&asset.row)),
                library_id: asset.local_library_id,
            }))
        })
    }

    /// Reopen a fixed gallery selection by canonical identity and asset hash.
    /// Do not load any file or URL specified by the saved design document.
    pub fn gallery_saved_selection(&self, raw: &str) -> Result<Option<GalleryItem>, String> {
        let doc: Value =
            serde_json::from_str(raw).map_err(|err| format!("Can't read this design: {err}"))?;
        let Some(source) = doc.get("gallerySource") else {
            return Ok(None);
        };
        if doc["version"].as_u64() != Some(1)
            || doc["nativeGalleryVersion"].as_u64() != Some(DOCUMENT_VERSION)
        {
            return Err(
                "This older Gallery icon cannot be reopened as a Gallery selection.".into(),
            );
        }
        let metadata_error = || "This Gallery item's original collection is unknown.".to_string();
        let picked = self.gallery_item(
            source["collectionId"].as_str().ok_or_else(metadata_error)?,
            source["itemId"].as_str().ok_or_else(metadata_error)?,
        )?;
        if source["sha256"].as_str() != Some(picked.sha256.as_str()) {
            return Err("This Gallery design is a different version. Its original painted icon is unchanged.".into());
        }
        Ok(Some(picked))
    }
}

fn fixed_design(item: &GalleryItem) -> String {
    json!({
        "version": 1,
        "nativeGalleryVersion": DOCUMENT_VERSION,
        "gallerySource": {
            "collectionId": item.source_id,
            "itemId": item.id,
            "sha256": item.sha256,
            "license": item.license,
            "author": item.author,
            "attribution": item.attribution,
        }
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::packs::{
        PackExportOptions, PackInstallOptions, export_pack_with_store,
        install_pack_bytes_with_store,
    };
    use crate::storage::paths::AppPaths;
    use std::collections::HashSet;
    use std::sync::atomic::AtomicBool;

    fn isolated(root: &Path) -> NativeBridge {
        NativeBridge::open_with_paths(AppPaths::with_roots(root.join("data"), root.join("legacy")))
            .unwrap()
    }

    #[test]
    fn official_gallery_has_twenty_eight_full_color_folders_without_installing_packs() {
        let tmp = tempfile::tempdir().unwrap();
        let bridge = isolated(tmp.path());
        let collections = bridge.gallery_collections().unwrap();
        assert_eq!(
            collections
                .iter()
                .map(|pack| pack.name.as_str())
                .collect::<Vec<_>>(),
            [
                "Pastelle Folders",
                "Developer Workspaces",
                "Creative & Media",
                "Workspace & Security",
            ]
        );
        assert!(collections.iter().all(|pack| {
            pack.is_builtin
                && pack.icon_count
                    == if pack.id == "builtin:pastelle-folders" {
                        10
                    } else {
                        6
                    }
        }));
        let (total, page) = bridge.gallery_items(None, "", 0, 200).unwrap();
        assert_eq!((total, page.len()), (28, 28));
        assert!(page.iter().all(|tile| {
            !tile.editable
                && tile.author
                    == if tile.source_id == "builtin:pastelle-folders" {
                        "Zacchino"
                    } else {
                        "FolderPainter"
                    }
        }));
        let (_, git) = bridge
            .gallery_items(Some("builtin:developer-essentials"), "Git", 0, 24)
            .unwrap();
        assert_eq!(git.len(), 1);
        let bytes = NativeBridge::decode_preview(&git[0].preview_data_url).unwrap();
        let image = image::load_from_memory(&bytes).unwrap().to_rgba8();
        let opaque: HashSet<_> = image
            .pixels()
            .filter(|pixel| pixel[3] == 255)
            .map(|pixel| [pixel[0], pixel[1], pixel[2]])
            .collect();
        assert!(opaque.len() > 32, "full-color folder gradient expected");
        assert!(
            list_installed_packs_with_store(bridge.store())
                .unwrap()
                .is_empty()
        );
        assert!(bridge.gallery_installed_collections().unwrap().is_empty());
        assert!(bridge.settings().unwrap().disable_all_online_providers);
    }

    #[test]
    fn original_ico_applying_and_saving_keeps_attribution_and_can_undo() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("Picture folder");
        fs::create_dir(&target).unwrap();
        let bridge = isolated(tmp.path());
        let chosen = bridge
            .gallery_item("builtin:creative-media", "camera-photos")
            .unwrap();
        let mut stale = chosen.clone();
        stale.sha256 = "0".repeat(64);
        assert!(
            bridge
                .apply_gallery_item(&target, &stale, false, true)
                .is_err()
        );
        assert!(!target.join("desktop.ini").exists());
        let saved = bridge.save_gallery_item(&chosen, None).unwrap();
        assert_eq!(saved.sha256, chosen.sha256);
        assert_eq!(
            saved.attribution.as_deref(),
            Some(chosen.attribution.as_str())
        );
        let raw = saved.design_json.unwrap();
        assert_eq!(
            bridge.gallery_saved_selection(&raw).unwrap().unwrap(),
            chosen
        );

        let res = bridge
            .apply_gallery_item(&target, &chosen, false, true)
            .unwrap();
        assert_eq!(res.succeeded, 1);
        assert_eq!(
            sha256_hex(&fs::read(target.join(".folderpainter.ico")).unwrap()),
            chosen.sha256
        );
        let snap = bridge.current_design(&target).unwrap().design_json.unwrap();
        assert_eq!(
            bridge.gallery_saved_selection(&snap).unwrap().unwrap(),
            chosen
        );
        assert_eq!(bridge.undo(None).unwrap().status, "completed");
        assert!(!target.join(".folderpainter.ico").is_file());
    }

    fn installed_fixture(root: &Path, source_kind: &str, license: &str) -> NativeBridge {
        let bridge = isolated(root);
        let source = isolated(&root.join("source"));
        source.save_color(&NativeBridge::presets()[4]).unwrap();
        let path = root.join("fixture.folderpack");
        export_pack_with_store(
            source.store(),
            &PackExportOptions {
                collection_id: None,
                icon_ids: vec![],
                include_entire_library: true,
                output_path: path.to_str().unwrap().into(),
                pack_id: "local-test".into(),
                name: "Local Test".into(),
                description: "Original FolderPainter artwork fixture".into(),
                version: "1.0.0".into(),
                author_name: "Test Fixture".into(),
                author_url: None,
                license_id: license.into(),
                attribution: "Original fixture license notice".into(),
                homepage: None,
                tags: vec![],
                acknowledge_license_responsibility: false,
            },
        )
        .unwrap();
        let bytes = fs::read(&path).unwrap();
        install_pack_bytes_with_store(
            bridge.store(),
            &bytes,
            &PackInstallOptions {
                archive_path: path.to_str().unwrap().into(),
                destination_mode: "pack_collections".into(),
                target_collection_id: None,
                conflict_strategy: "update".into(),
                skip_duplicates: false,
                mark_favorites: false,
            },
            source_kind,
            None,
            false,
            &AtomicBool::new(false),
            |_, _, _| {},
        )
        .unwrap();
        bridge
    }

    #[test]
    fn explicit_local_pack_index_uses_only_managed_relative_asset() {
        let tmp = tempfile::tempdir().unwrap();
        let bridge = installed_fixture(tmp.path(), "file_import", "MIT");
        let collections = bridge.gallery_installed_collections().unwrap();
        assert_eq!(collections.len(), 1);
        assert_eq!(collections[0].id, "local:local-test");
        assert_eq!(bridge.gallery_items(None, "", 0, 30).unwrap().0, 28);
        let (_, items) = bridge
            .gallery_items(Some("local:local-test"), "", 0, 1)
            .unwrap();
        let chosen = &items[0];
        assert_eq!(
            chosen.attribution,
            "Original procedural 3D folder artwork by FolderPainter (MIT)"
        );
        let saved = bridge.save_gallery_item(chosen, None).unwrap();
        let assets = bridge.store().paths.library_assets_dir();
        let managed = local_asset_file(&assets, &chosen.sha256).unwrap();
        // A relocated stored path must not get opened or followed.
        bridge
            .store()
            .connect()
            .unwrap()
            .execute(
                "UPDATE icon_assets SET file_path = ?1 WHERE sha256 = ?2",
                rusqlite::params![tmp.path().join("missing.ico").to_str(), saved.sha256],
            )
            .unwrap();
        assert_eq!(
            bridge
                .gallery_item(&chosen.source_id, &chosen.id)
                .unwrap()
                .sha256,
            chosen.sha256
        );
        assert!(bridge.save_gallery_item(chosen, None).is_err());
        fs::write(managed, b"changed icon").unwrap();
        assert!(bridge.gallery_item(&chosen.source_id, &chosen.id).is_err());
        assert!(bridge.settings().unwrap().disable_all_online_providers);
    }

    #[test]
    fn nonlocal_and_unverified_pack_sources_are_not_listed() {
        let tmp = tempfile::tempdir().unwrap();
        for (kind, license) in [
            ("community_catalog", "MIT"),
            ("file_import", "Permission Pending"),
        ] {
            let root = tmp.path().join(kind);
            fs::create_dir(&root).unwrap();
            let bridge = installed_fixture(&root, kind, license);
            assert!(bridge.gallery_installed_collections().unwrap().is_empty());
            assert!(
                bridge
                    .gallery_items(Some("local:local-test"), "", 0, 1)
                    .is_err()
            );
        }
        assert!(local_asset_file(Path::new("/"), "../not-a-sha").is_err());
    }
}
