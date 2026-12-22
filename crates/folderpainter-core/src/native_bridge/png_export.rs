//! User-requested PNG export for exportable My Icons items and collections.
//! Personal-community sources remain strictly non-exportable.
use super::NativeBridge;
use super::community_gallery::sanitize_segment;
use crate::commands::icon_convert::{MAX_PREVIEW_FILE_BYTES, decode_image_path_sniffed};
use crate::storage::library::{LibraryIconView, LibraryQuery};
use std::collections::HashSet;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct PngExportReport {
    pub exported: usize,
    pub skipped: usize,
    pub warnings: Vec<String>,
    pub output_dir: PathBuf,
}

fn is_non_exportable(icon: &LibraryIconView) -> bool {
    let provider = icon.provider_id.to_ascii_lowercase();
    let source = icon.source_type.to_ascii_lowercase();
    provider.contains("folder11")
        || provider.contains("minecraft11")
        || provider.contains("personal")
        || source.contains("personal")
}

fn unique_png_path(dir: &Path, stem: &str, used: &mut HashSet<String>) -> PathBuf {
    let base = sanitize_segment(stem);
    let mut candidate = base.clone();
    let mut n = 2usize;
    while !used.insert(candidate.to_ascii_lowercase())
        || dir.join(format!("{candidate}.png")).exists()
    {
        candidate = format!("{base} ({n})");
        n += 1;
    }
    dir.join(format!("{candidate}.png"))
}

fn export_slice(icons: Vec<LibraryIconView>, target_dir: &Path) -> Result<PngExportReport, String> {
    if !target_dir.is_absolute() {
        return Err("Choose an absolute destination folder for PNG export.".into());
    }
    fs::create_dir_all(target_dir)
        .map_err(|e| format!("Couldn't create PNG export folder: {e}"))?;
    let mut used = HashSet::new();
    let mut exported = 0usize;
    let mut skipped = 0usize;
    let mut warnings = Vec::new();
    for icon in icons {
        if is_non_exportable(&icon) {
            skipped += 1;
            warnings.push(format!(
                "Skipped {} (upstream source is not exportable).",
                icon.display_name
            ));
            continue;
        }
        if !icon.file_exists {
            skipped += 1;
            warnings.push(format!(
                "Skipped {} (icon file missing).",
                icon.display_name
            ));
            continue;
        }
        let image =
            match decode_image_path_sniffed(Path::new(&icon.file_path), MAX_PREVIEW_FILE_BYTES) {
                Ok(img) => img,
                Err(err) => {
                    skipped += 1;
                    warnings.push(format!("Skipped {} ({err}).", icon.display_name));
                    continue;
                }
            };
        let mut encoded = Vec::new();
        if let Err(err) = image::DynamicImage::ImageRgba8(image)
            .write_to(&mut io::Cursor::new(&mut encoded), image::ImageFormat::Png)
        {
            skipped += 1;
            warnings.push(format!("Skipped {} ({err}).", icon.display_name));
            continue;
        }
        let dest = unique_png_path(target_dir, &icon.display_name, &mut used);
        let mut temp = match tempfile::NamedTempFile::new_in(target_dir) {
            Ok(t) => t,
            Err(err) => {
                skipped += 1;
                warnings.push(format!("Skipped {} ({err}).", icon.display_name));
                continue;
            }
        };
        if let Err(err) = temp
            .write_all(&encoded)
            .and_then(|()| temp.as_file().sync_all())
        {
            skipped += 1;
            warnings.push(format!("Skipped {} ({err}).", icon.display_name));
            continue;
        }
        if let Err(err) = temp.persist(&dest) {
            skipped += 1;
            warnings.push(format!("Skipped {} ({}).", icon.display_name, err.error));
            continue;
        }
        exported += 1;
    }
    Ok(PngExportReport {
        exported,
        skipped,
        warnings,
        output_dir: target_dir.to_path_buf(),
    })
}

impl NativeBridge {
    pub fn export_icons_as_png(
        &self,
        icon_ids: &[String],
        target_dir: &Path,
    ) -> Result<PngExportReport, String> {
        let _guard = self.lock()?;
        if icon_ids.is_empty() {
            return Err("Select at least one icon to export.".into());
        }
        let wanted: HashSet<&str> = icon_ids.iter().map(String::as_str).collect();
        let icons = self
            .store()
            .query_library_icons(&LibraryQuery::default())?
            .into_iter()
            .filter(|icon| wanted.contains(icon.id.as_str()))
            .collect();
        export_slice(icons, target_dir)
    }

    pub fn export_collection_as_png(
        &self,
        collection_id: &str,
        target_dir: &Path,
    ) -> Result<PngExportReport, String> {
        let _guard = self.lock()?;
        let collection_name = self
            .store()
            .list_collections()?
            .into_iter()
            .find(|c| c.id == collection_id)
            .map(|c| c.name)
            .ok_or_else(|| "Collection no longer exists.".to_string())?;
        let icons = self.store().query_library_icons(&LibraryQuery {
            collection_id: Some(collection_id.to_owned()),
            ..Default::default()
        })?;
        let subdir = target_dir.join(sanitize_segment(&collection_name));
        export_slice(icons, &subdir)
    }
}
