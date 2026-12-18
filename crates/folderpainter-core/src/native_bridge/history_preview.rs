//! Small, read-only previews of actual journal records. Never open a folder or
//! an ICO path mentioned by the journal: files can move, change, or be remote.
use super::*;
use crate::commands::icon_convert::{MAX_IMPORT_FILE_BYTES, validate_ico_container};
use crate::shell::desktop_ini::parse_icon_entry;
use image::{ImageFormat, ImageReader, Limits, RgbaImage};
use rusqlite::{Connection, OpenFlags, OptionalExtension, Row, params};
use std::io::Cursor;
use std::time::Duration;

pub const HISTORY_CARDS_PER_PAGE: usize = 8;
pub const HISTORY_FOLDERS_PER_PAGE: usize = 10;
const MAX_PNG_URL: usize = 1_500_000;
const SIDE: u32 = 64;

#[derive(Debug, Clone)]
pub enum SnapshotIcon {
    DefaultFolder,
    Recorded(Arc<RgbaImage>),
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transition {
    Applied,
    Undone,
    Unchanged,
    Unknown,
}

#[derive(Debug, Clone)]
pub struct IconDiff {
    pub before: SnapshotIcon,
    pub after: SnapshotIcon,
    pub transition: Transition,
}

#[derive(Debug)]
pub struct FolderDiff {
    pub folder_path: String,
    pub state: String,
    pub error: Option<String>,
    pub icons: IconDiff,
}

#[derive(Debug)]
pub struct FolderDiffPage {
    pub operation_id: String,
    pub folder_count: usize,
    pub page: usize,
    pub rows: Vec<FolderDiff>,
}

struct Header {
    action: String,
    target: Option<String>,
    applied: SnapshotIcon,
}

struct Item {
    folder_path: String,
    state: String,
    error: Option<String>,
    prior: Option<String>,
    prior_index: Option<i32>,
    portable_ico: Option<Vec<u8>>,
    prior_design: Option<String>,
    has_snapshot: bool,
    target: Option<String>,
}

fn ready(pixels: RgbaImage) -> SnapshotIcon {
    let (w, h) = pixels.dimensions();
    if w == 0 || h == 0 {
        return SnapshotIcon::Unavailable;
    }
    let pixels = if w.max(h) > SIDE {
        let scale = |n: u32| (n * SIDE / w.max(h)).max(1);
        image::imageops::resize(
            &pixels,
            scale(w),
            scale(h),
            image::imageops::FilterType::Triangle,
        )
    } else {
        pixels
    };
    SnapshotIcon::Recorded(Arc::new(pixels))
}

fn stored_png(value: Option<&str>) -> SnapshotIcon {
    let Some(value) = value.filter(|url| url.len() <= MAX_PNG_URL) else {
        return SnapshotIcon::Unavailable;
    };
    let Ok(raw) = NativeBridge::decode_preview(value) else {
        return SnapshotIcon::Unavailable;
    };
    // Don't send untrusted compressed images to the UI. Decode at bounded
    // dimensions now, even if the old preview column contains malformed PNG.
    let mut reader = ImageReader::with_format(Cursor::new(raw), ImageFormat::Png);
    let mut limits = Limits::default();
    limits.max_image_width = Some(512);
    limits.max_image_height = Some(512);
    limits.max_alloc = Some(5 * 1024 * 1024);
    reader.limits(limits);
    match reader.decode() {
        Ok(image) => ready(image.into_rgba8()),
        Err(_) => SnapshotIcon::Unavailable,
    }
}

fn recorded_portable(reference: &str, folder: &str) -> bool {
    // These are textual comparisons. Do not expand env vars, canonicalize,
    // test for existence, or otherwise touch the referenced folder.
    let reference = reference.replace('/', "\\").to_lowercase();
    let file = undo::PORTABLE_ICON_FILENAME;
    reference == file
        || reference == format!(".\\{file}")
        || reference
            == format!(
                "{}\\{file}",
                canonical_folder_key(folder).trim_end_matches('\\')
            )
}

fn prior_design_preview(
    db: &Connection,
    id: &str,
    cache: &mut HashMap<String, SnapshotIcon>,
) -> Result<SnapshotIcon, rusqlite::Error> {
    if let Some(cached) = cache.get(id) {
        return Ok(cached.clone());
    }
    // The item captured previous_design_id by the original ICO's SHA-256
    // before mutation. design_documents identities are immutable by (design
    // digest, ICO digest), even when their file paths later change. Recover a
    // preview captured with the exact same applied_design_id, not with a
    // matching folder/file *name* or mutable latest design link.
    let raw: Option<String> = db
        .query_row(
            "SELECT o.preview_data_url
             FROM operation_items i
             JOIN operations o ON o.id = i.operation_id
             JOIN design_documents d ON d.id = i.applied_design_id
             WHERE d.id = ?1
               AND o.action_type = 'apply'
               AND i.applied_icon = o.target_icon
               AND i.state IN ('applied', 'undone')
               AND length(CAST(o.preview_data_url AS BLOB)) <= ?2
             ORDER BY o.created_at DESC, o.id DESC LIMIT 1",
            params![id, MAX_PNG_URL as i64],
            |r| r.get(0),
        )
        .optional()?;
    let snapshot = stored_png(raw.as_deref());
    cache.insert(id.to_owned(), snapshot.clone());
    Ok(snapshot)
}

fn diff(
    db: &Connection,
    header: &Header,
    item: &Item,
    cache: &mut HashMap<String, SnapshotIcon>,
) -> Result<IconDiff, rusqlite::Error> {
    let previous = match item.prior.as_deref() {
        None if item.has_snapshot => SnapshotIcon::DefaultFolder,
        None => SnapshotIcon::Unavailable,
        Some(reference) => {
            let (path, idx) = parse_icon_entry(reference);
            if path.is_empty() || idx.or(item.prior_index).unwrap_or(0) != 0 {
                SnapshotIcon::Unavailable
            } else {
                let portable = item
                    .portable_ico
                    .as_deref()
                    .filter(|_| recorded_portable(&path, &item.folder_path))
                    .and_then(|raw| validate_ico_container(raw).ok())
                    .map(|(_, _, pixels)| ready(pixels));
                match (portable, item.prior_design.as_deref()) {
                    (Some(recorded), _) => recorded,
                    (None, Some(id)) => prior_design_preview(db, id, cache)?,
                    (None, None) => SnapshotIcon::Unavailable,
                }
            }
        }
    };
    let forward = || match header.action.as_str() {
        "restore" => SnapshotIcon::DefaultFolder,
        "apply" if item.target.is_some() && item.target == header.target => header.applied.clone(),
        _ => SnapshotIcon::Unavailable,
    };
    let (before, after, transition) = match item.state.as_str() {
        "applied" => (previous, forward(), Transition::Applied),
        "undone" => (forward(), previous, Transition::Undone),
        "rolled_back" | "skipped" => (previous.clone(), previous, Transition::Unchanged),
        _ => (previous, SnapshotIcon::Unavailable, Transition::Unknown),
    };
    Ok(IconDiff {
        before,
        after,
        transition,
    })
}

fn read_header(db: &Connection, id: &str) -> Result<Option<Header>, rusqlite::Error> {
    let record: Option<(String, Option<String>, Option<String>)> = db
        .query_row(
            "SELECT action_type, target_icon,
                    CASE WHEN length(CAST(preview_data_url AS BLOB)) <= ?2 THEN preview_data_url END
               FROM operations WHERE id = ?1",
            params![id, MAX_PNG_URL as i64],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    Ok(record.map(|(action, target, preview)| Header {
        action,
        target,
        applied: stored_png(preview.as_deref()),
    }))
}

// Project only bounded values and the rows being rendered. In particular
// don't call get_operation_items() just to show a page of preview cards.
const ITEMS: &str = "
    SELECT folder_path, state, error_message, original_icon_resource, original_icon_index,
           CASE WHEN original_portable_ico_existed AND length(original_portable_ico_raw) <= ?2
                THEN original_portable_ico_raw END,
           previous_design_id,
           (original_desktop_ini_raw IS NOT NULL OR applied_desktop_ini_raw IS NOT NULL),
           applied_icon
      FROM operation_items WHERE operation_id = ?1
      ORDER BY CASE WHEN ?3 AND error_message IS NOT NULL THEN 0 ELSE 1 END, item_order
      LIMIT ?4 OFFSET ?5";

fn read_item(row: &Row<'_>) -> rusqlite::Result<Item> {
    Ok(Item {
        folder_path: row.get(0)?,
        state: row.get(1)?,
        error: row.get(2)?,
        prior: row.get(3)?,
        prior_index: row.get(4)?,
        portable_ico: row.get(5)?,
        prior_design: row.get(6)?,
        has_snapshot: row.get(7)?,
        target: row.get(8)?,
    })
}

impl NativeBridge {
    fn history_read_conn(&self) -> Result<Connection, String> {
        let db = Connection::open_with_flags(
            self.store().paths.db_path(),
            OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .map_err(|err| format!("Can't read folder history: {err}"))?;
        db.busy_timeout(Duration::from_secs(1))
            .map_err(|err| format!("Can't read folder history: {err}"))?;
        Ok(db)
    }

    /// A representative first recorded folder from each requested operation.
    /// The view names the representative when the entry affects a batch.
    pub fn history_icon_summaries(
        &self,
        operation_ids: &[String],
    ) -> Result<Vec<(String, FolderDiff)>, String> {
        if operation_ids.len() > HISTORY_CARDS_PER_PAGE + 1 {
            return Err("Choose one page of history.".into());
        }
        let mut db = self.history_read_conn()?;
        let read = || "Can't load saved history previews.".to_string();
        let tx = db.transaction().map_err(|_| read())?;
        let mut stmt = tx.prepare_cached(ITEMS).map_err(|_| read())?;
        let mut out = Vec::new();
        let mut cache = HashMap::new();
        for id in operation_ids {
            let Some(header) = read_header(&tx, id).map_err(|_| read())? else {
                continue;
            };
            let item = stmt
                .query_row(
                    params![id, MAX_IMPORT_FILE_BYTES as i64, false, 1, 0],
                    read_item,
                )
                .optional()
                .map_err(|_| read())?;
            if let Some(item) = item {
                let icons = diff(&tx, &header, &item, &mut cache).map_err(|_| read())?;
                out.push((
                    id.clone(),
                    FolderDiff {
                        folder_path: item.folder_path,
                        state: item.state,
                        error: item.error,
                        icons,
                    },
                ));
            }
        }
        Ok(out)
    }

    pub fn history_icon_folder_page(
        &self,
        operation_id: &str,
        requested: usize,
    ) -> Result<FolderDiffPage, String> {
        let mut db = self.history_read_conn()?;
        let read = || "Can't read the recorded results for this operation.".to_string();
        let tx = db.transaction().map_err(|_| read())?;
        let header = read_header(&tx, operation_id)
            .map_err(|_| read())?
            .ok_or("No such operation was recorded.")?;
        let count: i64 = tx
            .query_row(
                "SELECT count(*) FROM operation_items WHERE operation_id = ?1",
                [operation_id],
                |row| row.get(0),
            )
            .map_err(|_| read())?;
        let count = usize::try_from(count).map_err(|_| read())?;
        if count == 0 {
            return Err("No folder changes were recorded for this operation.".into());
        }
        let page = requested.min(count.div_ceil(HISTORY_FOLDERS_PER_PAGE) - 1);
        let mut stmt = tx.prepare_cached(ITEMS).map_err(|_| read())?;
        let mut rows = stmt
            .query(params![
                operation_id,
                MAX_IMPORT_FILE_BYTES as i64,
                true,
                HISTORY_FOLDERS_PER_PAGE as i64,
                (page * HISTORY_FOLDERS_PER_PAGE) as i64,
            ])
            .map_err(|_| read())?;
        let mut items = Vec::with_capacity(HISTORY_FOLDERS_PER_PAGE);
        let mut cache = HashMap::new();
        while let Some(r) = rows.next().map_err(|_| read())? {
            let result = read_item(r).map_err(|_| read())?;
            let icons = diff(&tx, &header, &result, &mut cache).map_err(|_| read())?;
            items.push(FolderDiff {
                folder_path: result.folder_path,
                state: result.state,
                error: result.error,
                icons,
            });
        }
        Ok(FolderDiffPage {
            operation_id: operation_id.to_owned(),
            folder_count: count,
            page,
            rows: items,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::db::NewOperationItem;
    use std::fs;
    use tempfile::tempdir;

    fn fixture() -> (tempfile::TempDir, NativeBridge, PathBuf) {
        let home = tempdir().unwrap();
        let paths = AppPaths::with_roots(home.path().join("data"), home.path().join("legacy"));
        let folder = home.path().join("Disposable folder");
        fs::create_dir(&folder).unwrap();
        (home, NativeBridge::open_with_paths(paths).unwrap(), folder)
    }

    fn one(bridge: &NativeBridge, id: &str) -> FolderDiff {
        bridge
            .history_icon_folder_page(id, 0)
            .unwrap()
            .rows
            .remove(0)
    }

    fn custom(icon: &SnapshotIcon) -> &RgbaImage {
        let SnapshotIcon::Recorded(rgba) = icon else {
            panic!("expected recorded image, got {icon:?}");
        };
        assert!(rgba.width() <= SIDE && rgba.height() <= SIDE);
        rgba
    }

    #[test]
    fn actual_tracked_apply_undo_redo_uses_journal_endpoints() {
        let (_home, b, folder) = fixture();
        let c = NativeBridge::presets();
        let first = b.apply_color(&folder, &c[1], false, false).unwrap();
        let first_diff = one(&b, &first.operation_id).icons;
        assert!(matches!(first_diff.before, SnapshotIcon::DefaultFolder));
        assert_eq!(first_diff.transition, Transition::Applied);
        let second = b.apply_color(&folder, &c[8], false, false).unwrap();
        let id = &second.operation_id;
        let diff = one(&b, id).icons;
        assert_eq!(custom(&diff.before), custom(&first_diff.after));
        assert_ne!(custom(&diff.before), custom(&diff.after));
        let after = custom(&diff.after).clone();

        assert_eq!(b.undo(Some(id)).unwrap().status, "completed");
        let undone = one(&b, id).icons;
        assert_eq!(undone.transition, Transition::Undone);
        assert_eq!(custom(&undone.before), &after);
        assert_eq!(custom(&undone.after), custom(&first_diff.after));
        let previews = b.history_icon_summaries(std::slice::from_ref(id)).unwrap();
        assert_eq!(previews[0].1.icons.transition, Transition::Undone);

        assert_eq!(b.redo().unwrap().status, "completed");
        let redone = one(&b, id).icons;
        assert_eq!(redone.transition, Transition::Applied);
        assert_eq!(custom(&redone.before), custom(&first_diff.after));
        assert_eq!(custom(&redone.after), &after);
    }

    #[test]
    fn portable_restore_uses_embedded_snapshot_not_the_current_ico() {
        let (_home, b, folder) = fixture();
        let applied = b
            .apply_color(&folder, &NativeBridge::presets()[2], false, true)
            .unwrap();
        let applied_thumb = one(&b, &applied.operation_id).icons.after;
        let restore = b.restore(&folder, false).unwrap();
        // The actual file is intentionally gone. No stat or read of it can
        // recover a preview; only bytes captured by the journal can.
        assert!(!folder.join(undo::PORTABLE_ICON_FILENAME).exists());
        let result = one(&b, &restore.operation_id);
        assert_eq!(custom(&result.icons.before), custom(&applied_thumb));
        assert!(matches!(result.icons.after, SnapshotIcon::DefaultFolder));
        assert_eq!(result.icons.transition, Transition::Applied);
        assert!(!folder.join("desktop.ini").exists());
    }

    #[test]
    fn unavailable_lazy_previews_never_follow_paths_and_fail_closed() {
        let (home, b, folder) = fixture();
        let path = home.path().join("foreign.ico");
        let color = &NativeBridge::presets()[3];
        let ico = color_icons::build_preset_ico_bytes(color.hue, color.saturation, color.lightness)
            .unwrap();
        fs::write(&path, &ico).unwrap();
        let target = r"\\untrusted.invalid\icons\paint.ico";
        let item = |reference: String| NewOperationItem {
            folder_path: folder.to_string_lossy().into_owned(),
            original_icon_resource: Some(reference),
            original_portable_ico_existed: true,
            original_portable_ico_raw: Some(ico.clone()),
            applied_icon: Some(target.into()),
            ..Default::default()
        };
        let op = b
            .store()
            .begin_operation(
                "apply",
                folder.to_str().unwrap(),
                "Disposable",
                Some(target),
                false,
                Some("https://untrusted.invalid/pretend-icon.png"),
                &[
                    item(path.to_string_lossy().into_owned()),
                    item(r"\\other.invalid\.folderpainter.ico".into()),
                    item(".folderpainter.ico,5".into()),
                ],
            )
            .unwrap();
        b.store()
            .update_items_batch(
                &op.item_ids
                    .iter()
                    .map(|id| (*id, "applied", Some(vec![1]), None))
                    .collect::<Vec<_>>(),
            )
            .unwrap();
        let result = b.history_icon_folder_page(&op.operation_id, 0).unwrap();
        for r in result.rows {
            assert!(matches!(r.icons.before, SnapshotIcon::Unavailable));
            assert!(matches!(r.icons.after, SnapshotIcon::Unavailable));
        }
        assert_eq!(fs::read(path).unwrap(), ico);
        assert!(fs::read_dir(folder).unwrap().next().is_none());
    }

    #[test]
    fn paged_detail_sorts_real_errors_first_and_does_not_claim_failed_changes() {
        let (_home, b, folder) = fixture();
        let path_at = |idx| folder.join(format!("long fixture folder {} {idx:02}", "z".repeat(80)));
        let items: Vec<_> = (0..26)
            .map(|i| NewOperationItem {
                folder_path: path_at(i).to_string_lossy().into_owned(),
                ..Default::default()
            })
            .collect();
        let op = b
            .store()
            .begin_operation(
                "restore",
                folder.to_str().unwrap(),
                "Fixture",
                None,
                true,
                None,
                &items,
            )
            .unwrap();
        b.store()
            .update_items_batch(&[
                (
                    op.item_ids[15],
                    "rollback_failed",
                    None,
                    Some("Synthetic rollback failure".into()),
                ),
                (op.item_ids[21], "rolled_back", Some(vec![1]), None),
                (op.item_ids[22], "skipped", None, Some("Cancelled".into())),
            ])
            .unwrap();
        let first = b.history_icon_folder_page(&op.operation_id, 0).unwrap();
        assert_eq!(first.folder_count, 26);
        assert_eq!(first.rows.len(), HISTORY_FOLDERS_PER_PAGE);
        assert_eq!(first.rows[0].folder_path, path_at(15).to_str().unwrap());
        assert_eq!(first.rows[0].icons.transition, Transition::Unknown);
        assert!(matches!(
            first.rows[0].icons.after,
            SnapshotIcon::Unavailable
        ));
        assert_eq!(first.rows[1].icons.transition, Transition::Unchanged);
        let last = b
            .history_icon_folder_page(&op.operation_id, usize::MAX)
            .unwrap();
        assert_eq!(last.page, 2);
        assert_eq!(last.rows.len(), 6);
        assert_eq!(
            last.rows.last().unwrap().folder_path,
            path_at(25).to_str().unwrap()
        );
        let cards = b
            .history_icon_summaries(std::slice::from_ref(&op.operation_id))
            .unwrap();
        assert_eq!(cards[0].1.folder_path, path_at(0).to_str().unwrap());
        assert!(
            b.history_icon_summaries(&vec![op.operation_id; HISTORY_CARDS_PER_PAGE + 2])
                .is_err()
        );
    }

    #[test]
    fn invalid_or_large_preview_is_unavailable() {
        use image::ImageEncoder;
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(&vec![0; 513 * 4], 513, 1, image::ExtendedColorType::Rgba8)
            .unwrap();
        let url = format!("data:image/png;base64,{}", color_icons::base64_encode(&png));
        assert!(matches!(stored_png(Some(&url)), SnapshotIcon::Unavailable));
        assert!(matches!(
            stored_png(Some(&"x".repeat(MAX_PNG_URL + 1))),
            SnapshotIcon::Unavailable
        ));
    }
}
