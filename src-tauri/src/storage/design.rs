use crate::commands::color_icons::base64_decode;
use crate::commands::icon_convert::{
    MAX_PREVIEW_FILE_BYTES, decode_image_bytes_sniffed, encode_rgba_preview_data_url,
    read_validated_bytes_with_limit,
};
use crate::commands::icon_designer::DesignOptions;
use crate::storage::db::{StorageStore, canonical_folder_key, now_unix_secs};
use crate::storage::library::{atomic_write_durable_ico, sha256_hex};
use crate::storage::paths::AppPaths;
use image::{ImageFormat, ImageReader};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::fs::File;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DesignSnapshotRecord {
    pub id: String,
    pub design_sha256: String,
    pub ico_sha256: String,
    pub ico_path: Option<String>,
    pub design_json: String,
    pub source_icon_id: Option<String>,
    pub display_name: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ResolvedDesignMatch {
    pub design_json: String,
    pub ico_sha256: String,
    pub source_icon_id: Option<String>,
    pub source_icon_name: Option<String>,
    pub is_library_icon_current: bool,
}

fn non_empty_trimmed_str(value: Option<&Value>) -> Option<String> {
    value
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn sniff_asset_extension(raw_bytes: &[u8]) -> &'static str {
    if raw_bytes.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
        return "ico";
    }
    if let Ok(reader) = ImageReader::new(Cursor::new(raw_bytes)).with_guessed_format() {
        match reader.format() {
            Some(ImageFormat::Png) => return "png",
            Some(ImageFormat::Jpeg) => return "jpg",
            Some(ImageFormat::WebP) => return "webp",
            Some(ImageFormat::Bmp) => return "bmp",
            Some(ImageFormat::Ico) => return "ico",
            _ => {}
        }
    }
    "png"
}

fn decode_data_url_raw_bytes(data_url: &str) -> Option<Vec<u8>> {
    if data_url.starts_with("http://") || data_url.starts_with("https://") {
        return None;
    }
    if data_url.starts_with("data:image/svg") {
        return None;
    }
    let (_, b64) = data_url.split_once("base64,")?;
    base64_decode(b64)
}

fn store_durable_asset(assets_dir: &Path, raw_bytes: &[u8]) -> Result<PathBuf, String> {
    let sha = sha256_hex(raw_bytes);
    let ext = sniff_asset_extension(raw_bytes);
    let dest = assets_dir.join(format!("{sha}.{ext}"));
    atomic_write_durable_ico(&dest, raw_bytes)?;
    Ok(dest)
}

fn preserve_layer_asset(
    paths: &AppPaths,
    obj: &mut serde_json::Map<String, Value>,
    path_key: &str,
    data_url_key: &str,
) -> Result<(), String> {
    let existing_path = non_empty_trimmed_str(obj.get(path_key));
    let existing_data_url = non_empty_trimmed_str(obj.get(data_url_key));

    if existing_path.is_none() && existing_data_url.is_none() {
        return Ok(());
    }

    let assets_dir = paths.design_assets_dir();

    if let Some(ref src_str) = existing_path {
        let src_path = Path::new(src_str);
        if src_path.exists()
            && let Ok(raw_bytes) = read_validated_bytes_with_limit(src_path, MAX_PREVIEW_FILE_BYTES)
            && let Ok(rgba) = decode_image_bytes_sniffed(&raw_bytes)
        {
            let preserved_path = if src_path.starts_with(&assets_dir) {
                src_path.to_path_buf()
            } else {
                store_durable_asset(&assets_dir, &raw_bytes)?
            };

            obj.insert(
                path_key.to_string(),
                Value::String(preserved_path.to_string_lossy().to_string()),
            );

            let has_usable_data_url = existing_data_url
                .as_deref()
                .is_some_and(|s| s.starts_with("data:image/") && s.len() <= 2_000_000);
            if !has_usable_data_url {
                let data_url = encode_rgba_preview_data_url(&rgba)?;
                obj.insert(data_url_key.to_string(), Value::String(data_url));
            }
            return Ok(());
        }
    }

    if let Some(ref data_url) = existing_data_url
        && let Some(raw_bytes) = decode_data_url_raw_bytes(data_url)
        && let Ok(rgba) = decode_image_bytes_sniffed(&raw_bytes)
    {
        let dest = store_durable_asset(&assets_dir, &raw_bytes)?;
        obj.insert(
            path_key.to_string(),
            Value::String(dest.to_string_lossy().to_string()),
        );
        if !data_url.starts_with("data:image/") || data_url.len() > 2_000_000 {
            let normalized = encode_rgba_preview_data_url(&rgba)?;
            obj.insert(data_url_key.to_string(), Value::String(normalized));
        }
    }

    Ok(())
}

