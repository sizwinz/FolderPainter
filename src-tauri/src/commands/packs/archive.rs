use super::*;
use crate::commands::builtin_packs::compose_pack_preview_grid;
use crate::commands::color_icons::encode_png_data_url;
use crate::commands::icon_convert::validate_ico_container;
use crate::storage::db::StorageStore;
use crate::storage::library::sha256_hex;
use image::ImageFormat;
use rusqlite::OptionalExtension;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Cursor, Read};
use std::path::Path;
use zip::ZipArchive;

pub(crate) struct ValidatedExtractedIcon {
    pub(crate) spec: PackIconEntry,
    pub(crate) ico_bytes: Vec<u8>,
    pub(crate) variant_count: u32,
    pub(crate) max_dimension: u32,
    pub(crate) preview_data_url: String,
}

pub(crate) struct ValidatedPackPayload {
    pub(crate) pack_sha256: String,
    pub(crate) manifest: PackManifest,
    pub(crate) license_text: Option<String>,
    pub(crate) preview_data_url: Option<String>,
    pub(crate) total_uncompressed_bytes: u64,
    pub(crate) warnings: Vec<String>,
    pub(crate) icons: Vec<ValidatedExtractedIcon>,
}

fn validate_archive_entry_path(raw: &str, is_dir: bool) -> Result<String, String> {
    if raw.is_empty() || raw.contains('\0') || raw.chars().any(|c| (c as u32) < 0x20) {
        return Err(format!("Unsafe control or empty archive path: '{raw}'"));
    }
    if raw.contains('\\') || raw.starts_with('/') {
        return Err(format!(
            "Unsafe backslash or absolute archive path rejected: '{raw}'"
        ));
    }
    let bytes = raw.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(format!(
            "Unsafe drive-prefixed archive path rejected: '{raw}'"
        ));
    }

    let trimmed = if is_dir {
        raw.trim_end_matches('/')
    } else {
        raw
    };
    if trimmed.is_empty() && is_dir {
        return Err("Empty archive directory path".to_string());
    }
    let parts: Vec<&str> = trimmed.split('/').collect();
    if parts
        .iter()
        .any(|p| p.is_empty() || *p == "." || *p == "..")
    {
        return Err(format!(
            "Path traversal or malformed path component rejected: '{raw}'"
        ));
    }
    Ok(parts.join("/"))
}

fn read_bounded_zip_entry<R: Read>(
    entry: &mut R,
    entry_limit: u64,
    remaining_total: &mut u64,
    entry_name: &str,
) -> Result<Vec<u8>, String> {
    let cap = entry_limit.min(*remaining_total);
    let mut out = Vec::new();
    entry
        .take(cap.saturating_add(1))
        .read_to_end(&mut out)
        .map_err(|e| format!("Failed reading archive entry '{entry_name}': {e}"))?;
    let read_len = out.len() as u64;
    if read_len > entry_limit {
        return Err(format!(
            "Archive entry '{entry_name}' exceeds maximum permitted size ({entry_limit} bytes)"
        ));
    }
    if read_len > *remaining_total {
        return Err(format!(
            "Archive uncompressed size exceeds maximum budget ({MAX_PACK_UNCOMPRESSED_BYTES} bytes)"
        ));
    }
    *remaining_total -= read_len;
    Ok(out)
}

fn per_entry_max_bytes(norm_path: &str) -> Result<u64, String> {
    let lower = norm_path.to_ascii_lowercase();
    if lower == "manifest.json" {
        return Ok(MAX_MANIFEST_BYTES);
    }
    if matches!(
        lower.as_str(),
        "license" | "license.txt" | "license.md" | "readme.md"
    ) {
        return Ok(MAX_LICENSE_BYTES);
    }
    if lower == "preview.png" || (lower.starts_with("previews/") && lower.ends_with(".png")) {
        return Ok(MAX_PREVIEW_BYTES);
    }
    if lower.starts_with("icons/") && lower.ends_with(".ico") {
        return Ok(MAX_PACK_ICO_BYTES);
    }
    Err(format!(
        "Disallowed or executable file type inside .folderpack archive: '{norm_path}'"
    ))
}

