use super::*;
use crate::commands::builtin_packs::compose_pack_preview_grid;
use crate::commands::icon_convert::validate_ico_container;
use crate::storage::db::StorageStore;
use crate::storage::library::{LibraryIconView, LibraryQuery, sha256_hex};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Cursor, Write};
use std::path::PathBuf;
use tempfile::NamedTempFile;
use zip::CompressionMethod;
use zip::write::{SimpleFileOptions, ZipWriter};

pub(crate) const PERSONAL_COMMUNITY_SOURCE: &str = "personal_community_testing";
const PERSONAL_NO_EXPORT_PREFIX: &str = "community_personal_test_no_pack_v1:";

#[cfg(feature = "personal-community-testing")]
pub(crate) fn personal_no_export_key(sha: &str) -> String {
    format!("{PERSONAL_NO_EXPORT_PREFIX}{sha}")
}

fn block_personal_community_export(
    store: &StorageStore,
    selected: &[LibraryIconView],
) -> Result<(), String> {
    if selected.iter().any(|icon| {
        icon.source_type == PERSONAL_COMMUNITY_SOURCE
            || icon.provider_id.starts_with("community-personal:")
    }) {
        return Err("Personal-test community icons cannot be exported in a folder pack.".into());
    }
    // Refuse byte-identical aliases as well as marked icon rows. This
    // applies in all builds and from both the native export and CLI.
    let conn = store.connect()?;
    let mut stmt = conn
        .prepare("SELECT substr(key, ?1) FROM app_meta WHERE key GLOB ?2 AND value = '1'")
        .map_err(|e| format!("Couldn’t review pack export eligibility: {e}"))?;
    let hashes = stmt
        .query_map(
            rusqlite::params![
                (PERSONAL_NO_EXPORT_PREFIX.len() + 1) as i64,
                format!("{PERSONAL_NO_EXPORT_PREFIX}*")
            ],
            |row| row.get::<_, String>(0),
        )
        .map_err(|e| format!("Couldn’t review pack export eligibility: {e}"))?
        .collect::<Result<HashSet<_>, _>>()
        .map_err(|e| format!("Couldn’t read pack export restrictions: {e}"))?;
    if selected.iter().any(|icon| hashes.contains(&icon.sha256)) {
        return Err("Personal-test community artwork cannot be exported in a folder pack.".into());
    }
    Ok(())
}

pub fn inspect_export_with_store(
    store: &StorageStore,
    collection_id: Option<&str>,
    icon_ids: &[String],
    include_entire_library: bool,
) -> Result<PackExportInspection, String> {
    let icons = resolve_export_icons(store, collection_id, icon_ids, include_entire_library)?;
    let mut unique_shas = HashSet::new();
    let mut estimated_asset_bytes = 0u64;
    let mut verified_mit_isc_count = 0usize;
    let mut pack_reexport_count = 0usize;
    let mut user_imported_count = 0usize;
    let mut unverified_legacy_count = 0usize;

    for icon in &icons {
        if unique_shas.insert(icon.sha256.clone()) {
            estimated_asset_bytes += icon.byte_size;
        }
        if icon.provider_id == "folderico-catalog"
            || icon.provider_id == "upstream-github-gallery"
            || icon.source_type == "legacy_cached"
        {
            unverified_legacy_count += 1;
        } else if icon.provider_id == "builtin-presets"
            || icon.source_type == "generated_preset"
            || icon.source_type == "generated_color"
        {
            verified_mit_isc_count += 1;
        } else if icon.provider_id.starts_with("pack:") {
            pack_reexport_count += 1;
        } else {
            user_imported_count += 1;
        }
    }

    let mut warnings = Vec::new();
    if unverified_legacy_count > 0 {
        warnings.push(format!(
            "{unverified_legacy_count} icon(s) come from unverified remote or legacy sources whose redistribution permission is pending or unknown. Do not redistribute unless you hold explicit rights."
        ));
    }
    if user_imported_count > 0 {
        warnings.push(format!(
            "{user_imported_count} imported or user-created icon(s) do not carry an explicit third-party redistribution clearance in FolderPainter. Confirm you have permission to share them under your chosen pack license."
        ));
    }
    if pack_reexport_count > 0 {
        warnings.push(format!(
            "{pack_reexport_count} icon(s) originate from previously installed packs; check their upstream attribution and license compatibility before re-packaging."
        ));
    }

    let requires_license_acknowledgment =
        unverified_legacy_count > 0 || user_imported_count > 0 || pack_reexport_count > 0;

    Ok(PackExportInspection {
        total_icons: icons.len(),
        unique_asset_count: unique_shas.len(),
        estimated_asset_bytes,
        verified_mit_isc_count,
        pack_reexport_count,
        user_imported_count,
        unverified_legacy_count,
        requires_license_acknowledgment,
        warnings,
    })
}