/// Copies referenced cover and sticker assets into durable managed storage and
/// ensures preview data URLs exist so designs stay editable if sources move.
pub fn preserve_design_document_assets(
    paths: &AppPaths,
    design_json: &str,
) -> Result<String, String> {
    let mut parsed: Value =
        serde_json::from_str(design_json).map_err(|e| format!("Invalid design JSON: {e}"))?;
    let obj = parsed
        .as_object_mut()
        .ok_or_else(|| "Design JSON must be a JSON object".to_string())?;

    paths.ensure_layout()?;
    preserve_layer_asset(paths, obj, "customCoverPath", "coverDataUrl")?;
    preserve_layer_asset(paths, obj, "customStickerPath", "customStickerDataUrl")?;

    serde_json::to_string(&parsed).map_err(|e| format!("Failed to serialize design JSON: {e}"))
}

pub fn sync_design_options_from_json(options: &mut DesignOptions, preserved_json: &str) {
    let Ok(parsed) = serde_json::from_str::<Value>(preserved_json) else {
        return;
    };
    let Some(obj) = parsed.as_object() else {
        return;
    };
    if let Some(path) = non_empty_trimmed_str(obj.get("customCoverPath")) {
        options.custom_cover_path = Some(path);
    }
    if let Some(data_url) = non_empty_trimmed_str(obj.get("coverDataUrl")) {
        options.custom_cover_data_url = Some(data_url);
    }
    if let Some(path) = non_empty_trimmed_str(obj.get("customStickerPath")) {
        options.sticker_path = Some(path);
    }
    if let Some(data_url) = non_empty_trimmed_str(obj.get("customStickerDataUrl")) {
        options.sticker_data_url = Some(data_url);
    }
}