fn validate_png_preview(bytes: &[u8], label: &str) -> Result<String, String> {
    if (bytes.len() as u64) > MAX_PREVIEW_BYTES {
        return Err(format!("Preview image '{label}' exceeds size limit"));
    }
    let reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| format!("Invalid preview image '{label}': {e}"))?;
    if reader.format() != Some(ImageFormat::Png) {
        return Err(format!("Preview '{label}' must be a valid PNG image"));
    }
    let (w, h) = reader
        .into_dimensions()
        .map_err(|e| format!("Corrupted PNG header in '{label}': {e}"))?;
    if w == 0 || h == 0 || w > MAX_PREVIEW_DIMENSION || h > MAX_PREVIEW_DIMENSION {
        return Err(format!(
            "Preview PNG '{label}' dimensions ({w}x{h}) exceed safe bounds"
        ));
    }
    let img = image::load_from_memory_with_format(bytes, ImageFormat::Png)
        .map_err(|e| format!("Corrupted PNG payload in '{label}': {e}"))?
        .to_rgba8();
    encode_png_data_url(&img)
}

pub(crate) fn validate_and_extract_pack_bytes(
    raw_bytes: &[u8],
) -> Result<ValidatedPackPayload, String> {
    if raw_bytes.is_empty() {
        return Err("Icon pack archive is empty".to_string());
    }
    if (raw_bytes.len() as u64) > MAX_PACK_ARCHIVE_BYTES {
        return Err(format!(
            "Icon pack archive exceeds maximum allowed size ({} MiB)",
            MAX_PACK_ARCHIVE_BYTES / (1024 * 1024)
        ));
    }
    let pack_sha256 = sha256_hex(raw_bytes);

    let mut archive = ZipArchive::new(Cursor::new(raw_bytes))
        .map_err(|e| format!("Invalid or corrupted .folderpack ZIP container: {e}"))?;
    if archive.is_empty() {
        return Err("Icon pack archive contains zero entries".to_string());
    }
    if archive.len() > MAX_PACK_ENTRIES {
        return Err(format!(
            "Icon pack archive exceeds maximum entry limit ({MAX_PACK_ENTRIES})"
        ));
    }

    let mut remaining_budget = MAX_PACK_UNCOMPRESSED_BYTES;
    let mut seen_paths: HashSet<String> = HashSet::new();
    let mut files: HashMap<String, Vec<u8>> = HashMap::new();

    for idx in 0..archive.len() {
        let mut entry = archive
            .by_index(idx)
            .map_err(|e| format!("Failed inspecting ZIP entry #{idx}: {e}"))?;
        let raw_name = entry
            .name()
            .map_err(|e| format!("Invalid non-UTF8 path in ZIP entry #{idx}: {e}"))?
            .into_owned();

        if entry.is_symlink() {
            return Err(format!(
                "Symlink entries are prohibited inside .folderpack archives ('{raw_name}')"
            ));
        }
        if let Some(mode) = entry.unix_mode() {
            let file_type_bits = mode & 0o170000;
            if entry.is_dir() {
                if file_type_bits != 0 && file_type_bits != 0o040000 {
                    return Err(format!(
                        "Non-directory Unix file mode in directory entry '{raw_name}'"
                    ));
                }
            } else if file_type_bits != 0 && file_type_bits != 0o100000 {
                return Err(format!(
                    "Special or symlink Unix mode ({file_type_bits:o}) prohibited for '{raw_name}'"
                ));
            }
        }

        if entry.enclosed_name().is_none() {
            return Err(format!("ZIP path traversal blocked for entry '{raw_name}'"));
        }
        let norm_path = validate_archive_entry_path(&raw_name, entry.is_dir())?;
        let canonical_key = norm_path.to_ascii_lowercase();
        if !seen_paths.insert(canonical_key) {
            return Err(format!(
                "Duplicate archive entry detected and rejected: '{norm_path}'"
            ));
        }
        if entry.is_dir() {
            continue;
        }

        let entry_cap = per_entry_max_bytes(&norm_path)?;
        let data =
            read_bounded_zip_entry(&mut entry, entry_cap, &mut remaining_budget, &norm_path)?;
        files.insert(norm_path, data);
    }

    let manifest_bytes = files
        .get("manifest.json")
        .ok_or_else(|| "Missing required 'manifest.json' in .folderpack root".to_string())?;
    let manifest: PackManifest = serde_json::from_slice(manifest_bytes)
        .map_err(|e| format!("Invalid pack manifest.json: {e}"))?;

    if manifest.format_version.trim() != PACK_FORMAT_VERSION {
        return Err(format!(
            "Unsupported icon-pack format_version '{}' (supported: '{PACK_FORMAT_VERSION}')",
            manifest.format_version
        ));
    }
    if !is_valid_slug(&manifest.id) {
        return Err(format!(
            "Invalid pack identifier '{}': use lowercase alphanumeric segments with '-', '_', or '.' (max 64 chars)",
            manifest.id
        ));
    }
    if manifest.name.trim().is_empty() {
        return Err("Pack manifest 'name' cannot be empty".to_string());
    }
    if manifest.version.trim().is_empty() {
        return Err("Pack manifest 'version' cannot be empty".to_string());
    }
    if manifest.author.name.trim().is_empty() {
        return Err("Pack manifest 'author.name' cannot be empty".to_string());
    }
    if manifest.license.id.trim().is_empty() || manifest.license.attribution.trim().is_empty() {
        return Err("Pack manifest must declare license id and attribution".to_string());
    }
    validate_optional_http_url("author.url", manifest.author.url.as_deref())?;
    validate_optional_http_url("homepage", manifest.homepage.as_deref())?;

    if manifest.icons.is_empty() {
        return Err("Pack manifest contains zero icons".to_string());
    }
    if manifest.icons.len() > MAX_PACK_ICONS {
        return Err(format!(
            "Pack contains {} icons, exceeding maximum limit ({MAX_PACK_ICONS})",
            manifest.icons.len()
        ));
    }

    let mut seen_col_ids = HashSet::new();
    for col in &manifest.collections {
        if !is_valid_slug(&col.id) || col.name.trim().is_empty() {
            return Err(format!("Invalid collection declaration '{}'", col.id));
        }
        if !seen_col_ids.insert(col.id.clone()) {
            return Err(format!("Duplicate collection id '{}' in manifest", col.id));
        }
    }

    let mut warnings = Vec::new();
    let license_text = if let Some(ref tf) = manifest.license.text_file {
        let norm_tf = validate_archive_entry_path(tf, false)?;
        let raw = files.get(&norm_tf).ok_or_else(|| {
            format!("Declared license file '{norm_tf}' missing inside .folderpack archive")
        })?;
        let text = String::from_utf8(raw.clone())
            .map_err(|_| format!("License file '{norm_tf}' must be valid UTF-8 text"))?;
        Some(text)
    } else if let Some(raw) = files.get("LICENSE").or_else(|| files.get("LICENSE.txt")) {
        Some(String::from_utf8_lossy(raw).into_owned())
    } else {
        warnings.push("Pack does not include an embedded LICENSE text file.".to_string());
        None
    };

    let mut preview_data_url = if let Some(ref p_path) = manifest.preview {
        let norm_p = validate_archive_entry_path(p_path, false)?;
        let raw = files
            .get(&norm_p)
            .ok_or_else(|| format!("Declared preview image '{norm_p}' missing from archive"))?;
        Some(validate_png_preview(raw, &norm_p)?)
    } else if let Some(raw) = files.get("preview.png") {
        Some(validate_png_preview(raw, "preview.png")?)
    } else {
        None
    };

    let mut seen_icon_ids = HashSet::new();
    let mut declared_icon_paths = HashSet::new();
    let mut validated_icons = Vec::with_capacity(manifest.icons.len());
    let mut fallback_canvases = Vec::new();

    for entry in &manifest.icons {
        if !is_valid_slug(&entry.id) || entry.name.trim().is_empty() {
            return Err(format!("Invalid icon entry metadata for '{}'", entry.id));
        }
        if !seen_icon_ids.insert(entry.id.clone()) {
            return Err(format!("Duplicate icon id '{}' in pack manifest", entry.id));
        }
        for cid in &entry.collection_ids {
            if !seen_col_ids.contains(cid) {
                return Err(format!(
                    "Icon '{}' references undeclared collection '{}'",
                    entry.id, cid
                ));
            }
        }

        let norm_ico_path = validate_archive_entry_path(&entry.path, false)?;
        let lower_ico = norm_ico_path.to_ascii_lowercase();
        if !lower_ico.starts_with("icons/") || !lower_ico.ends_with(".ico") {
            return Err(format!(
                "Icon '{}' asset path '{}' must reside inside 'icons/*.ico'",
                entry.id, norm_ico_path
            ));
        }
        declared_icon_paths.insert(norm_ico_path.clone());

        let ico_bytes = files.get(&norm_ico_path).ok_or_else(|| {
            format!(
                "Icon '{}' references missing archive asset '{}'",
                entry.id, norm_ico_path
            )
        })?;
        let actual_sha = sha256_hex(ico_bytes);
        let declared_sha = entry.sha256.trim().to_ascii_lowercase();
        if declared_sha.len() != 64 || actual_sha != declared_sha {
            return Err(format!(
                "Content hash mismatch for '{}': expected {declared_sha}, actual {actual_sha}",
                norm_ico_path
            ));
        }

        let (variant_count, max_dimension, rgba) = validate_ico_container(ico_bytes)
            .map_err(|e| format!("Invalid ICO binary '{}' in pack: {e}", norm_ico_path))?;

        let icon_preview = if let Some(ref p) = entry.preview {
            let norm_prev = validate_archive_entry_path(p, false)?;
            let raw = files
                .get(&norm_prev)
                .ok_or_else(|| format!("Declared icon preview '{norm_prev}' missing"))?;
            validate_png_preview(raw, &norm_prev)?
        } else {
            encode_png_data_url(&rgba)?
        };

        if preview_data_url.is_none() && fallback_canvases.len() < 6 {
            fallback_canvases.push(rgba);
        }

        validated_icons.push(ValidatedExtractedIcon {
            spec: PackIconEntry {
                id: entry.id.clone(),
                name: entry.name.trim().to_string(),
                path: norm_ico_path,
                sha256: actual_sha,
                collection_ids: entry.collection_ids.clone(),
                tags: entry.tags.clone(),
                license: entry.license.clone(),
                attribution: entry.attribution.clone(),
                preview: entry.preview.clone(),
            },
            ico_bytes: ico_bytes.clone(),
            variant_count,
            max_dimension,
            preview_data_url: icon_preview,
        });
    }

    for key in files.keys() {
        let lower = key.to_ascii_lowercase();
        if lower.starts_with("icons/") && !declared_icon_paths.contains(key) {
            warnings.push(format!(
                "Archive contains unreferenced file inside icons/: '{key}'"
            ));
        }
    }

    if preview_data_url.is_none()
        && !fallback_canvases.is_empty()
        && let Ok(grid_png) = compose_pack_preview_grid(&fallback_canvases)
        && let Ok(grid_img) = image::load_from_memory(&grid_png)
    {
        preview_data_url = encode_png_data_url(&grid_img.to_rgba8()).ok();
    }

    Ok(ValidatedPackPayload {
        pack_sha256,
        manifest,
        license_text,
        preview_data_url,
        total_uncompressed_bytes: MAX_PACK_UNCOMPRESSED_BYTES - remaining_budget,
        warnings,
        icons: validated_icons,
    })
}