fn resolve_export_icons(
    store: &StorageStore,
    collection_id: Option<&str>,
    icon_ids: &[String],
    include_entire_library: bool,
) -> Result<Vec<crate::storage::library::LibraryIconView>, String> {
    let mut selected = if let Some(cid) = collection_id.filter(|s| !s.trim().is_empty()) {
        store.query_library_icons(&LibraryQuery {
            collection_id: Some(cid.trim().to_string()),
            sort_by: Some("name".to_string()),
            ..Default::default()
        })?
    } else if !icon_ids.is_empty() {
        let mut list = Vec::with_capacity(icon_ids.len());
        let mut seen = HashSet::new();
        for id in icon_ids {
            if !seen.insert(id) {
                continue;
            }
            if let Some(icon) = store.get_library_icon(id)? {
                list.push(icon);
            }
        }
        list
    } else if include_entire_library {
        store.query_library_icons(&LibraryQuery {
            sort_by: Some("name".to_string()),
            ..Default::default()
        })?
    } else {
        return Err("Select a collection, specific icons, or entire library to export".to_string());
    };

    if selected.is_empty() {
        return Err("No eligible icons found for export".to_string());
    }
    if selected.len() > MAX_PACK_ICONS {
        return Err(format!(
            "Export selection has {} icons, exceeding single-pack limit ({MAX_PACK_ICONS})",
            selected.len()
        ));
    }
    block_personal_community_export(store, &selected)?;
    selected.sort_by_key(|a| a.display_name.to_lowercase());
    Ok(selected)
}

fn build_export_license_text(options: &PackExportOptions) -> String {
    format!(
        "Pack: {} ({})\nVersion: {}\nAuthor: {}\nLicense: {}\nAttribution: {}\n\nExported with FolderPainter. Contributors and pack authors are responsible for ensuring they hold redistribution rights for all bundled icons.\n",
        options.name.trim(),
        options.pack_id.trim(),
        options.version.trim(),
        options.author_name.trim(),
        options.license_id.trim(),
        options.attribution.trim(),
    )
}

pub fn export_pack_with_store(
    store: &StorageStore,
    options: &PackExportOptions,
) -> Result<PackExportReport, String> {
    let (bytes, report) = build_export_pack_bytes(
        store,
        options,
        |icon| {
            fs::read(&icon.file_path).map_err(|e| {
                format!(
                    "Cannot export missing or unreadable icon asset '{}': {e}",
                    icon.file_path
                )
            })
        },
        "",
    )?;
    let out_path = PathBuf::from(options.output_path.trim());
    let parent = out_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)
        .map_err(|e| format!("Failed creating output directory {}: {e}", parent.display()))?;
    let mut tmp = NamedTempFile::new_in(parent)
        .map_err(|e| format!("Failed creating temporary archive: {e}"))?;
    tmp.write_all(&bytes)
        .map_err(|e| format!("Failed writing pack data: {e}"))?;
    tmp.as_file()
        .sync_all()
        .map_err(|e| format!("Failed flushing exported archive: {e}"))?;
    tmp.persist(&out_path)
        .map_err(|e| format!("Failed saving {}: {}", out_path.display(), e.error))?;
    Ok(report)
}

