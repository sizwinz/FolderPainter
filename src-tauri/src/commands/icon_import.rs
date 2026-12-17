use crate::commands::folder_icon;
use crate::commands::icon_convert::{
    inspect_local_import_candidate, prepare_local_icon_payload_from_bytes,
    read_validated_import_bytes,
};
use crate::shell::attributes;
use crate::storage::db::{StorageStore, canonical_folder_key};
use crate::storage::library::{SaveIconInput, sha256_hex};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Managed cancellation handle for library bulk import tasks.
#[derive(Debug, Default, Clone)]
pub struct ImportCancelState(pub Arc<AtomicBool>);

impl ImportCancelState {
    pub fn reset(&self) -> Arc<AtomicBool> {
        self.0.store(false, Ordering::Relaxed);
        self.0.clone()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BulkImportOptions {
    pub paths: Vec<String>,
    pub recursive: bool,
    pub preserve_folder_collections: bool,
    pub target_collection_id: Option<String>,
    pub skip_duplicates: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportItemOutcome {
    pub source_path: String,
    pub file_name: String,
    pub status: String,
    pub icon_id: Option<String>,
    pub display_name: Option<String>,
    pub collection_name: Option<String>,
    pub preserved_original_ico: bool,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BulkImportReport {
    pub total_discovered: usize,
    pub imported_count: usize,
    pub duplicate_count: usize,
    pub failed_count: usize,
    pub skipped_count: usize,
    pub cancelled: bool,
    pub created_collections: Vec<String>,
    pub items: Vec<ImportItemOutcome>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportProgressPayload {
    pub processed: usize,
    pub total: usize,
    pub current_file: String,
    pub phase: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportPreviewItem {
    pub source_path: String,
    pub file_name: String,
    pub detected_format: String,
    pub valid: bool,
    pub error: Option<String>,
    pub byte_size: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub variant_count: Option<u32>,
    pub preserved_original_ico: bool,
    pub is_duplicate: bool,
    pub preview_data_url: Option<String>,
    pub target_collection_hint: Option<String>,
}

struct DiscoveredFile {
    path: PathBuf,
    collection_hint: Option<String>,
}

struct DiscoveredBatch {
    files: Vec<DiscoveredFile>,
    skipped_count: usize,
    warnings: Vec<String>,
}

fn format_collection_hint(root: &Path, dir: &Path) -> Option<String> {
    if let Ok(rel) = dir.strip_prefix(root) {
        let parts: Vec<String> = rel
            .components()
            .filter_map(|c| c.as_os_str().to_str().map(|s| s.trim().to_string()))
            .filter(|s| !s.is_empty())
            .collect();
        if !parts.is_empty() {
            return Some(parts.join(" / "));
        }
    }
    root.file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn is_os_metadata_noise(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    name.eq_ignore_ascii_case("desktop.ini")
        || name.eq_ignore_ascii_case("thumbs.db")
        || name.eq_ignore_ascii_case(".DS_Store")
}

fn discover_import_candidates(
    raw_paths: &[String],
    recursive: bool,
    preserve_folder_collections: bool,
) -> DiscoveredBatch {
    let mut seen_files: HashSet<String> = HashSet::new();
    let mut files = Vec::new();
    let mut skipped_count = 0usize;
    let mut warnings = Vec::new();

    for raw in raw_paths {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let path = PathBuf::from(trimmed);
        if attributes::is_reparse_point_or_symlink(&path) {
            skipped_count += 1;
            warnings.push(format!(
                "Skipped symlink or NTFS junction target: {}",
                path.display()
            ));
            continue;
        }

        if path.is_file() {
            let key = canonical_folder_key(&path.to_string_lossy());
            if seen_files.insert(key) && !is_os_metadata_noise(&path) {
                files.push(DiscoveredFile {
                    path,
                    collection_hint: None,
                });
            }
            continue;
        }

        if path.is_dir() {
            match folder_icon::collect_directories_safe(&path, recursive) {
                Ok(tree) => {
                    for rep in tree.skipped_reparse {
                        skipped_count += 1;
                        warnings.push(format!(
                            "Skipped junction or symlink directory: {}",
                            rep.display()
                        ));
                    }
                    for dir in tree.dirs {
                        let Ok(entries) = fs::read_dir(&dir) else {
                            warnings.push(format!(
                                "Inaccessible directory during import scan: {}",
                                dir.display()
                            ));
                            continue;
                        };
                        let mut dir_files: Vec<PathBuf> = Vec::new();
                        for entry in entries.flatten() {
                            let child = entry.path();
                            if attributes::is_reparse_point_or_symlink(&child) {
                                if child.is_file() {
                                    skipped_count += 1;
                                    warnings
                                        .push(format!("Skipped symlink file: {}", child.display()));
                                }
                                continue;
                            }
                            if entry.file_type().map(|ft| ft.is_file()).unwrap_or(false)
                                && !is_os_metadata_noise(&child)
                            {
                                dir_files.push(child);
                            }
                        }
                        dir_files.sort();
                        let hint = if preserve_folder_collections {
                            format_collection_hint(&path, &dir)
                        } else {
                            None
                        };
                        for file_path in dir_files {
                            let key = canonical_folder_key(&file_path.to_string_lossy());
                            if seen_files.insert(key) {
                                files.push(DiscoveredFile {
                                    path: file_path,
                                    collection_hint: hint.clone(),
                                });
                            }
                        }
                    }
                }
                Err(err) => {
                    skipped_count += 1;
                    warnings.push(err);
                }
            }
            continue;
        }

        warnings.push(format!("Path does not exist: {}", path.display()));
    }

    DiscoveredBatch {
        files,
        skipped_count,
        warnings,
    }
}

fn friendly_display_name(path: &Path) -> String {
    let raw = path
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| s.trim())
        .unwrap_or("Custom Icon");
    if raw.is_empty() {
        "Custom Icon".to_string()
    } else {
        raw.replace(['_', '-'], " ")
    }
}

pub fn preview_import_candidates_with_store(
    store: &StorageStore,
    paths: &[String],
    recursive: bool,
    preserve_folder_collections: bool,
) -> Result<(Vec<ImportPreviewItem>, Vec<String>), String> {
    let batch = discover_import_candidates(paths, recursive, preserve_folder_collections);
    let mut previews = Vec::with_capacity(batch.files.len());

    for cand in batch.files {
        let src = cand.path.to_string_lossy().into_owned();
        let file_name = cand
            .path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown")
            .to_string();
        match inspect_local_import_candidate(&cand.path) {
            Ok(meta) => {
                let is_duplicate = store
                    .find_icon_by_source_sha256(&meta.source_sha256)
                    .ok()
                    .flatten()
                    .is_some();
                previews.push(ImportPreviewItem {
                    source_path: src,
                    file_name,
                    detected_format: meta.detected_format,
                    valid: true,
                    error: None,
                    byte_size: meta.byte_size,
                    width: Some(meta.width),
                    height: Some(meta.height),
                    variant_count: Some(meta.variant_count),
                    preserved_original_ico: meta.preserved_original_ico,
                    is_duplicate,
                    preview_data_url: Some(meta.preview_data_url),
                    target_collection_hint: cand.collection_hint,
                });
            }
            Err(err) => {
                let byte_size = fs::metadata(&cand.path).map(|m| m.len()).unwrap_or(0);
                previews.push(ImportPreviewItem {
                    source_path: src,
                    file_name,
                    detected_format: "unknown".to_string(),
                    valid: false,
                    error: Some(err),
                    byte_size,
                    width: None,
                    height: None,
                    variant_count: None,
                    preserved_original_ico: false,
                    is_duplicate: false,
                    preview_data_url: None,
                    target_collection_hint: cand.collection_hint,
                });
            }
        }
    }

    Ok((previews, batch.warnings))
}

pub fn execute_bulk_import_with_store<P>(
    store: &StorageStore,
    options: &BulkImportOptions,
    cancel: &AtomicBool,
    mut on_progress: P,
) -> Result<BulkImportReport, String>
where
    P: FnMut(ImportProgressPayload),
{
    if cancel.load(Ordering::Relaxed) {
        return Ok(BulkImportReport {
            total_discovered: 0,
            imported_count: 0,
            duplicate_count: 0,
            failed_count: 0,
            skipped_count: 0,
            cancelled: true,
            created_collections: Vec::new(),
            items: Vec::new(),
            warnings: vec!["Import cancelled before starting".to_string()],
        });
    }

    let batch = discover_import_candidates(
        &options.paths,
        options.recursive,
        options.preserve_folder_collections,
    );
    let total = batch.files.len();
    let mut imported_count = 0usize;
    let mut duplicate_count = 0usize;
    let mut failed_count = 0usize;
    let mut skipped_count = batch.skipped_count;
    let mut cancelled = false;
    let mut created_collections: Vec<String> = Vec::new();
    let mut seen_created_names: HashSet<String> = HashSet::new();
    let mut collection_cache: std::collections::HashMap<String, (String, String)> =
        std::collections::HashMap::new();
    let mut items = Vec::with_capacity(total);
    let warnings = batch.warnings;

    for (idx, cand) in batch.files.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            skipped_count += total - idx;
            break;
        }

        let source_path = cand.path.to_string_lossy().into_owned();
        let file_name = cand
            .path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown")
            .to_string();

        on_progress(ImportProgressPayload {
            processed: idx,
            total,
            current_file: file_name.clone(),
            phase: "importing".to_string(),
        });

        let raw_bytes = match read_validated_import_bytes(&cand.path) {
            Ok(b) => b,
            Err(err) => {
                failed_count += 1;
                items.push(ImportItemOutcome {
                    source_path,
                    file_name,
                    status: "failed".to_string(),
                    icon_id: None,
                    display_name: None,
                    collection_name: None,
                    preserved_original_ico: false,
                    message: Some(err),
                });
                continue;
            }
        };

        let source_sha = sha256_hex(&raw_bytes);
        if options.skip_duplicates
            && let Ok(Some(existing)) = store.find_icon_by_source_sha256(&source_sha)
        {
            let mut dest_coll_id = options.target_collection_id.clone();
            let mut dest_coll_name = None;
            if let Some(ref hint) = cand.collection_hint
                && dest_coll_id.is_none()
            {
                if let Some((cid, cname)) = collection_cache.get(hint) {
                    dest_coll_id = Some(cid.clone());
                    dest_coll_name = Some(cname.clone());
                } else if let Ok(coll) =
                    store.get_or_create_collection(hint, Some("Imported from directory"))
                {
                    if seen_created_names.insert(coll.name.clone()) {
                        created_collections.push(coll.name.clone());
                    }
                    collection_cache.insert(hint.clone(), (coll.id.clone(), coll.name.clone()));
                    dest_coll_id = Some(coll.id);
                    dest_coll_name = Some(coll.name);
                }
            }
            if let Some(ref cid) = dest_coll_id
                && !existing.collection_ids.contains(cid)
            {
                let _ = store.add_icons_to_collection(std::slice::from_ref(&existing.id), cid);
            }
            duplicate_count += 1;
            items.push(ImportItemOutcome {
                source_path,
                file_name,
                status: "duplicate".to_string(),
                icon_id: Some(existing.id),
                display_name: Some(existing.display_name),
                collection_name: dest_coll_name,
                preserved_original_ico: existing.preserved_original_ico,
                message: Some("Skipped duplicate content already in My Icons".to_string()),
            });
            continue;
        }

        let prepared = match prepare_local_icon_payload_from_bytes(&raw_bytes) {
            Ok(p) => p,
            Err(err) => {
                failed_count += 1;
                items.push(ImportItemOutcome {
                    source_path,
                    file_name,
                    status: "failed".to_string(),
                    icon_id: None,
                    display_name: None,
                    collection_name: None,
                    preserved_original_ico: false,
                    message: Some(err),
                });
                continue;
            }
        };

        let (resolved_collection_id, resolved_collection_name) = if let Some(ref target_id) =
            options.target_collection_id
        {
            (Some(target_id.clone()), None)
        } else if let Some(ref hint) = cand.collection_hint {
            if let Some((cid, cname)) = collection_cache.get(hint) {
                (Some(cid.clone()), Some(cname.clone()))
            } else {
                match store.get_or_create_collection(hint, Some("Imported from directory")) {
                    Ok(coll) => {
                        if seen_created_names.insert(coll.name.clone()) {
                            created_collections.push(coll.name.clone());
                        }
                        collection_cache.insert(hint.clone(), (coll.id.clone(), coll.name.clone()));
                        (Some(coll.id), Some(coll.name))
                    }
                    Err(_) => (None, None),
                }
            }
        } else {
            (None, None)
        };

        let source_type = if prepared.source_format == "ico" {
            "imported_ico"
        } else {
            "imported_image"
        };
        let display_name = friendly_display_name(&cand.path);

        match store.save_icon_to_library(SaveIconInput {
            display_name: display_name.clone(),
            ico_bytes: prepared.ico_bytes,
            legacy_preserved_path: None,
            source_type: source_type.to_string(),
            provider_id: "local-library".to_string(),
            source_sha256: Some(prepared.source_sha256),
            original_filename: Some(file_name.clone()),
            attribution: None,
            preview_data_url: Some(prepared.preview_data_url),
            variant_count: prepared.variant_count,
            max_dimension: prepared.max_dimension,
            preserved_original_ico: prepared.preserved_original_ico,
            source_format: prepared.source_format,
            collection_id: resolved_collection_id,
            skip_if_duplicate: options.skip_duplicates,
            design_json: None,
        }) {
            Ok(outcome) => {
                imported_count += 1;
                items.push(ImportItemOutcome {
                    source_path,
                    file_name,
                    status: "imported".to_string(),
                    icon_id: Some(outcome.icon.id),
                    display_name: Some(outcome.icon.display_name),
                    collection_name: resolved_collection_name,
                    preserved_original_ico: outcome.icon.preserved_original_ico,
                    message: None,
                });
            }
            Err(err) => {
                failed_count += 1;
                items.push(ImportItemOutcome {
                    source_path,
                    file_name,
                    status: "failed".to_string(),
                    icon_id: None,
                    display_name: None,
                    collection_name: resolved_collection_name,
                    preserved_original_ico: false,
                    message: Some(err),
                });
            }
        }
    }

    on_progress(ImportProgressPayload {
        processed: total,
        total,
        current_file: String::new(),
        phase: if cancelled {
            "cancelled".to_string()
        } else {
            "completed".to_string()
        },
    });

    Ok(BulkImportReport {
        total_discovered: total,
        imported_count,
        duplicate_count,
        failed_count,
        skipped_count,
        cancelled,
        created_collections,
        items,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::folder_icon::get_current_icon;
    use crate::commands::undo::execute_tracked_apply_with_store;
    use crate::storage::paths::AppPaths;
    use image::{ImageEncoder, Rgba, RgbaImage};
    use std::fs;
    use std::path::Path;

    fn build_valid_multires_ico_bytes() -> Vec<u8> {
        let mut png16 = Vec::new();
        let img16 = RgbaImage::from_pixel(16, 16, Rgba([10, 120, 240, 255]));
        image::codecs::png::PngEncoder::new(&mut png16)
            .write_image(img16.as_raw(), 16, 16, image::ExtendedColorType::Rgba8)
            .unwrap();

        let mut png32 = Vec::new();
        let img32 = RgbaImage::from_pixel(32, 32, Rgba([10, 120, 240, 255]));
        image::codecs::png::PngEncoder::new(&mut png32)
            .write_image(img32.as_raw(), 32, 32, image::ExtendedColorType::Rgba8)
            .unwrap();

        let mut ico = Vec::new();
        ico.extend_from_slice(&0u16.to_le_bytes());
        ico.extend_from_slice(&1u16.to_le_bytes());
        ico.extend_from_slice(&2u16.to_le_bytes());
        let off1 = (6 + 32) as u32;
        let off2 = off1 + png16.len() as u32;
        for (sz, len, off) in [
            (16u8, png16.len() as u32, off1),
            (32u8, png32.len() as u32, off2),
        ] {
            ico.push(sz);
            ico.push(sz);
            ico.push(0);
            ico.push(0);
            ico.extend_from_slice(&1u16.to_le_bytes());
            ico.extend_from_slice(&32u16.to_le_bytes());
            ico.extend_from_slice(&len.to_le_bytes());
            ico.extend_from_slice(&off.to_le_bytes());
        }
        ico.extend_from_slice(&png16);
        ico.extend_from_slice(&png32);
        ico
    }

    fn write_sample_png(path: &Path, color: [u8; 4]) {
        let img = RgbaImage::from_pixel(64, 64, Rgba(color));
        img.save_with_format(path, image::ImageFormat::Png).unwrap();
    }

    #[test]
    fn test_content_validated_bulk_and_directory_import_with_collections_and_cancellation() {
        let tmp = tempfile::tempdir().unwrap();
        let store_root = tmp.path().join("store");
        let paths = AppPaths::with_roots(store_root.join("data"), store_root.join("legacy"));
        let store = StorageStore::open(paths).unwrap();

        let src_tree = tmp.path().join("ImportSource");
        let sub_games = src_tree.join("Games");
        let sub_work = src_tree.join("Work");
        let outside_dir = tmp.path().join("OutsideJunctionTarget");
        fs::create_dir_all(&sub_games).unwrap();
        fs::create_dir_all(&sub_work).unwrap();
        fs::create_dir_all(&outside_dir).unwrap();

        // 1. Valid multi-res ICO masquerading with .dat extension -> sniffed by content, preserved verbatim
        let ico_bytes = build_valid_multires_ico_bytes();
        let mislabeled_ico = sub_games.join("preserved.dat");
        fs::write(&mislabeled_ico, &ico_bytes).unwrap();

        // 2. Valid PNG masquerading with .ico extension -> sniffed by content as PNG & converted
        let mislabeled_png = sub_work.join("mislabeled_png.ico");
        write_sample_png(&mislabeled_png, [220, 40, 40, 255]);

        // 3. Corrupted .ico and unsupported .txt must report failures without crashing batch
        let corrupt_ico = sub_work.join("corrupt.ico");
        fs::write(&corrupt_ico, b"\x00\x00\x01\x00\x02\x00bad").unwrap();
        let txt_as_png = sub_games.join("fake.png");
        fs::write(&txt_as_png, b"hello plain text").unwrap();

        // 4. Outside image reachable only via junction must NOT be traversed
        write_sample_png(&outside_dir.join("secret.png"), [0, 255, 0, 255]);
        let junction_path = src_tree.join("LinkedOutside");
        let status = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(&junction_path)
            .arg(&outside_dir)
            .output();
        let has_junction = status.map(|o| o.status.success()).unwrap_or(false);

        let cancel = AtomicBool::new(false);
        let opts = BulkImportOptions {
            paths: vec![src_tree.to_string_lossy().into_owned()],
            recursive: true,
            preserve_folder_collections: true,
            target_collection_id: None,
            skip_duplicates: true,
        };
        let mut progress_calls = 0usize;
        let report = execute_bulk_import_with_store(&store, &opts, &cancel, |_| {
            progress_calls += 1;
        })
        .unwrap();

        assert!(!report.cancelled);
        assert_eq!(report.imported_count, 2);
        assert_eq!(report.failed_count, 2);
        assert!(progress_calls >= 4);
        if has_junction {
            assert!(
                report.skipped_count >= 1,
                "Junction directory should be skipped and counted"
            );
            assert!(
                !report.items.iter().any(|i| i.file_name == "secret.png"),
                "Files inside NTFS junction must never be imported"
            );
        }

        // Verify subfolder collections created
        let collections = store.list_collections().unwrap();
        assert!(collections.iter().any(|c| c.name == "Games"));
        assert!(collections.iter().any(|c| c.name == "Work"));

        // Verify verbatim ICO preservation and PNG conversion metadata
        let ico_item = report
            .items
            .iter()
            .find(|i| i.file_name == "preserved.dat")
            .unwrap();
        assert_eq!(ico_item.status, "imported");
        assert!(ico_item.preserved_original_ico);
        let stored_ico = store
            .get_library_icon(ico_item.icon_id.as_ref().unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(fs::read(&stored_ico.file_path).unwrap(), ico_bytes);

        let png_item = report
            .items
            .iter()
            .find(|i| i.file_name == "mislabeled_png.ico")
            .unwrap();
        assert_eq!(png_item.status, "imported");
        assert!(!png_item.preserved_original_ico);
        assert_eq!(
            store
                .get_library_icon(png_item.icon_id.as_ref().unwrap())
                .unwrap()
                .unwrap()
                .source_format,
            "png"
        );

        // Delete original source files and verify durable library asset still applies cleanly
        fs::remove_dir_all(&src_tree).unwrap();
        let target_folder = tmp.path().join("AppliedTarget");
        fs::create_dir_all(&target_folder).unwrap();
        let apply_res = execute_tracked_apply_with_store(
            &store,
            &target_folder,
            &stored_ico.file_path,
            false,
            &AtomicBool::new(false),
            |_| Ok(()),
            |_, _, _| {},
        )
        .unwrap();
        assert_eq!(apply_res.status, "completed");
        assert!(
            get_current_icon(target_folder.to_string_lossy().into_owned())
                .unwrap()
                .is_some()
        );

        // Re-importing same two valid icons detects duplicates cleanly
        let second_src = tmp.path().join("Reimport");
        fs::create_dir_all(&second_src).unwrap();
        fs::write(second_src.join("dup.ico"), &ico_bytes).unwrap();
        let dup_report = execute_bulk_import_with_store(
            &store,
            &BulkImportOptions {
                paths: vec![second_src.to_string_lossy().into_owned()],
                recursive: false,
                preserve_folder_collections: false,
                target_collection_id: None,
                skip_duplicates: true,
            },
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        assert_eq!(dup_report.duplicate_count, 1);
        assert_eq!(dup_report.imported_count, 0);

        // Pre-cancelled batch aborts cleanly without importing
        let pre_cancel = AtomicBool::new(true);
        let cancel_report = execute_bulk_import_with_store(
            &store,
            &BulkImportOptions {
                paths: vec![second_src.join("dup.ico").to_string_lossy().into_owned()],
                recursive: false,
                preserve_folder_collections: false,
                target_collection_id: None,
                skip_duplicates: false,
            },
            &pre_cancel,
            |_| {},
        )
        .unwrap();
        assert!(cancel_report.cancelled);
        assert_eq!(cancel_report.imported_count, 0);
    }
}