pub fn compute_file_sha256(path: &Path) -> Result<String, String> {
    let mut file = File::open(path)
        .map_err(|e| format!("Failed opening {} for hashing: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 8192];
    loop {
        let read = file
            .read(&mut buf)
            .map_err(|e| format!("Failed reading {} for hashing: {e}", path.display()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        let _ = write!(&mut out, "{b:02x}");
    }
    Ok(out)
}

fn resolve_library_icon_status(
    conn: &Connection,
    icon_id: Option<&str>,
    expected_ico_sha256: &str,
) -> Result<(Option<String>, Option<String>, bool), String> {
    let Some(id) = icon_id.filter(|s| !s.trim().is_empty()) else {
        return Ok((None, None, false));
    };
    let row: Option<(String, String)> = conn
        .query_row(
            "SELECT i.display_name, a.sha256
             FROM icons i
             JOIN icon_assets a ON a.id = i.asset_id
             WHERE i.id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|e| format!("Failed checking library icon status: {e}"))?;

    if let Some((display_name, asset_sha)) = row
        && asset_sha == expected_ico_sha256
    {
        return Ok((Some(id.to_string()), Some(display_name), true));
    }
    Ok((None, None, false))
}

impl StorageStore {
    pub fn record_design_snapshot(
        &self,
        design_json: &str,
        ico_sha256: &str,
        ico_path: Option<&str>,
        source_icon_id: Option<&str>,
        display_name: Option<&str>,
    ) -> Result<DesignSnapshotRecord, String> {
        let preserved_json = preserve_design_document_assets(&self.paths, design_json)?;
        let design_sha256 = sha256_hex(preserved_json.as_bytes());
        let now = now_unix_secs();

        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed starting design snapshot transaction: {e}"))?;

        let existing_id: Option<String> = tx
            .query_row(
                "SELECT id FROM design_documents WHERE design_sha256 = ?1 AND ico_sha256 = ?2",
                params![design_sha256, ico_sha256],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| format!("Failed checking existing design snapshot: {e}"))?;

        let snapshot_id = if let Some(id) = existing_id {
            tx.execute(
                "UPDATE design_documents
                 SET ico_path = COALESCE(?2, ico_path),
                     source_icon_id = COALESCE(?3, source_icon_id),
                     display_name = COALESCE(?4, display_name),
                     updated_at = ?5
                 WHERE id = ?1",
                params![id, ico_path, source_icon_id, display_name, now],
            )
            .map_err(|e| format!("Failed updating design snapshot: {e}"))?;
            id
        } else {
            let id = format!("dsn_{}", Uuid::new_v4().simple());
            tx.execute(
                "INSERT INTO design_documents (
                     id, design_sha256, ico_sha256, ico_path, design_json,
                     source_icon_id, display_name, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
                params![
                    id,
                    design_sha256,
                    ico_sha256,
                    ico_path,
                    preserved_json,
                    source_icon_id,
                    display_name,
                    now
                ],
            )
            .map_err(|e| format!("Failed inserting design snapshot: {e}"))?;
            id
        };

        let record = tx
            .query_row(
                "SELECT id, design_sha256, ico_sha256, ico_path, design_json,
                        source_icon_id, display_name, created_at, updated_at
                 FROM design_documents WHERE id = ?1",
                [&snapshot_id],
                |row| {
                    Ok(DesignSnapshotRecord {
                        id: row.get(0)?,
                        design_sha256: row.get(1)?,
                        ico_sha256: row.get(2)?,
                        ico_path: row.get(3)?,
                        design_json: row.get(4)?,
                        source_icon_id: row.get(5)?,
                        display_name: row.get(6)?,
                        created_at: row.get(7)?,
                        updated_at: row.get(8)?,
                    })
                },
            )
            .map_err(|e| format!("Failed loading recorded design snapshot: {e}"))?;

        tx.commit()
            .map_err(|e| format!("Failed committing design snapshot: {e}"))?;
        Ok(record)
    }

    pub fn link_folders_to_design(
        &self,
        folder_paths: &[String],
        ico_sha256: &str,
        design_id: &str,
        source_icon_id: Option<&str>,
        operation_id: Option<&str>,
    ) -> Result<(), String> {
        if folder_paths.is_empty() {
            return Ok(());
        }
        let now = now_unix_secs();
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed starting folder design link transaction: {e}"))?;

        for folder_path in folder_paths {
            let folder_key = canonical_folder_key(folder_path);
            tx.execute(
                "INSERT INTO folder_design_links (
                     folder_key, ico_sha256, design_id, folder_path,
                     source_icon_id, operation_id, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(folder_key, ico_sha256) DO UPDATE SET
                     design_id = excluded.design_id,
                     folder_path = excluded.folder_path,
                     source_icon_id = excluded.source_icon_id,
                     operation_id = excluded.operation_id,
                     updated_at = excluded.updated_at",
                params![
                    folder_key,
                    ico_sha256,
                    design_id,
                    folder_path,
                    source_icon_id,
                    operation_id,
                    now
                ],
            )
            .map_err(|e| format!("Failed linking folder to design: {e}"))?;
        }

        tx.commit()
            .map_err(|e| format!("Failed committing folder design links: {e}"))?;
        Ok(())
    }

    pub fn lookup_folder_design_id(
        &self,
        folder_path: &str,
        ico_sha256: &str,
    ) -> Result<Option<String>, String> {
        let conn = self.connect()?;
        let folder_key = canonical_folder_key(folder_path);
        conn.query_row(
            "SELECT design_id FROM folder_design_links WHERE folder_key = ?1 AND ico_sha256 = ?2",
            params![folder_key, ico_sha256],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| format!("Failed looking up folder design id: {e}"))
    }

    pub fn restore_folder_design_link_by_id(
        &self,
        folder_path: &str,
        ico_sha256: &str,
        design_id: &str,
        operation_id: Option<&str>,
    ) -> Result<(), String> {
        let conn = self.connect()?;
        let source_icon_id: Option<String> = conn
            .query_row(
                "SELECT source_icon_id FROM design_documents WHERE id = ?1",
                [design_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| format!("Failed checking design snapshot for restore: {e}"))?
            .flatten();

        let exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM design_documents WHERE id = ?1",
                [design_id],
                |row| row.get(0),
            )
            .map_err(|e| format!("Failed counting design snapshot for restore: {e}"))?;
        if exists == 0 {
            return Ok(());
        }
        drop(conn);

        self.link_folders_to_design(
            &[folder_path.to_string()],
            ico_sha256,
            design_id,
            source_icon_id.as_deref(),
            operation_id,
        )
    }

    pub fn lookup_design_for_folder_icon(
        &self,
        folder_path: &str,
        ico_sha256: &str,
    ) -> Result<Option<ResolvedDesignMatch>, String> {
        let conn = self.connect()?;
        let folder_key = canonical_folder_key(folder_path);

        if let Some((design_json, source_icon_id)) = conn
            .query_row(
                "SELECT d.design_json, l.source_icon_id
                 FROM folder_design_links l
                 JOIN design_documents d ON d.id = l.design_id
                 WHERE l.folder_key = ?1 AND l.ico_sha256 = ?2
                 ORDER BY l.updated_at DESC
                 LIMIT 1",
                params![folder_key, ico_sha256],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?)),
            )
            .optional()
            .map_err(|e| format!("Failed querying folder design link: {e}"))?
        {
            let (resolved_icon_id, resolved_icon_name, is_library_icon_current) =
                resolve_library_icon_status(&conn, source_icon_id.as_deref(), ico_sha256)?;
            return Ok(Some(ResolvedDesignMatch {
                design_json,
                ico_sha256: ico_sha256.to_string(),
                source_icon_id: resolved_icon_id,
                source_icon_name: resolved_icon_name,
                is_library_icon_current,
            }));
        }

        if let Some((design_json, source_icon_id)) = conn
            .query_row(
                "SELECT design_json, source_icon_id
                 FROM design_documents
                 WHERE ico_sha256 = ?1
                 ORDER BY updated_at DESC
                 LIMIT 1",
                [ico_sha256],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?)),
            )
            .optional()
            .map_err(|e| format!("Failed querying design snapshot by hash: {e}"))?
        {
            let (resolved_icon_id, resolved_icon_name, is_library_icon_current) =
                resolve_library_icon_status(&conn, source_icon_id.as_deref(), ico_sha256)?;
            return Ok(Some(ResolvedDesignMatch {
                design_json,
                ico_sha256: ico_sha256.to_string(),
                source_icon_id: resolved_icon_id,
                source_icon_name: resolved_icon_name,
                is_library_icon_current,
            }));
        }

        if let Some((icon_id, display_name, design_json)) = conn
            .query_row(
                "SELECT i.id, i.display_name, i.design_json
                 FROM icons i
                 JOIN icon_assets a ON a.id = i.asset_id
                 WHERE a.sha256 = ?1 AND i.design_json IS NOT NULL
                 ORDER BY i.updated_at DESC
                 LIMIT 1",
                [ico_sha256],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                },
            )
            .optional()
            .map_err(|e| format!("Failed querying library design by hash: {e}"))?
        {
            return Ok(Some(ResolvedDesignMatch {
                design_json,
                ico_sha256: ico_sha256.to_string(),
                source_icon_id: Some(icon_id),
                source_icon_name: Some(display_name),
                is_library_icon_current: true,
            }));
        }

        Ok(None)
    }

    pub fn find_design_for_icon_path(
        &self,
        ico_path: &Path,
    ) -> Result<Option<(String, Option<String>)>, String> {
        if !ico_path.is_file() {
            return Ok(None);
        }
        let ico_sha256 = compute_file_sha256(ico_path)?;
        let conn = self.connect()?;

        if let Some((design_json, source_icon_id)) = conn
            .query_row(
                "SELECT design_json, source_icon_id
                 FROM design_documents
                 WHERE ico_sha256 = ?1
                 ORDER BY updated_at DESC
                 LIMIT 1",
                [&ico_sha256],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?)),
            )
            .optional()
            .map_err(|e| format!("Failed querying design by icon path hash: {e}"))?
        {
            let (resolved_icon_id, _, _) =
                resolve_library_icon_status(&conn, source_icon_id.as_deref(), &ico_sha256)?;
            return Ok(Some((design_json, resolved_icon_id)));
        }

        if let Some((icon_id, design_json)) = conn
            .query_row(
                "SELECT i.id, i.design_json
                 FROM icons i
                 JOIN icon_assets a ON a.id = i.asset_id
                 WHERE a.sha256 = ?1 AND i.design_json IS NOT NULL
                 ORDER BY i.updated_at DESC
                 LIMIT 1",
                [&ico_sha256],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
            )
            .optional()
            .map_err(|e| format!("Failed querying library icon design by path hash: {e}"))?
        {
            return Ok(Some((design_json, Some(icon_id))));
        }

        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};
    use std::fs;
    use std::path::Path;
    use tempfile::tempdir;

    #[test]
    fn test_preserve_design_document_assets_survives_source_deletion() {
        let tmp = tempdir().unwrap();
        let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
        paths.ensure_layout().unwrap();

        let src_cover = tmp.path().join("cover_orig.png");
        let src_sticker = tmp.path().join("sticker_orig.png");
        RgbaImage::from_pixel(32, 24, Rgba([220, 40, 80, 255]))
            .save(&src_cover)
            .unwrap();
        RgbaImage::from_pixel(24, 24, Rgba([40, 180, 240, 255]))
            .save(&src_sticker)
            .unwrap();

        let input_json = serde_json::json!({
            "version": 1,
            "hue": 208,
            "saturation": 0.79,
            "lightness": 0.51,
            "customCoverPath": src_cover.to_string_lossy(),
            "coverDataUrl": null,
            "customStickerPath": src_sticker.to_string_lossy(),
            "customStickerDataUrl": null,
            "badgeText": "DOCS",
            "showBase": true,
            "showCover": true,
            "showSticker": true,
            "showText": true
        })
        .to_string();

        let preserved_json = preserve_design_document_assets(&paths, &input_json)
            .expect("should preserve referenced cover and sticker assets");

        fs::remove_file(&src_cover).unwrap();
        fs::remove_file(&src_sticker).unwrap();

        let parsed: serde_json::Value = serde_json::from_str(&preserved_json).unwrap();
        let preserved_cover = Path::new(parsed["customCoverPath"].as_str().unwrap());
        let preserved_sticker = Path::new(parsed["customStickerPath"].as_str().unwrap());

        assert!(preserved_cover.is_file());
        assert!(preserved_sticker.is_file());
        assert!(preserved_cover.starts_with(paths.design_assets_dir()));
        assert!(preserved_sticker.starts_with(paths.design_assets_dir()));
        assert!(
            parsed["coverDataUrl"]
                .as_str()
                .unwrap_or_default()
                .starts_with("data:image/png;base64,")
        );
        assert!(
            parsed["customStickerDataUrl"]
                .as_str()
                .unwrap_or_default()
                .starts_with("data:image/png;base64,")
        );
        assert_eq!(parsed["badgeText"].as_str(), Some("DOCS"));
    }

    #[test]
    fn test_persist_and_resolve_applied_design_without_library_save_and_across_restart() {
        let tmp = tempdir().unwrap();
        let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
        let store = StorageStore::open(paths.clone()).unwrap();

        let ico_path = tmp.path().join("designed.ico");
        fs::write(&ico_path, b"fake-ico-payload-v3").unwrap();
        let ico_sha = compute_file_sha256(&ico_path).unwrap();

        let folder_a = tmp.path().join("Projects");
        let moved_folder = tmp.path().join("Archive").join("ProjectsMoved");
        fs::create_dir_all(&folder_a).unwrap();
        fs::create_dir_all(&moved_folder).unwrap();

        let doc_json = serde_json::json!({
            "version": 1,
            "hue": 145,
            "saturation": 0.68,
            "lightness": 0.44,
            "selectedEmoji": "🚀",
            "badgeText": "LAUNCH",
            "showBase": true,
            "showCover": false,
            "showSticker": true,
            "showText": true,
            "stickerTintHex": null
        })
        .to_string();

        let snapshot = store
            .record_design_snapshot(
                &doc_json,
                &ico_sha,
                Some(ico_path.to_string_lossy().as_ref()),
                None,
                None,
            )
            .unwrap();
        store
            .link_folders_to_design(
                &[folder_a.to_string_lossy().to_string()],
                &ico_sha,
                &snapshot.id,
                None,
                Some("op_test_1"),
            )
            .unwrap();

        drop(store);

        let reopened = StorageStore::open(paths).unwrap();
        let resolved = reopened
            .lookup_design_for_folder_icon(folder_a.to_string_lossy().as_ref(), &ico_sha)
            .unwrap()
            .expect("should resolve applied design after restart");
        let parsed: serde_json::Value = serde_json::from_str(&resolved.design_json).unwrap();
        assert_eq!(parsed["hue"].as_i64(), Some(145));
        assert_eq!(parsed["badgeText"].as_str(), Some("LAUNCH"));
        assert!(parsed["stickerTintHex"].is_null());
        assert!(!resolved.is_library_icon_current);
        assert!(resolved.source_icon_id.is_none());

        let moved_resolved = reopened
            .lookup_design_for_folder_icon(moved_folder.to_string_lossy().as_ref(), &ico_sha)
            .unwrap()
            .expect("should resolve moved folder via content hash fallback");
        assert_eq!(moved_resolved.ico_sha256, ico_sha);

        let legacy_miss = reopened
            .lookup_design_for_folder_icon(folder_a.to_string_lossy().as_ref(), "0000legacyhash")
            .unwrap();
        assert!(legacy_miss.is_none());
    }
}