pub(super) fn read_pack_file_checked(archive_path: &Path) -> Result<Vec<u8>, String> {
    if !archive_path.exists() || !archive_path.is_file() {
        return Err(format!(
            "Pack archive does not exist: {}",
            archive_path.display()
        ));
    }
    let meta = fs::metadata(archive_path)
        .map_err(|e| format!("Cannot stat pack archive {}: {e}", archive_path.display()))?;
    if meta.len() > MAX_PACK_ARCHIVE_BYTES {
        return Err(format!(
            "Pack archive exceeds maximum size ({} MiB)",
            MAX_PACK_ARCHIVE_BYTES / (1024 * 1024)
        ));
    }
    fs::read(archive_path)
        .map_err(|e| format!("Failed reading pack file {}: {e}", archive_path.display()))
}

pub(super) fn lookup_pack_conflict(
    store: &StorageStore,
    pack_id: &str,
    new_ver: &str,
) -> Result<Option<PackConflictInfo>, String> {
    let conn = store.connect()?;
    let existing: Option<(String, String)> = conn
        .query_row(
            "SELECT version, source_kind FROM installed_packs WHERE pack_id = ?1",
            [pack_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|e| format!("Failed querying existing installed pack: {e}"))?;
    let Some((existing_version, existing_source_kind)) = existing else {
        return Ok(None);
    };

    let installed_icon_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM pack_icons WHERE pack_id = ?1 AND icon_id IS NOT NULL",
            [pack_id],
            |r| r.get(0),
        )
        .map_err(|e| format!("Failed counting pack icons: {e}"))?;

    let user_customized_count: i64 = conn
        .query_row(
            "
            SELECT COUNT(*) FROM pack_icons pi
            LEFT JOIN icons i ON i.id = pi.icon_id
            WHERE pi.pack_id = ?1
              AND (pi.detached_by_user = 1 OR i.is_favorite = 1 OR i.pinned_order IS NOT NULL)
            ",
            [pack_id],
            |r| r.get(0),
        )
        .map_err(|e| format!("Failed counting customized pack icons: {e}"))?;

    Ok(Some(PackConflictInfo {
        relation: compare_versions(&existing_version, new_ver).to_string(),
        existing_version,
        existing_source_kind,
        installed_icon_count: installed_icon_count.max(0) as usize,
        user_customized_count: user_customized_count.max(0) as usize,
    }))
}

