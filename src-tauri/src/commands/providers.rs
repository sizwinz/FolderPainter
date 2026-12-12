use crate::cli::preset_id_from_name;
use crate::commands::color_icons::{
    build_preset_ico_bytes, encode_png_data_url, list_preset_colors, render_folder_canvas,
};
use crate::commands::icon_convert::inspect_import_candidate;
use crate::commands::icon_library::{
    DownloadPolicy, PROVIDER_DISABLED_MSG, convert_downloaded_rgba_to_ico_bytes,
    download_remote_bytes, download_remote_image_checked,
};
use crate::shell::attributes;
use crate::storage::db::{StorageStore, canonical_folder_key};
use crate::storage::library::{
    LibraryQuery, LibrarySettings, ProviderRecord, SaveIconInput, SavedIconOutcome, sha256_hex,
};
use crate::storage::paths::AppPaths;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogCollectionSpec {
    pub id: String,
    pub provider_id: String,
    pub name: String,
    pub description: Option<String>,
    pub license_name: String,
    pub is_online: bool,
    pub item_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogItemSpec {
    pub id: String,
    pub provider_id: String,
    pub collection_id: Option<String>,
    pub name: String,
    pub license_name: String,
    pub attribution: String,
    pub preview_data_url: Option<String>,
    pub is_online: bool,
    pub source_format: String,
    pub hue: Option<f32>,
    pub saturation: Option<f32>,
    pub lightness: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogBrowseResponse {
    pub providers: Vec<ProviderRecord>,
    pub collections: Vec<CatalogCollectionSpec>,
    pub items: Vec<CatalogItemSpec>,
    pub notices: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheClearReport {
    pub removed_bytes: u64,
    pub removed_files: usize,
    pub preserved_library_assets: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LegacyDiscoveredItem {
    pub file_path: String,
    pub file_name: String,
    pub display_name: String,
    pub source_bucket: String,
    pub source_type: String,
    pub provider_id: String,
    pub attribution: String,
    pub license_verified: bool,
    pub already_in_library: bool,
    pub byte_size: u64,
    pub variant_count: u32,
    #[serde(default)]
    pub preview_data_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LegacyDiscoveryReport {
    pub total_found: usize,
    pub already_in_library_count: usize,
    pub eligible_new_count: usize,
    pub unverified_cache_count: usize,
    pub items: Vec<LegacyDiscoveredItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LegacyImportResult {
    pub imported_count: usize,
    pub already_present_count: usize,
    pub skipped_invalid_count: usize,
    pub imported_ids: Vec<String>,
}

pub trait IconCatalogProvider {
    fn id(&self) -> &str;
    fn list_collections(
        &self,
        store: &StorageStore,
        settings: &LibrarySettings,
    ) -> Result<Vec<CatalogCollectionSpec>, String>;
    fn list_items(
        &self,
        store: &StorageStore,
        collection_id: Option<&str>,
        search: Option<&str>,
        settings: &LibrarySettings,
    ) -> Result<Vec<CatalogItemSpec>, String>;
    fn resolve_ico_bytes(
        &self,
        store: &StorageStore,
        item_id: &str,
        settings: &LibrarySettings,
    ) -> Result<(Vec<u8>, String, CatalogItemSpec), String>;
}

pub struct BuiltinPresetsProvider;

impl IconCatalogProvider for BuiltinPresetsProvider {
    fn id(&self) -> &str {
        "builtin-presets"
    }

    fn list_collections(
        &self,
        _store: &StorageStore,
        settings: &LibrarySettings,
    ) -> Result<Vec<CatalogCollectionSpec>, String> {
        if settings.hide_builtin_collections {
            return Ok(Vec::new());
        }
        let presets = list_preset_colors();
        Ok(vec![CatalogCollectionSpec {
            id: "builtin-classic-colors".to_string(),
            provider_id: self.id().to_string(),
            name: "Clean-Room Color Folders".to_string(),
            description: Some(
                "Original procedural 3D folder color icons rendered completely offline."
                    .to_string(),
            ),
            license_name: "MIT".to_string(),
            is_online: false,
            item_count: presets.len(),
        }])
    }

    fn list_items(
        &self,
        _store: &StorageStore,
        collection_id: Option<&str>,
        search: Option<&str>,
        settings: &LibrarySettings,
    ) -> Result<Vec<CatalogItemSpec>, String> {
        if settings.hide_builtin_collections {
            return Ok(Vec::new());
        }
        if let Some(cid) = collection_id
            && cid != "builtin-classic-colors"
        {
            return Ok(Vec::new());
        }
        let q = search.map(|s| s.trim().to_ascii_lowercase());
        let mut out = Vec::new();
        for p in list_preset_colors() {
            if let Some(ref needle) = q
                && !needle.is_empty()
                && !p.name.to_ascii_lowercase().contains(needle)
            {
                continue;
            }
            let canvas = render_folder_canvas(p.hue, p.saturation, p.lightness);
            let preview_data_url = encode_png_data_url(&canvas).ok();
            out.push(CatalogItemSpec {
                id: preset_id_from_name(&p.name),
                provider_id: self.id().to_string(),
                collection_id: Some("builtin-classic-colors".to_string()),
                name: p.name,
                license_name: "MIT".to_string(),
                attribution: "Original procedural 3D folder artwork by FolderPainter (MIT)"
                    .to_string(),
                preview_data_url,
                is_online: false,
                source_format: "generated_preset".to_string(),
                hue: Some(p.hue),
                saturation: Some(p.saturation),
                lightness: Some(p.lightness),
            });
        }
        Ok(out)
    }

    fn resolve_ico_bytes(
        &self,
        _store: &StorageStore,
        item_id: &str,
        _settings: &LibrarySettings,
    ) -> Result<(Vec<u8>, String, CatalogItemSpec), String> {
        let preset = list_preset_colors()
            .into_iter()
            .find(|p| preset_id_from_name(&p.name) == item_id)
            .ok_or_else(|| format!("Unknown built-in preset id '{item_id}'"))?;
        let ico_bytes = build_preset_ico_bytes(preset.hue, preset.saturation, preset.lightness)?;
        let canvas = render_folder_canvas(preset.hue, preset.saturation, preset.lightness);
        let preview_data_url = encode_png_data_url(&canvas)?;
        let spec = CatalogItemSpec {
            id: item_id.to_string(),
            provider_id: self.id().to_string(),
            collection_id: Some("builtin-classic-colors".to_string()),
            name: preset.name,
            license_name: "MIT".to_string(),
            attribution: "Original procedural 3D folder artwork by FolderPainter (MIT)".to_string(),
            preview_data_url: Some(preview_data_url.clone()),
            is_online: false,
            source_format: "generated_preset".to_string(),
            hue: Some(preset.hue),
            saturation: Some(preset.saturation),
            lightness: Some(preset.lightness),
        };
        Ok((ico_bytes, preview_data_url, spec))
    }
}

pub struct LocalLibraryProvider;

impl IconCatalogProvider for LocalLibraryProvider {
    fn id(&self) -> &str {
        "local-library"
    }

    fn list_collections(
        &self,
        store: &StorageStore,
        _settings: &LibrarySettings,
    ) -> Result<Vec<CatalogCollectionSpec>, String> {
        Ok(store
            .list_collections()?
            .into_iter()
            .map(|c| CatalogCollectionSpec {
                id: c.id,
                provider_id: self.id().to_string(),
                name: c.name,
                description: c.description,
                license_name: "User-Owned".to_string(),
                is_online: false,
                item_count: c.icon_count as usize,
            })
            .collect())
    }

    fn list_items(
        &self,
        store: &StorageStore,
        collection_id: Option<&str>,
        search: Option<&str>,
        _settings: &LibrarySettings,
    ) -> Result<Vec<CatalogItemSpec>, String> {
        let icons = store.query_library_icons(&LibraryQuery {
            search: search.map(|s| s.to_string()),
            collection_id: collection_id.map(|s| s.to_string()),
            ..Default::default()
        })?;
        Ok(icons
            .into_iter()
            .map(|icon| CatalogItemSpec {
                id: icon.id,
                provider_id: icon.provider_id,
                collection_id: icon.collection_ids.first().cloned(),
                name: icon.display_name,
                license_name: "User-Owned".to_string(),
                attribution: icon
                    .attribution
                    .unwrap_or_else(|| "User-owned local icon".to_string()),
                preview_data_url: icon.preview_data_url,
                is_online: false,
                source_format: icon.source_format,
                hue: None,
                saturation: None,
                lightness: None,
            })
            .collect())
    }

    fn resolve_ico_bytes(
        &self,
        store: &StorageStore,
        item_id: &str,
        _settings: &LibrarySettings,
    ) -> Result<(Vec<u8>, String, CatalogItemSpec), String> {
        let icon = store
            .get_library_icon(item_id)?
            .ok_or_else(|| format!("Local library icon '{item_id}' was not found"))?;
        let ico_bytes = fs::read(&icon.file_path)
            .map_err(|e| format!("Failed reading icon asset {}: {e}", icon.file_path))?;
        let preview = icon.preview_data_url.clone().unwrap_or_default();
        let spec = CatalogItemSpec {
            id: icon.id,
            provider_id: icon.provider_id,
            collection_id: icon.collection_ids.first().cloned(),
            name: icon.display_name,
            license_name: "User-Owned".to_string(),
            attribution: icon
                .attribution
                .unwrap_or_else(|| "User-owned local icon".to_string()),
            preview_data_url: icon.preview_data_url,
            is_online: false,
            source_format: icon.source_format,
            hue: None,
            saturation: None,
            lightness: None,
        };
        Ok((ico_bytes, preview, spec))
    }
}

pub struct FolderIcoLegacyProvider;

impl IconCatalogProvider for FolderIcoLegacyProvider {
    fn id(&self) -> &str {
        "folderico-catalog"
    }

    fn list_collections(
        &self,
        _store: &StorageStore,
        _settings: &LibrarySettings,
    ) -> Result<Vec<CatalogCollectionSpec>, String> {
        Ok(Vec::new())
    }

    fn list_items(
        &self,
        _store: &StorageStore,
        _collection_id: Option<&str>,
        _search: Option<&str>,
        _settings: &LibrarySettings,
    ) -> Result<Vec<CatalogItemSpec>, String> {
        Err(PROVIDER_DISABLED_MSG.to_string())
    }

    fn resolve_ico_bytes(
        &self,
        _store: &StorageStore,
        _item_id: &str,
        _settings: &LibrarySettings,
    ) -> Result<(Vec<u8>, String, CatalogItemSpec), String> {
        Err(PROVIDER_DISABLED_MSG.to_string())
    }
}

#[derive(Debug, Clone)]
pub struct HttpCatalogConfig {
    pub provider_id: String,
    pub catalog_url: String,
    pub license_name: String,
    pub policy: DownloadPolicy,
}

#[derive(Debug, Deserialize)]
struct RemoteCatalogPayload {
    #[serde(default)]
    items: Vec<RemoteCatalogEntry>,
}

#[derive(Debug, Deserialize)]
struct RemoteCatalogEntry {
    id: String,
    name: String,
    image_url: String,
    #[serde(default)]
    attribution: Option<String>,
    #[serde(default)]
    collection_id: Option<String>,
}

pub fn browse_catalog_with_store(
    store: &StorageStore,
    provider_filter: Option<&str>,
    collection_id: Option<&str>,
    search: Option<&str>,
) -> Result<CatalogBrowseResponse, String> {
    let providers = store.list_providers()?;
    let settings = store.get_library_settings()?;

    let mut collections = Vec::new();
    let mut items = Vec::new();
    let mut notices = Vec::new();

    if settings.disable_all_online_providers {
        notices.push(
            "Online icon catalog requests are disabled in Library Settings (100% offline mode)."
                .to_string(),
        );
    }

    for rec in &providers {
        if !rec.is_verified {
            notices.push(format!(
                "{}: {} ({})",
                rec.name, PROVIDER_DISABLED_MSG, rec.license_name
            ));
            continue;
        }
        if !rec.enabled || rec.hidden {
            continue;
        }
        if let Some(filter) = provider_filter
            && !filter.trim().is_empty()
            && rec.id != filter
        {
            continue;
        }
        if rec.is_online
            && (settings.disable_all_online_providers || settings.hide_online_collections)
        {
            continue;
        }

        if rec.id == "builtin-presets" {
            let p = BuiltinPresetsProvider;
            collections.extend(p.list_collections(store, &settings)?);
            items.extend(p.list_items(store, collection_id, search, &settings)?);
        }
    }

    Ok(CatalogBrowseResponse {
        providers,
        collections,
        items,
        notices,
    })
}

pub fn save_catalog_item_to_library(
    store: &StorageStore,
    provider_id: &str,
    item_id: &str,
    collection_id: Option<String>,
    display_name: Option<String>,
) -> Result<SavedIconOutcome, String> {
    let settings = store.get_library_settings()?;
    let provider_rec = store
        .list_providers()?
        .into_iter()
        .find(|p| p.id == provider_id)
        .ok_or_else(|| format!("Unknown icon provider '{provider_id}'"))?;

    if !provider_rec.is_verified {
        return Err(PROVIDER_DISABLED_MSG.to_string());
    }
    if !provider_rec.enabled {
        return Err(format!(
            "Provider '{}' is currently disabled",
            provider_rec.name
        ));
    }
    if provider_rec.is_online && settings.disable_all_online_providers {
        return Err("Online icon requests are disabled in Library Settings".to_string());
    }

    let (ico_bytes, preview_data_url, spec) = match provider_id {
        "builtin-presets" => BuiltinPresetsProvider.resolve_ico_bytes(store, item_id, &settings)?,
        "local-library" => LocalLibraryProvider.resolve_ico_bytes(store, item_id, &settings)?,
        "folderico-catalog" => {
            return FolderIcoLegacyProvider
                .resolve_ico_bytes(store, item_id, &settings)
                .map(|_| unreachable!());
        }
        _ => {
            return Err(format!(
                "Provider '{provider_id}' does not support direct asset fetch"
            ));
        }
    };

    let chosen_name = display_name
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(spec.name);

    store.save_icon_to_library(SaveIconInput {
        display_name: chosen_name,
        ico_bytes,
        legacy_preserved_path: None,
        source_type: spec.source_format,
        provider_id: provider_id.to_string(),
        source_sha256: None,
        original_filename: Some(format!("{item_id}.ico")),
        attribution: Some(spec.attribution),
        preview_data_url: Some(preview_data_url),
        variant_count: 4,
        max_dimension: 256,
        preserved_original_ico: false,
        source_format: "ico".to_string(),
        collection_id,
        skip_if_duplicate: false,
        design_json: None,
    })
}

pub fn fetch_authorized_online_catalog(
    store: &StorageStore,
    config: &HttpCatalogConfig,
    settings: &LibrarySettings,
) -> Result<(CatalogBrowseResponse, bool), String> {
    if settings.disable_all_online_providers {
        return Err("Online icon catalog requests are disabled in Library Settings".to_string());
    }
    if settings.hide_online_collections {
        return Ok((
            CatalogBrowseResponse {
                providers: store.list_providers()?,
                collections: Vec::new(),
                items: Vec::new(),
                notices: vec!["Online collections are hidden in Library Settings.".to_string()],
            },
            false,
        ));
    }

    fs::create_dir_all(store.paths.cache_dir())
        .map_err(|e| format!("Failed creating cache directory: {e}"))?;
    let cache_key = sha256_hex(config.catalog_url.as_bytes());
    let cache_file = store.paths.cache_dir().join(format!(
        "provider_{}_{}.json",
        config.provider_id,
        &cache_key[..16]
    ));

    if cache_file.exists()
        && let Ok(cached_str) = fs::read_to_string(&cache_file)
        && let Ok(cached) = serde_json::from_str::<CatalogBrowseResponse>(&cached_str)
    {
        return Ok((cached, true));
    }

    let raw = download_remote_bytes(&config.catalog_url, &config.policy)?;
    let parsed: RemoteCatalogPayload =
        serde_json::from_slice(&raw).map_err(|e| format!("Invalid remote catalog JSON: {e}"))?;

    let items: Vec<CatalogItemSpec> = parsed
        .items
        .into_iter()
        .map(|entry| CatalogItemSpec {
            id: entry.id,
            provider_id: config.provider_id.clone(),
            collection_id: entry.collection_id,
            name: entry.name,
            license_name: config.license_name.clone(),
            attribution: entry
                .attribution
                .unwrap_or_else(|| config.license_name.clone()),
            preview_data_url: Some(entry.image_url),
            is_online: true,
            source_format: "online".to_string(),
            hue: None,
            saturation: None,
            lightness: None,
        })
        .collect();

    let response = CatalogBrowseResponse {
        providers: store.list_providers()?,
        collections: Vec::new(),
        items,
        notices: Vec::new(),
    };
    if let Ok(json) = serde_json::to_string(&response) {
        let _ = fs::write(&cache_file, json);
    }

    Ok((response, false))
}

pub fn save_authorized_online_item_to_library(
    store: &StorageStore,
    config: &HttpCatalogConfig,
    settings: &LibrarySettings,
    item_id: &str,
    image_url: &str,
    display_name: &str,
    attribution: &str,
) -> Result<SavedIconOutcome, String> {
    if settings.disable_all_online_providers {
        return Err("Online icon downloads are disabled in Library Settings".to_string());
    }
    store.ensure_provider_registered(
        &config.provider_id,
        &config.provider_id,
        "online",
        true,
        true,
        &config.license_name,
        Some(attribution),
    )?;
    if let Some(rec) = store
        .list_providers()?
        .into_iter()
        .find(|p| p.id == config.provider_id)
        && !rec.enabled
    {
        return Err(format!("Provider '{}' is currently disabled", rec.name));
    }
    let rgba = download_remote_image_checked(image_url, &config.policy)?;
    let ico_bytes = convert_downloaded_rgba_to_ico_bytes(rgba.clone())?;
    let preview_data_url = encode_png_data_url(&rgba)?;

    store.save_icon_to_library(SaveIconInput {
        display_name: display_name.to_string(),
        ico_bytes,
        legacy_preserved_path: None,
        source_type: "online".to_string(),
        provider_id: config.provider_id.clone(),
        source_sha256: None,
        original_filename: Some(format!("{item_id}.ico")),
        attribution: Some(format!("{attribution} ({})", config.license_name)),
        preview_data_url: Some(preview_data_url),
        variant_count: 4,
        max_dimension: 256,
        preserved_original_ico: false,
        source_format: "png".to_string(),
        collection_id: None,
        skip_if_duplicate: false,
        design_json: None,
    })
}

fn dir_stats_excluding(dir: &Path, preserve_keys: &HashSet<String>) -> (usize, u64) {
    let mut files = 0usize;
    let mut bytes = 0u64;
    let Ok(entries) = fs::read_dir(dir) else {
        return (0, 0);
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            let (f, b) = dir_stats_excluding(&p, preserve_keys);
            files += f;
            bytes += b;
        } else if let Ok(m) = entry.metadata() {
            let key = canonical_folder_key(&p.to_string_lossy());
            if preserve_keys.contains(&key) {
                continue;
            }
            files += 1;
            bytes += m.len();
        }
    }
    (files, bytes)
}

fn dir_stats(dir: &Path) -> (usize, u64) {
    dir_stats_excluding(dir, &HashSet::new())
}

fn disposable_cache_targets(paths: &AppPaths) -> [PathBuf; 3] {
    [
        paths.cache_dir(),
        paths.legacy_root.join("cache"),
        paths.legacy_downloaded_gallery_dir(),
    ]
}

fn active_history_icon_keys(store: &StorageStore) -> HashSet<String> {
    let mut keys = HashSet::new();
    let Ok(conn) = store.connect() else {
        return keys;
    };
    let Ok(mut stmt) = conn.prepare(
        "
        SELECT DISTINCT val FROM (
            SELECT target_icon AS val FROM operations WHERE stack_state IN ('undo', 'redo') OR status = 'in_progress'
            UNION
            SELECT applied_icon AS val FROM operation_items
            UNION
            SELECT original_icon_resource AS val FROM operation_items
        ) WHERE val IS NOT NULL
        ",
    ) else {
        return keys;
    };
    if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
        for raw in rows.flatten() {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                keys.insert(canonical_folder_key(trimmed));
            }
        }
    }
    keys
}

fn clear_dir_preserving(
    dir: &Path,
    preserve_keys: &HashSet<String>,
) -> Result<(usize, u64, bool), String> {
    let mut files = 0usize;
    let mut bytes = 0u64;
    let mut has_preserved = false;
    let entries = fs::read_dir(dir)
        .map_err(|e| format!("Failed reading disposable cache {}: {e}", dir.display()))?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            let (f, b, child_preserved) = clear_dir_preserving(&p, preserve_keys)?;
            files += f;
            bytes += b;
            if child_preserved {
                has_preserved = true;
            } else {
                let _ = fs::remove_dir(&p);
            }
        } else {
            let key = canonical_folder_key(&p.to_string_lossy());
            if preserve_keys.contains(&key) {
                has_preserved = true;
                continue;
            }
            let len = entry.metadata().map(|m| m.len()).unwrap_or(0);
            fs::remove_file(&p)
                .map_err(|e| format!("Failed removing cache file {}: {e}", p.display()))?;
            files += 1;
            bytes += len;
        }
    }
    Ok((files, bytes, has_preserved))
}

pub fn get_disposable_cache_stats_with_paths(paths: &AppPaths) -> CacheClearReport {
    let empty = HashSet::new();
    let mut cached_files = 0usize;
    let mut cached_bytes = 0u64;

    for target in disposable_cache_targets(paths) {
        if target.exists() {
            let (f, b) = dir_stats_excluding(&target, &empty);
            cached_files += f;
            cached_bytes += b;
        }
    }
    let (preserved_library_assets, _) = dir_stats(&paths.library_assets_dir());

    CacheClearReport {
        removed_bytes: cached_bytes,
        removed_files: cached_files,
        preserved_library_assets,
    }
}

pub fn get_disposable_cache_stats_with_store(
    store: &StorageStore,
) -> Result<CacheClearReport, String> {
    let preserve_keys = active_history_icon_keys(store);
    let mut cached_files = 0usize;
    let mut cached_bytes = 0u64;

    for target in disposable_cache_targets(&store.paths) {
        if target.exists() {
            let (f, b) = dir_stats_excluding(&target, &preserve_keys);
            cached_files += f;
            cached_bytes += b;
        }
    }
    let (preserved_library_assets, _) = dir_stats(&store.paths.library_assets_dir());

    Ok(CacheClearReport {
        removed_bytes: cached_bytes,
        removed_files: cached_files,
        preserved_library_assets,
    })
}

pub fn clear_disposable_cache_with_paths(paths: &AppPaths) -> Result<CacheClearReport, String> {
    clear_disposable_cache_internal(paths, &HashSet::new())
}

pub fn clear_disposable_cache_with_store(store: &StorageStore) -> Result<CacheClearReport, String> {
    let preserve_keys = active_history_icon_keys(store);
    clear_disposable_cache_internal(&store.paths, &preserve_keys)
}

fn clear_disposable_cache_internal(
    paths: &AppPaths,
    preserve_keys: &HashSet<String>,
) -> Result<CacheClearReport, String> {
    let mut removed_files = 0usize;
    let mut removed_bytes = 0u64;

    for target in disposable_cache_targets(paths) {
        if target.exists() {
            let (f, b, has_preserved) = clear_dir_preserving(&target, preserve_keys)?;
            removed_files += f;
            removed_bytes += b;
            if !has_preserved {
                let _ = fs::remove_dir_all(&target);
            }
        }
    }
    fs::create_dir_all(paths.cache_dir())
        .map_err(|e| format!("Failed recreating cache directory: {e}"))?;

    let (preserved_library_assets, _) = dir_stats(&paths.library_assets_dir());

    Ok(CacheClearReport {
        removed_bytes,
        removed_files,
        preserved_library_assets,
    })
}

fn friendly_legacy_name(path: &Path) -> String {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Legacy Icon")
        .trim();
    if stem.is_empty() {
        "Legacy Icon".to_string()
    } else {
        stem.replace(['_', '-'], " ")
    }
}

pub fn discover_legacy_icons_with_store(
    store: &StorageStore,
) -> Result<LegacyDiscoveryReport, String> {
    let existing = store.query_library_icons(&LibraryQuery::default())?;
    let registered_paths: HashSet<String> = existing
        .iter()
        .map(|i| canonical_folder_key(&i.file_path))
        .collect();

    let buckets = [
        (
            store.paths.icons_dir(),
            "data_icons",
            "legacy_generated",
            "builtin-presets",
            "Locally generated FolderPainter color icon",
            true,
        ),
        (
            store.paths.custom_icons_dir(),
            "data_custom_icons",
            "legacy_imported",
            "local-library",
            "Locally imported user icon",
            true,
        ),
        (
            store.paths.designed_icons_dir(),
            "data_designed_icons",
            "legacy_designed",
            "local-library",
            "Locally designed Icon Studio icon",
            true,
        ),
        (
            store.paths.legacy_icons_dir(),
            "legacy_icons",
            "legacy_generated",
            "builtin-presets",
            "Legacy generated color icon (preserved in original location)",
            true,
        ),
        (
            store.paths.legacy_custom_icons_dir(),
            "legacy_custom_icons",
            "legacy_imported",
            "local-library",
            "Legacy user-imported icon (preserved in original location)",
            true,
        ),
        (
            store.paths.legacy_root.join("library_icons"),
            "legacy_library_cache",
            "legacy_cached",
            "folderico-catalog",
            "Legacy downloaded catalog icon (license unverified; kept in original location for existing folders)",
            false,
        ),
    ];

    let mut seen_dirs: HashSet<String> = HashSet::new();
    let mut items = Vec::new();
    let mut already_in_library_count = 0usize;
    let mut eligible_new_count = 0usize;
    let mut unverified_cache_count = 0usize;

    for (dir, bucket, source_type, provider_id, attribution, license_verified) in buckets {
        if !dir.is_dir() || attributes::is_reparse_point_or_symlink(&dir) {
            continue;
        }
        let dir_key = canonical_folder_key(&dir.to_string_lossy());
        if !seen_dirs.insert(dir_key) {
            continue;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        let mut files: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file() && !attributes::is_reparse_point_or_symlink(p))
            .collect();
        files.sort();

        for file in files {
            let Ok(meta) = inspect_import_candidate(&file) else {
                continue;
            };
            if meta.detected_format != "ico" {
                continue;
            }
            let file_str = file.to_string_lossy().into_owned();
            let already_in_library = registered_paths.contains(&canonical_folder_key(&file_str));
            if already_in_library {
                already_in_library_count += 1;
            } else {
                eligible_new_count += 1;
            }
            if !license_verified {
                unverified_cache_count += 1;
            }
            let file_name = file
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("icon.ico")
                .to_string();
            items.push(LegacyDiscoveredItem {
                file_path: file_str,
                file_name,
                display_name: friendly_legacy_name(&file),
                source_bucket: bucket.to_string(),
                source_type: source_type.to_string(),
                provider_id: provider_id.to_string(),
                attribution: attribution.to_string(),
                license_verified,
                already_in_library,
                byte_size: meta.byte_size,
                variant_count: meta.variant_count,
                preview_data_url: Some(meta.preview_data_url),
            });
        }
    }

    Ok(LegacyDiscoveryReport {
        total_found: items.len(),
        already_in_library_count,
        eligible_new_count,
        unverified_cache_count,
        items,
    })
}

pub fn import_legacy_icons_with_store(
    store: &StorageStore,
    selected_paths: Option<&[String]>,
) -> Result<LegacyImportResult, String> {
    let report = discover_legacy_icons_with_store(store)?;
    let filter_keys: Option<HashSet<String>> =
        selected_paths.map(|list| list.iter().map(|s| canonical_folder_key(s)).collect());

    let mut imported_count = 0usize;
    let mut already_present_count = 0usize;
    let mut skipped_invalid_count = 0usize;
    let mut imported_ids = Vec::new();

    for item in report.items {
        if let Some(ref keys) = filter_keys
            && !keys.contains(&canonical_folder_key(&item.file_path))
        {
            continue;
        }
        if item.already_in_library {
            already_present_count += 1;
            continue;
        }
        let path = PathBuf::from(&item.file_path);
        let Ok(meta) = inspect_import_candidate(&path) else {
            skipped_invalid_count += 1;
            continue;
        };
        let Ok(raw) = fs::read(&path) else {
            skipped_invalid_count += 1;
            continue;
        };

        let outcome = store.save_icon_to_library(SaveIconInput {
            display_name: item.display_name,
            ico_bytes: raw,
            legacy_preserved_path: Some(path),
            source_type: item.source_type,
            provider_id: item.provider_id,
            source_sha256: Some(meta.source_sha256),
            original_filename: Some(item.file_name),
            attribution: Some(item.attribution),
            preview_data_url: Some(meta.preview_data_url),
            variant_count: meta.variant_count,
            max_dimension: meta.width.max(meta.height).max(16),
            preserved_original_ico: true,
            source_format: "ico".to_string(),
            collection_id: None,
            skip_if_duplicate: false,
            design_json: None,
        })?;
        imported_count += 1;
        imported_ids.push(outcome.icon.id);
    }

    Ok(LegacyImportResult {
        imported_count,
        already_present_count,
        skipped_invalid_count,
        imported_ids,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::color_icons::encode_multi_res_ico;
    use crate::storage::library::LibraryQuery;
    use image::{ImageEncoder, Rgba, RgbaImage};
    use std::fs;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use tempfile::tempdir;

    fn build_sample_png_bytes(color: [u8; 4]) -> Vec<u8> {
        let mut buf = Vec::new();
        let img = RgbaImage::from_pixel(32, 32, Rgba(color));
        image::codecs::png::PngEncoder::new(&mut buf)
            .write_image(img.as_raw(), 32, 32, image::ExtendedColorType::Rgba8)
            .unwrap();
        buf
    }

    fn build_sample_ico_bytes(color: [u8; 4]) -> Vec<u8> {
        let img = RgbaImage::from_pixel(256, 256, Rgba(color));
        encode_multi_res_ico(&img).unwrap()
    }

    #[test]
    fn test_provider_abstraction_offline_online_policy_legacy_discovery_and_cache_safety() {
        let tmp = tempdir().unwrap();
        let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
        let store = StorageStore::open(paths.clone()).unwrap();

        // 1. Offline mode default works cleanly: built-in MIT presets available; FolderIco disabled
        let offline_browse = browse_catalog_with_store(&store, None, None, None).unwrap();
        assert!(!offline_browse.items.is_empty());
        assert!(
            offline_browse
                .items
                .iter()
                .all(|i| i.provider_id == "builtin-presets")
        );
        assert!(
            offline_browse
                .notices
                .iter()
                .any(|n| n.to_lowercase().contains("folderico"))
        );

        // Saving a built-in preset works offline without network
        let first_preset_id = offline_browse.items[0].id.clone();
        let saved_builtin =
            save_catalog_item_to_library(&store, "builtin-presets", &first_preset_id, None, None)
                .unwrap();
        assert_eq!(saved_builtin.icon.provider_id, "builtin-presets");
        assert!(std::path::Path::new(&saved_builtin.icon.file_path).is_file());

        // Setting hide_builtin_collections hides builtin items from catalog browse
        let mut settings = store.get_library_settings().unwrap();
        settings.hide_builtin_collections = true;
        store.save_library_settings(&settings).unwrap();
        let hidden_browse = browse_catalog_with_store(&store, None, None, None).unwrap();
        assert!(hidden_browse.items.is_empty());

        // 2. Mocked authorized HTTP online provider respects global offline lock vs enabled state
        let png_payload = build_sample_png_bytes([30, 180, 220, 255]);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = stop.clone();
        let png_clone = png_payload.clone();
        let server_handle = std::thread::spawn(move || {
            let catalog_json = format!(
                "{{\"items\":[{{\"id\":\"net-1\",\"name\":\"Ocean Crest\",\"image_url\":\"http://127.0.0.1:{}/icon.png\",\"attribution\":\"CC-BY Mock Studio\"}}]}}",
                port
            );
            for stream in listener.incoming() {
                if stop_flag.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(mut stream) = stream else {
                    break;
                };
                let mut buf = [0u8; 2048];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                if req.starts_with("GET /catalog.json") {
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        catalog_json.len(),
                        catalog_json
                    );
                    let _ = stream.write_all(resp.as_bytes());
                } else if req.starts_with("GET /icon.png") {
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        png_clone.len()
                    );
                    let _ = stream.write_all(hdr.as_bytes());
                    let _ = stream.write_all(&png_clone);
                }
            }
        });

        let cfg = HttpCatalogConfig {
            provider_id: "mock-online".to_string(),
            catalog_url: format!("http://127.0.0.1:{port}/catalog.json"),
            license_name: "CC-BY-4.0".to_string(),
            policy: DownloadPolicy {
                require_https: false,
                block_private_ips: false,
                allowed_hosts: vec!["127.0.0.1".to_string()],
                max_redirects: 2,
                max_bytes: 2 * 1024 * 1024,
                timeout: std::time::Duration::from_secs(5),
            },
        };

        // Must be rejected while disable_all_online_providers == true
        assert!(fetch_authorized_online_catalog(&store, &cfg, &settings).is_err());

        // Enable online requests and verify online fetch + disposable cache + save to library
        settings.disable_all_online_providers = false;
        settings.hide_online_collections = false;
        let (online_cat, from_cache) =
            fetch_authorized_online_catalog(&store, &cfg, &settings).unwrap();
        assert!(!from_cache);
        assert_eq!(online_cat.items.len(), 1);

        let saved_net = save_authorized_online_item_to_library(
            &store,
            &cfg,
            &settings,
            "net-1",
            &format!("http://127.0.0.1:{port}/icon.png"),
            "Ocean Crest",
            "CC-BY Mock Studio",
        )
        .unwrap();

        stop.store(true, Ordering::Relaxed);
        let _ = std::net::TcpStream::connect(("127.0.0.1", port));
        let _ = server_handle.join();

        // Clearing disposable cache must wipe cache_dir files WITHOUT deleting durable library assets
        let cache_probe = paths.cache_dir().join("temp_preview.json");
        fs::create_dir_all(paths.cache_dir()).unwrap();
        fs::write(&cache_probe, b"{}").unwrap();
        let clear_res = clear_disposable_cache_with_paths(&paths).unwrap();
        assert!(clear_res.removed_files >= 1);
        assert!(!cache_probe.exists());
        assert!(std::path::Path::new(&saved_net.icon.file_path).is_file());

        // 3. Non-destructive legacy discovery preserves paths and flags unverified library_icons cache
        fs::create_dir_all(paths.legacy_custom_icons_dir()).unwrap();
        let legacy_user_ico = paths.legacy_custom_icons_dir().join("old_project.ico");
        fs::write(&legacy_user_ico, build_sample_ico_bytes([180, 90, 20, 255])).unwrap();

        let legacy_online_dir = paths.legacy_root.join("library_icons");
        fs::create_dir_all(&legacy_online_dir).unwrap();
        let legacy_cached_ico = legacy_online_dir.join("cached_123.ico");
        fs::write(
            &legacy_cached_ico,
            build_sample_ico_bytes([90, 40, 210, 255]),
        )
        .unwrap();

        let discovery = discover_legacy_icons_with_store(&store).unwrap();
        assert_eq!(discovery.eligible_new_count, 2);
        assert_eq!(discovery.unverified_cache_count, 1);
        assert!(discovery.items.iter().all(|item| {
            item.preview_data_url
                .as_deref()
                .is_some_and(|u| u.starts_with("data:image/png;base64,"))
        }));
        assert!(
            !store
                .get_library_settings()
                .unwrap()
                .hide_legacy_discovery_banner
        );

        let import_res = import_legacy_icons_with_store(&store, None).unwrap();
        assert_eq!(import_res.imported_count, 2);
        assert!(legacy_user_ico.is_file());
        assert!(legacy_cached_ico.is_file());

        // Idempotent rerun skips already-registered legacy icons cleanly
        let second_run = import_legacy_icons_with_store(&store, None).unwrap();
        assert_eq!(second_run.imported_count, 0);
        assert_eq!(second_run.already_present_count, 2);

        let all_icons = store.query_library_icons(&LibraryQuery::default()).unwrap();
        let migrated_user = all_icons
            .iter()
            .find(|i| i.file_path == legacy_user_ico.to_string_lossy())
            .expect("legacy path must be preserved verbatim");
        assert!(migrated_user.is_legacy_preserved);
        let migrated_cached = all_icons
            .iter()
            .find(|i| i.file_path == legacy_cached_ico.to_string_lossy())
            .expect("legacy cached path must be preserved verbatim");
        assert_eq!(migrated_cached.provider_id, "folderico-catalog");
        assert!(
            migrated_cached
                .attribution
                .as_deref()
                .unwrap_or("")
                .to_lowercase()
                .contains("unverified")
        );
    }

    #[test]
    fn test_get_disposable_cache_stats_non_destructive() {
        let tmp = tempdir().unwrap();
        let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
        paths.ensure_layout().unwrap();

        let cache_file = paths.cache_dir().join("preview.bin");
        fs::write(&cache_file, vec![1u8; 512]).unwrap();
        let lib_file = paths.library_assets_dir().join("keep.ico");
        fs::write(&lib_file, vec![2u8; 1024]).unwrap();

        let stats = get_disposable_cache_stats_with_paths(&paths);
        assert_eq!(stats.removed_files, 1);
        assert_eq!(stats.removed_bytes, 512);
        assert_eq!(stats.preserved_library_assets, 1);
        assert!(cache_file.is_file(), "stats check must not delete cache");
        assert!(lib_file.is_file());
    }

    #[test]
    fn test_gallery_cache_included_in_stats_and_disposal_cleans_unreferenced_only() {
        let tmp = tempdir().unwrap();
        let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
        let store = StorageStore::open(paths.clone()).unwrap();

        let legacy_gallery_dir = paths.legacy_downloaded_gallery_dir();
        fs::create_dir_all(&legacy_gallery_dir).unwrap();
        let unref_old = legacy_gallery_dir.join("lib_old.ico");
        fs::write(&unref_old, vec![7u8; 256]).unwrap();

        let stats = get_disposable_cache_stats_with_paths(&paths);
        assert_eq!(stats.removed_files, 1);
        assert_eq!(stats.removed_bytes, 256);

        let gallery_dir = paths.gallery_icons_cache_dir();
        fs::create_dir_all(&gallery_dir).unwrap();
        let keep_used = gallery_dir.join("used_in_history.ico");
        let drop_unused = gallery_dir.join("unused_cached.ico");
        fs::write(&keep_used, vec![1u8; 128]).unwrap();
        fs::write(&drop_unused, vec![2u8; 64]).unwrap();

        let target_folder = tmp.path().join("TargetFolder");
        fs::create_dir_all(&target_folder).unwrap();
        let keep_str = keep_used.to_string_lossy().into_owned();
        let handle = store
            .begin_operation(
                "apply",
                &target_folder.to_string_lossy(),
                "TargetFolder",
                Some(&keep_str),
                false,
                None,
                &[crate::storage::db::NewOperationItem {
                    folder_path: target_folder.to_string_lossy().into_owned(),
                    applied_icon: Some(keep_str.clone()),
                    ..Default::default()
                }],
            )
            .unwrap();
        store
            .update_items_batch(&[(handle.item_ids[0], "applied", None, None)])
            .unwrap();
        store
            .finalize_operation(&handle.operation_id, "completed", true, 1, 0, 0, 0, None)
            .unwrap();

        let store_stats = get_disposable_cache_stats_with_store(&store).unwrap();
        assert_eq!(store_stats.removed_files, 2);

        let cleared = clear_disposable_cache_with_store(&store).unwrap();
        assert_eq!(cleared.removed_files, 2);
        assert!(!unref_old.exists());
        assert!(!drop_unused.exists());
        assert!(
            keep_used.is_file(),
            "History-referenced gallery .ico must survive cache clear"
        );
    }
}