pub(crate) fn build_export_pack_bytes(
    store: &StorageStore,
    options: &PackExportOptions,
    mut read_selected_asset: impl FnMut(&LibraryIconView) -> Result<Vec<u8>, String>,
    additional_notices: &str,
) -> Result<(Vec<u8>, PackExportReport), String> {
    let pack_id = options.pack_id.trim();
    if !is_valid_slug(pack_id) {
        return Err(format!(
            "Invalid pack ID '{pack_id}': use lowercase alphanumeric segments with '-', '_' or '.'"
        ));
    }
    if options.name.trim().is_empty()
        || options.version.trim().is_empty()
        || options.author_name.trim().is_empty()
        || options.license_id.trim().is_empty()
        || options.attribution.trim().is_empty()
    {
        return Err(
            "Pack name, version, author name, license ID, and attribution are required".to_string(),
        );
    }
    validate_optional_http_url("author_url", options.author_url.as_deref())?;
    validate_optional_http_url("homepage", options.homepage.as_deref())?;

    let inspection = inspect_export_with_store(
        store,
        options.collection_id.as_deref(),
        &options.icon_ids,
        options.include_entire_library,
    )?;
    if inspection.requires_license_acknowledgment && !options.acknowledge_license_responsibility {
        return Err(
            "Selected icons include imported, legacy, or third-party assets. Confirm redistribution rights acknowledgment before exporting.".to_string(),
        );
    }

    let icons = resolve_export_icons(
        store,
        options.collection_id.as_deref(),
        &options.icon_ids,
        options.include_entire_library,
    )?;

    let export_col_name = if let Some(ref cid) = options.collection_id {
        store
            .list_collections()?
            .into_iter()
            .find(|c| c.id == *cid)
            .map(|c| c.name)
            .unwrap_or_else(|| options.name.trim().to_string())
    } else {
        options.name.trim().to_string()
    };
    let col_slug = sanitize_slug(&export_col_name);

    let mut used_icon_ids: HashSet<String> = HashSet::new();
    let mut used_asset_paths: HashMap<String, String> = HashMap::new();
    let mut used_filenames: HashSet<String> = HashSet::new();
    let mut zip_assets: Vec<(String, Vec<u8>)> = Vec::new();
    let mut manifest_icons: Vec<PackIconEntry> = Vec::with_capacity(icons.len());
    let mut preview_canvases = Vec::new();

    for icon in &icons {
        let raw_ico = read_selected_asset(icon)?;
        let (_, _, rgba) = validate_ico_container(&raw_ico).map_err(|e| {
            format!(
                "Icon '{}' ({}) is not a valid ICO binary: {e}",
                icon.display_name, icon.file_path
            )
        })?;
        if preview_canvases.len() < 6 {
            preview_canvases.push(rgba);
        }
        let actual_sha = sha256_hex(&raw_ico);

        let mut base_slug = sanitize_slug(&icon.display_name);
        let mut icon_slug = base_slug.clone();
        let mut suffix = 2usize;
        while !used_icon_ids.insert(icon_slug.clone()) {
            icon_slug = format!("{base_slug}-{suffix}");
            suffix += 1;
        }

        let archive_path = if let Some(existing_path) = used_asset_paths.get(&actual_sha) {
            existing_path.clone()
        } else {
            let mut file_slug = base_slug.clone();
            let mut fsuffix = 2usize;
            while !used_filenames.insert(file_slug.clone()) {
                file_slug = format!("{base_slug}-{fsuffix}");
                fsuffix += 1;
            }
            base_slug = format!("icons/{file_slug}.ico");
            used_asset_paths.insert(actual_sha.clone(), base_slug.clone());
            zip_assets.push((base_slug.clone(), raw_ico));
            base_slug
        };

        manifest_icons.push(PackIconEntry {
            id: icon_slug,
            name: icon.display_name.clone(),
            path: archive_path,
            sha256: actual_sha,
            collection_ids: vec![col_slug.clone()],
            tags: Vec::new(),
            license: None,
            attribution: icon.attribution.clone(),
            preview: None,
        });
    }

    let preview_png = compose_pack_preview_grid(&preview_canvases)?;
    let mut license_text = build_export_license_text(options);
    license_text.push_str(additional_notices);

    let manifest = PackManifest {
        format_version: PACK_FORMAT_VERSION.to_string(),
        id: pack_id.to_string(),
        name: options.name.trim().to_string(),
        description: options.description.trim().to_string(),
        version: options.version.trim().to_string(),
        author: PackAuthor {
            name: options.author_name.trim().to_string(),
            url: options.author_url.clone().filter(|s| !s.trim().is_empty()),
            email: None,
        },
        license: PackLicense {
            id: options.license_id.trim().to_string(),
            text_file: Some("LICENSE".to_string()),
            attribution: options.attribution.trim().to_string(),
        },
        homepage: options.homepage.clone().filter(|s| !s.trim().is_empty()),
        preview: Some("preview.png".to_string()),
        tags: options
            .tags
            .iter()
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect(),
        collections: vec![PackCollectionSpec {
            id: col_slug,
            name: export_col_name,
            description: if options.description.trim().is_empty() {
                None
            } else {
                Some(options.description.trim().to_string())
            },
        }],
        icons: manifest_icons,
    };

    let manifest_bytes = serde_json::to_vec_pretty(&manifest)
        .map_err(|e| format!("Failed serializing exported manifest: {e}"))?;

    let mut buf = Cursor::new(Vec::new());
    {
        let mut zw = ZipWriter::new(&mut buf);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        zw.start_file("manifest.json", opts)
            .map_err(|e| format!("ZIP write error: {e}"))?;
        zw.write_all(&manifest_bytes)
            .map_err(|e| format!("ZIP write error: {e}"))?;

        zw.start_file("LICENSE", opts)
            .map_err(|e| format!("ZIP write error: {e}"))?;
        zw.write_all(license_text.as_bytes())
            .map_err(|e| format!("ZIP write error: {e}"))?;

        zw.start_file("preview.png", opts)
            .map_err(|e| format!("ZIP write error: {e}"))?;
        zw.write_all(&preview_png)
            .map_err(|e| format!("ZIP write error: {e}"))?;

        for (rel, bytes) in &zip_assets {
            zw.start_file(rel, opts)
                .map_err(|e| format!("ZIP write error for {rel}: {e}"))?;
            zw.write_all(bytes)
                .map_err(|e| format!("ZIP write error for {rel}: {e}"))?;
        }
        zw.finish()
            .map_err(|e| format!("Failed finalizing .folderpack archive: {e}"))?;
    }

    let archive_bytes = buf.into_inner();
    let pack_sha256 = sha256_hex(&archive_bytes);
    let report = PackExportReport {
        output_path: options.output_path.trim().into(),
        pack_id: manifest.id,
        version: manifest.version,
        icon_count: icons.len(),
        unique_asset_count: zip_assets.len(),
        pack_sha256,
        byte_size: archive_bytes.len() as u64,
        warnings: inspection.warnings,
    };
    Ok((archive_bytes, report))
}