pub(super) fn existing_asset_sha_set(store: &StorageStore) -> Result<HashSet<String>, String> {
    let conn = store.connect()?;
    let mut stmt = conn
        .prepare("SELECT sha256 FROM icon_assets")
        .map_err(|e| format!("Failed querying existing asset hashes: {e}"))?;
    let mut rows = stmt
        .query([])
        .map_err(|e| format!("Failed iterating asset hashes: {e}"))?;
    let mut set = HashSet::new();
    while let Some(r) = rows.next().map_err(|e| format!("Row read error: {e}"))? {
        set.insert(r.get::<_, String>(0).map_err(|e| e.to_string())?);
    }
    Ok(set)
}

pub(super) fn build_preview_from_validated(
    store: &StorageStore,
    validated: ValidatedPackPayload,
) -> Result<PackPreviewResult, String> {
    let known_shas = existing_asset_sha_set(store)?;
    let col_names: HashMap<&str, &str> = validated
        .manifest
        .collections
        .iter()
        .map(|c| (c.id.as_str(), c.name.as_str()))
        .collect();
    let conflict =
        lookup_pack_conflict(store, &validated.manifest.id, &validated.manifest.version)?;

    let icons = validated
        .icons
        .into_iter()
        .map(|item| {
            let collection_names: Vec<String> = item
                .spec
                .collection_ids
                .iter()
                .filter_map(|cid| col_names.get(cid.as_str()).map(|s| (*s).to_string()))
                .collect();
            PackIconPreviewItem {
                pack_icon_id: item.spec.id,
                name: item.spec.name,
                archive_path: item.spec.path,
                is_duplicate_in_library: known_shas.contains(&item.spec.sha256),
                sha256: item.spec.sha256,
                variant_count: item.variant_count,
                max_dimension: item.max_dimension,
                byte_size: item.ico_bytes.len() as u64,
                collection_names,
                preview_data_url: item.preview_data_url,
            }
        })
        .collect();

    let icon_count = validated.manifest.icons.len();
    Ok(PackPreviewResult {
        valid: true,
        manifest: validated.manifest,
        license_text: validated.license_text,
        preview_data_url: validated.preview_data_url,
        total_uncompressed_bytes: validated.total_uncompressed_bytes,
        icon_count,
        conflict,
        warnings: validated.warnings,
        icons,
    })
}

pub fn preview_pack_bytes_with_store(
    store: &StorageStore,
    raw_bytes: &[u8],
) -> Result<PackPreviewResult, String> {
    let validated = validate_and_extract_pack_bytes(raw_bytes)?;
    build_preview_from_validated(store, validated)
}

pub fn preview_pack_file_with_store(
    store: &StorageStore,
    archive_path: &Path,
) -> Result<PackPreviewResult, String> {
    let bytes = read_pack_file_checked(archive_path)?;
    preview_pack_bytes_with_store(store, &bytes)
}
