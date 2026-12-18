//! Conservative v0.4.1 designer review. This module never saves, substitutes
//! a typeface, follows a path stored in a document, or grants update authority.
use super::{DesignOptions, NativeBridge};
use crate::commands::color_icons::{encode_multi_res_ico, encode_png_data_url};
use crate::commands::icon_convert::MAX_IMPORT_FILE_BYTES;
use crate::shell::attributes::is_reparse_point_or_symlink;
use crate::storage::library::sha256_hex;
use image::{ImageFormat, ImageReader, Limits, RgbaImage};
use serde_json::{Value, json};
use std::fmt;
use std::fs::File;
use std::io::{Cursor, Read};
use std::path::{Component, Path};

const DESIGN_LIMIT: usize = 20 * 1024 * 1024;
const ICO_SIZES: [u32; 4] = [256, 48, 32, 16];
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LegacyReviewError {
    UnsupportedDocument,
    DocumentUnreadable,
    SavedAssetUnavailable,
    ReviewUnavailable(String),
    SavedAssetChanged,
    ReviewedSourceChanged,
    UnsupportedAuthoredIco,
}

impl fmt::Display for LegacyReviewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::UnsupportedDocument => "This is not a supported v0.4.1 designer document.",
            Self::DocumentUnreadable => "The original design cannot be read. No changes were made.",
            Self::ReviewUnavailable(message) => message,
            Self::SavedAssetUnavailable => "The original icon is not a readable managed file. Keep the existing entry or choose its original ICO explicitly.",
            Self::SavedAssetChanged => "The original ICO no longer matches the saved icon. Re-import the expected file or keep this design unchanged.",
            Self::ReviewedSourceChanged => "The saved source changed since you selected this folder. Select it again, or open the old design in the original editor.",
            Self::UnsupportedAuthoredIco => "Exact re-edit checking requires the original FolderPainter ICO with 256, 48, 32 and 16 pixel PNG frames.",
        })
    }
}

impl std::error::Error for LegacyReviewError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LegacyFontStatus {
    NotUsed,
    DefaultFallbackStack,
    NotChecked,
    NamedFamilyFound,
    NamedFamilyMissing,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LegacyBadgeStyle {
    pub text: String,
    /// None means the old Segoe UI / Emoji / Symbol / sans-serif stack.
    pub requested_family: Option<String>,
    pub bold: bool,
    pub italic: bool,
    pub color: String,
    pub pixels: f64,
    pub offset_x: f64,
    pub offset_y: f64,
    pub visible: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegacyEditNotice {
    MissingCoverImage,
    MissingStickerImage,
    NonEmbeddedCoverImage,
    NonEmbeddedStickerImage,
    LegacyVectorNeedsOriginalEditor,
    LegacyEmojiNeedsOriginalEditor,
    StyledBadgeNeedsOriginalRaster,
    HiddenBadgeStaysInOriginal,
    StyledBadgeIsArtworkOnly,
    OriginalPixelsDidNotMatch,
    SourceCouldNotBeRendered,
}

impl LegacyEditNotice {
    pub fn message(self) -> &'static str {
        match self {
            Self::MissingCoverImage => {
                "The old cover image is not embedded. Find the original image or open this in v0.4.1."
            }
            Self::MissingStickerImage => {
                "The old sticker image is not embedded. Find the original image or open this in v0.4.1."
            }
            Self::NonEmbeddedCoverImage => {
                "The old cover points to a non-embedded source. This editor won't follow the reference."
            }
            Self::NonEmbeddedStickerImage => {
                "The old sticker points to a non-embedded source. This editor won't follow the reference."
            }
            Self::LegacyVectorNeedsOriginalEditor => {
                "Open this vector layer in v0.4.1 to keep its original artwork."
            }
            Self::LegacyEmojiNeedsOriginalEditor => {
                "Open this emoji layer in v0.4.1 to keep how its original font drew it."
            }
            Self::StyledBadgeNeedsOriginalRaster => {
                "The old saved badge has text settings but no original text image. Open it in v0.4.1 to edit its characters and font."
            }
            Self::HiddenBadgeStaysInOriginal => {
                "The original keeps its hidden badge and font settings. The verified copy cannot reveal that old badge."
            }
            Self::StyledBadgeIsArtworkOnly => {
                "Move, resize or rotate the exact badge artwork in a copy. Edit the original characters or font in v0.4.1."
            }
            Self::OriginalPixelsDidNotMatch => {
                "The reconstructed image doesn't match every original icon size. Keep the original, or open it in v0.4.1."
            }
            Self::SourceCouldNotBeRendered => {
                "A saved layer could not be rendered from its embedded source. The original icon is unchanged."
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LegacyDesignAssessment {
    pub badge: Option<LegacyBadgeStyle>,
    /// A family name match isn't a face, fallback, renderer, or pixel match.
    pub font_status: LegacyFontStatus,
    pub notices: Vec<LegacyEditNotice>,
    /// The stored flags explicitly disable base, cover and sticker. In
    /// this special case the visible ICO frame is already just the badge.
    pub has_isolated_visible_badge: bool,
}

impl LegacyDesignAssessment {
    pub fn font_note(&self) -> Option<String> {
        match self.font_status {
            LegacyFontStatus::NamedFamilyMissing => self.badge.as_ref()
                .and_then(|badge| badge.requested_family.as_deref())
                .map(|family| format!(
                    "The original requests “{family}”, but that family is not in the supplied font list. Use the original editor and font environment to edit the text."
                )),
            LegacyFontStatus::NamedFamilyFound => Some(
                "The family name is available, but this does not recover the original WebView's font fallback, glyph rasterization or shadow.".into()
            ),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegacyCopyMode {
    EditableLayers,
    VisibleLayersOnly,
    FrozenEmbeddedBadge,
    FrozenRecoveredBadge,
}

/// A new-copy editor seed, not an original-icon revision grant. All four
/// ICO variants matched, but frozen label text only edits as raster art.
#[derive(Debug, Clone)]
pub struct VerifiedLegacyCopy {
    pub mode: LegacyCopyMode,
    pub verified_ico_sizes: [u32; 4],
    options: DesignOptions,
}

impl VerifiedLegacyCopy {
    /// Seed a new authoring session; leave the text field blank when using
    /// the preserved artwork so GPUI does not rasterize different glyphs.
    pub fn into_copy_options(self) -> (DesignOptions, String) {
        (self.options, String::new())
    }
}

#[derive(Debug)]
pub struct LegacyDesignReview {
    pub original_preview_data_url: String,
    pub assessment: LegacyDesignAssessment,
    pub copy: Option<VerifiedLegacyCopy>,
}

pub fn assess_legacy_design(
    raw: &str,
    font_families: Option<&[String]>,
) -> Result<LegacyDesignAssessment, LegacyReviewError> {
    let doc = read_doc(raw)?;
    Ok(assess(&doc, font_families))
}

fn read_doc(raw: &str) -> Result<Value, LegacyReviewError> {
    if raw.len() > DESIGN_LIMIT {
        return Err(LegacyReviewError::DocumentUnreadable);
    }
    let doc: Value =
        serde_json::from_str(raw).map_err(|_| LegacyReviewError::DocumentUnreadable)?;
    if !doc.is_object()
        || doc["version"] != 1
        || doc.get("nativeDesignerVersion").is_some()
        || doc.get("nativeBadgeVersion").is_some()
        || doc.get("base").is_some()
        || doc.get("stickerLayers").is_some()
        || doc.get("sticker_layers").is_some()
    {
        return Err(LegacyReviewError::UnsupportedDocument);
    }
    // Legacy authoring saved real booleans, numbers and strings. Do not
    // accidentally treat malformed types as missing evidence on import.
    for key in [
        "showBase",
        "showCover",
        "showSticker",
        "showText",
        "badgeBold",
        "badgeItalic",
    ] {
        if doc.get(key).is_some_and(|v| !v.is_boolean()) {
            return Err(LegacyReviewError::DocumentUnreadable);
        }
    }
    for key in [
        "hue",
        "saturation",
        "lightness",
        "coverScale",
        "coverOffsetX",
        "coverOffsetY",
        "stickerScale",
        "stickerOffsetX",
        "stickerOffsetY",
        "stickerOpacity",
        "badgeScale",
        "badgeOffsetX",
        "badgeOffsetY",
    ] {
        if doc.get(key).is_some_and(|v| !v.is_number()) {
            return Err(LegacyReviewError::DocumentUnreadable);
        }
    }
    for key in [
        "coverFitMode",
        "coverDataUrl",
        "customCoverPath",
        "customStickerDataUrl",
        "customStickerPath",
        "selectedVectorId",
        "selectedEmoji",
        "badgeText",
        "badgeFont",
        "badgeColor",
        "textOverlayDataUrl",
        "stickerTintHex",
    ] {
        if doc.get(key).is_some_and(|v| !v.is_string() && !v.is_null()) {
            return Err(LegacyReviewError::DocumentUnreadable);
        }
    }
    Ok(doc)
}

fn field(doc: &Value, key: &str) -> Option<String> {
    doc[key]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
}

fn is_embedded(value: &str) -> bool {
    // The decoder still verifies real MIME/container, size and dimensions.
    value.starts_with("data:image/") && value.contains(";base64,")
}

fn assess(doc: &Value, font_families: Option<&[String]>) -> LegacyDesignAssessment {
    let show = |key: &str| doc[key].as_bool().unwrap_or(true);
    let badge = field(doc, "badgeText").map(|text| LegacyBadgeStyle {
        text,
        requested_family: field(doc, "badgeFont").map(|f| f.trim().to_string()),
        bold: doc["badgeBold"].as_bool().unwrap_or(true),
        italic: doc["badgeItalic"].as_bool().unwrap_or(false),
        color: field(doc, "badgeColor").unwrap_or_else(|| "#FFFFFF".into()),
        pixels: doc["badgeScale"].as_f64().unwrap_or(34.0).clamp(12.0, 96.0),
        offset_x: doc["badgeOffsetX"].as_f64().unwrap_or(0.0),
        offset_y: doc["badgeOffsetY"].as_f64().unwrap_or(0.0),
        visible: show("showText"),
    });
    let font_status = match badge.as_ref().map(|b| b.requested_family.as_deref()) {
        None => LegacyFontStatus::NotUsed,
        Some(None) => LegacyFontStatus::DefaultFallbackStack,
        Some(Some(_)) if font_families.is_none() => LegacyFontStatus::NotChecked,
        Some(Some(name))
            if font_families.is_some_and(|names| {
                names
                    .iter()
                    .any(|f| f.trim().to_lowercase() == name.to_lowercase())
            }) =>
        {
            LegacyFontStatus::NamedFamilyFound
        }
        Some(Some(_)) => LegacyFontStatus::NamedFamilyMissing,
    };

    let mut notices = Vec::new();
    for (embedded, path, missing, non_embedded) in [
        (
            "coverDataUrl",
            "customCoverPath",
            LegacyEditNotice::MissingCoverImage,
            LegacyEditNotice::NonEmbeddedCoverImage,
        ),
        (
            "customStickerDataUrl",
            "customStickerPath",
            LegacyEditNotice::MissingStickerImage,
            LegacyEditNotice::NonEmbeddedStickerImage,
        ),
    ] {
        match doc[embedded].as_str().filter(|s| !s.trim().is_empty()) {
            None if field(doc, path).is_some() => notices.push(missing),
            Some(v) if !is_embedded(v) => notices.push(non_embedded),
            _ => {}
        }
    }
    if field(doc, "selectedVectorId").is_some() {
        notices.push(LegacyEditNotice::LegacyVectorNeedsOriginalEditor);
    }
    if field(doc, "selectedEmoji").is_some() {
        notices.push(LegacyEditNotice::LegacyEmojiNeedsOriginalEditor);
    }
    if let Some(ref style) = badge {
        if !style.visible {
            notices.push(LegacyEditNotice::HiddenBadgeStaysInOriginal);
        } else if text_raster(doc).is_some() {
            notices.push(LegacyEditNotice::StyledBadgeIsArtworkOnly);
        } else {
            notices.push(LegacyEditNotice::StyledBadgeNeedsOriginalRaster);
        }
    }
    LegacyDesignAssessment {
        has_isolated_visible_badge: badge.as_ref().is_some_and(|s| s.visible)
            && !show("showBase")
            && !show("showCover")
            && !show("showSticker"),
        badge,
        font_status,
        notices,
    }
}

fn text_raster(doc: &Value) -> Option<&str> {
    doc["textOverlayDataUrl"]
        .as_str()
        .filter(|s| s.starts_with("data:image/png;base64,"))
}

fn u32_le(raw: &[u8]) -> usize {
    u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) as usize
}

// v0.4.1's own encoder writes four consecutive PNG frames at these sizes.
// Decoding only the largest frame can't prove Explorer's small icons match.
fn authored_frames(bytes: &[u8]) -> Result<Vec<RgbaImage>, LegacyReviewError> {
    let bad = || LegacyReviewError::UnsupportedAuthoredIco;
    let mut at = 6 + ICO_SIZES.len() * 16;
    if bytes.len() < at
        || bytes.len() as u64 > MAX_IMPORT_FILE_BYTES
        || bytes[..6] != [0, 0, 1, 0, 4, 0]
    {
        return Err(bad());
    }
    let mut frames = Vec::with_capacity(4);
    for (i, size) in ICO_SIZES.into_iter().enumerate() {
        let offset = 6 + i * 16;
        let entry = &bytes[offset..offset + 16];
        let dim = if size == 256 { 0 } else { size as u8 };
        let length = u32_le(&entry[8..12]);
        let position = u32_le(&entry[12..16]);
        if entry[..8] != [dim, dim, 0, 0, 1, 0, 32, 0] || position != at {
            return Err(bad());
        }
        let end = at
            .checked_add(length)
            .filter(|end| *end <= bytes.len())
            .ok_or_else(bad)?;
        let png = &bytes[at..end];
        if !png.starts_with(PNG_SIGNATURE) {
            return Err(bad());
        }
        let mut reader = ImageReader::with_format(Cursor::new(png), ImageFormat::Png);
        let mut limits = Limits::default();
        limits.max_image_width = Some(size);
        limits.max_image_height = Some(size);
        limits.max_alloc = Some(4 * 1024 * 1024);
        reader.limits(limits);
        let frame = reader.decode().map_err(|_| bad())?.to_rgba8();
        if frame.dimensions() != (size, size) {
            return Err(bad());
        }
        frames.push(frame);
        at = end;
    }
    if at != bytes.len() {
        return Err(bad());
    }
    Ok(frames)
}

/// Review a saved v0.4.1 document against already supplied bytes and the
/// recorded SHA. There are no filesystem, network, profile or write actions.
pub fn verify_legacy_appearance(
    raw: &str,
    original_ico: &[u8],
    recorded_sha256: &str,
    font_families: Option<&[String]>,
) -> Result<LegacyDesignReview, LegacyReviewError> {
    let doc = read_doc(raw)?;
    let mut assessment = assess(&doc, font_families);
    if original_ico.len() as u64 > MAX_IMPORT_FILE_BYTES {
        return Err(LegacyReviewError::UnsupportedAuthoredIco);
    }
    if !sha256_hex(original_ico).eq_ignore_ascii_case(recorded_sha256) {
        return Err(LegacyReviewError::SavedAssetChanged);
    }
    let original = authored_frames(original_ico)?;
    let original_preview_data_url =
        encode_png_data_url(&original[0]).map_err(|_| LegacyReviewError::UnsupportedAuthoredIco)?;
    let candidate = candidate(&doc, &assessment, &original[0], &original_preview_data_url);
    let copy = match candidate {
        Ok(Some((options, mode))) => {
            let rendered = NativeBridge::preview_design_canvas(&options)
                .ok()
                .and_then(|frame| encode_multi_res_ico(&frame).ok())
                .and_then(|bytes| authored_frames(&bytes).ok());
            if let Some(frames) = rendered {
                if frames == original {
                    if mode == LegacyCopyMode::FrozenRecoveredBadge {
                        assessment
                            .notices
                            .push(LegacyEditNotice::StyledBadgeIsArtworkOnly);
                    }
                    Some(VerifiedLegacyCopy {
                        options,
                        mode,
                        verified_ico_sizes: ICO_SIZES,
                    })
                } else {
                    assessment
                        .notices
                        .push(LegacyEditNotice::OriginalPixelsDidNotMatch);
                    None
                }
            } else {
                assessment
                    .notices
                    .push(LegacyEditNotice::SourceCouldNotBeRendered);
                None
            }
        }
        Ok(None) => None,
        Err(()) => {
            assessment
                .notices
                .push(LegacyEditNotice::SourceCouldNotBeRendered);
            None
        }
    };
    Ok(LegacyDesignReview {
        original_preview_data_url,
        assessment,
        copy,
    })
}

fn candidate(
    doc: &Value,
    assessment: &LegacyDesignAssessment,
    original: &RgbaImage,
    original_data: &str,
) -> Result<Option<(DesignOptions, LegacyCopyMode)>, ()> {
    let visible = assessment.badge.as_ref().is_some_and(|badge| badge.visible);
    let embedded = text_raster(doc);
    if visible && embedded.is_none() {
        if assessment.has_isolated_visible_badge && original.pixels().any(|pixel| pixel[3] > 0) {
            // With every other layer disabled, the 256 frame is the
            // original text raster, not a flattened multi-layer design.
            return Ok(Some((
                DesignOptions {
                    show_base: false,
                    show_cover: false,
                    show_sticker: false,
                    show_text: true,
                    text_overlay_data_url: Some(original_data.into()),
                    ..Default::default()
                },
                LegacyCopyMode::FrozenRecoveredBadge,
            )));
        }
        return Ok(None);
    }

    if assessment.notices.iter().any(|notice| {
        matches!(
            notice,
            LegacyEditNotice::MissingCoverImage
                | LegacyEditNotice::MissingStickerImage
                | LegacyEditNotice::NonEmbeddedCoverImage
                | LegacyEditNotice::NonEmbeddedStickerImage
                | LegacyEditNotice::LegacyVectorNeedsOriginalEditor
                | LegacyEditNotice::LegacyEmojiNeedsOriginalEditor
        )
    }) {
        return Ok(None);
    }

    // Existing native path handling accepts embedded layer assets. Remove
    // only the unsupported legacy text authoring fields from the candidate;
    // the caller retains the original untouched JSON and icon.
    let mut authored = doc.clone();
    authored["badgeText"] = Value::String(String::new());
    for (key, value) in [
        ("hue", 44.0),
        ("saturation", 0.98),
        ("lightness", 0.725),
        ("coverScale", 1.0),
        ("coverOffsetX", 0.0),
        ("coverOffsetY", 0.0),
        ("stickerScale", 0.5),
        ("stickerOffsetX", 0.0),
        ("stickerOffsetY", 10.0),
        ("stickerOpacity", 1.0),
    ] {
        if authored.get(key).is_none() {
            authored[key] = json!(value);
        }
    }
    // v0.4.1 had no rotation/pixel rescaling fields on its text plane.
    // Unknown JSON must not be mistaken for authored native transforms.
    if let Some(map) = authored.as_object_mut() {
        for key in [
            "textScale",
            "textOffsetX",
            "textOffsetY",
            "textRotationDeg",
            "text_scale",
            "text_offset_x",
            "text_offset_y",
            "text_rotation_deg",
            "coverRotationDeg",
            "cover_rotation_deg",
            "stickerRotationDeg",
            "sticker_rotation_deg",
            "text_overlay_data_url",
            "sticker_layers",
        ] {
            map.remove(key);
        }
    }
    let mode = if visible {
        LegacyCopyMode::FrozenEmbeddedBadge
    } else if assessment.badge.is_some() {
        authored["textOverlayDataUrl"] = Value::Null;
        LegacyCopyMode::VisibleLayersOnly
    } else {
        LegacyCopyMode::EditableLayers
    };
    let options = NativeBridge::load_design(&authored.to_string()).map_err(|_| ())?;
    Ok(Some((options, mode)))
}

impl NativeBridge {
    /// Review a managed library icon; there is no original-update grant.
    /// External legacy ICOs must be selected explicitly and supplied as bytes.
    pub fn review_legacy_saved_design(
        &self,
        icon_id: &str,
        font_families: Option<&[String]>,
    ) -> Result<LegacyDesignReview, LegacyReviewError> {
        self.review_legacy_asset(icon_id, None, font_families)
    }

    /// Reopen only a verified library source matched when the folder was
    /// selected. Neither the desktop.ini path nor old document paths are
    /// opened here. A changed source never seeds an inaccurate draft.
    pub fn review_tracked_legacy_saved_design(
        &self,
        icon_id: &str,
        expected_document: &str,
        expected_ico_sha256: &str,
        font_families: Option<&[String]>,
    ) -> Result<LegacyDesignReview, LegacyReviewError> {
        self.review_legacy_asset(
            icon_id,
            Some((expected_document, expected_ico_sha256)),
            font_families,
        )
    }

    fn review_legacy_asset(
        &self,
        icon_id: &str,
        expected_source: Option<(&str, &str)>,
        font_families: Option<&[String]>,
    ) -> Result<LegacyDesignReview, LegacyReviewError> {
        let _guard = self.lock().map_err(LegacyReviewError::ReviewUnavailable)?;
        let icon = self
            .library_icon(icon_id)
            .map_err(|_| LegacyReviewError::SavedAssetUnavailable)?;
        let raw = icon
            .design_json
            .as_deref()
            .ok_or(LegacyReviewError::UnsupportedDocument)?;
        if expected_source.is_some_and(|(doc, sha)| doc != raw || sha != icon.sha256) {
            return Err(LegacyReviewError::ReviewedSourceChanged);
        }
        // Validate the document before reading any asset.
        read_doc(raw)?;
        let root = self.store().paths.library_assets_dir();
        let path = managed_asset_path(&root, Path::new(&icon.file_path))?;
        let file = File::open(path).map_err(|_| LegacyReviewError::SavedAssetUnavailable)?;
        let mut ico = Vec::new();
        file.take(MAX_IMPORT_FILE_BYTES + 1)
            .read_to_end(&mut ico)
            .map_err(|_| LegacyReviewError::SavedAssetUnavailable)?;
        verify_legacy_appearance(raw, &ico, &icon.sha256, font_families)
    }
}

fn managed_asset_path(root: &Path, asset: &Path) -> Result<std::path::PathBuf, LegacyReviewError> {
    let unavailable = || LegacyReviewError::SavedAssetUnavailable;
    let relative = asset.strip_prefix(root).map_err(|_| unavailable())?;
    if !root.is_absolute()
        || relative.as_os_str().is_empty()
        || is_reparse_point_or_symlink(root)
        || !root.is_dir()
    {
        return Err(unavailable());
    }
    let mut at = root.to_path_buf();
    for component in relative.components() {
        let Component::Normal(name) = component else {
            return Err(unavailable());
        };
        at.push(name);
        if is_reparse_point_or_symlink(&at) {
            return Err(unavailable());
        }
    }
    if !at.is_file() {
        return Err(unavailable());
    }
    Ok(at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::icon_designer::render_designed_icon_bytes;
    use crate::storage::{
        library::{LibraryQuery, SaveIconInput},
        paths::AppPaths,
    };
    use image::Rgba;
    use tempfile::tempdir;

    fn synthetic_raster() -> RgbaImage {
        RgbaImage::from_fn(256, 256, |x, y| {
            if (100..154).contains(&x) && (137..163).contains(&y) {
                Rgba([18, 164, 239, 231])
            } else if (99..155).contains(&x) && (138..165).contains(&y) {
                Rgba([0, 0, 0, 58])
            } else {
                Rgba([0; 4])
            }
        })
    }

    fn saved_fixture(text_only: bool, visible: bool, embedded: bool) -> (String, Vec<u8>) {
        let layer = encode_png_data_url(&synthetic_raster()).unwrap();
        let options = DesignOptions {
            hue: 197.0,
            show_base: !text_only,
            show_cover: false,
            show_sticker: false,
            show_text: visible,
            text_overlay_data_url: Some(layer.clone()),
            ..Default::default()
        };
        let mut doc = json!({
            "version": 1, "hue": 197.0, "showBase": !text_only, "showCover": false,
            "showSticker": false, "showText": visible,
            "badgeText": "Archived\nwork", "badgeFont": "Original Lab Display",
            "badgeBold": false, "badgeItalic": true, "badgeColor": "#12A4EF",
            "badgeScale": 34.0, "badgeOffsetX": -8.0, "badgeOffsetY": 2.5,
        });
        if embedded {
            doc["textOverlayDataUrl"] = Value::String(layer);
        }
        (
            doc.to_string(),
            render_designed_icon_bytes(&options).unwrap().0,
        )
    }

    fn review(raw: &str, ico: &[u8]) -> LegacyDesignReview {
        verify_legacy_appearance(raw, ico, &sha256_hex(ico), Some(&["Segoe UI".into()])).unwrap()
    }

    #[test]
    fn composed_legacy_badge_keeps_exact_display_and_no_unfaithful_copy() {
        let (raw, ico) = saved_fixture(false, true, false);
        let reviewed = review(&raw, &ico);
        assert!(reviewed.copy.is_none());
        assert!(
            reviewed
                .assessment
                .notices
                .contains(&LegacyEditNotice::StyledBadgeNeedsOriginalRaster)
        );
        assert_eq!(
            reviewed.assessment.font_status,
            LegacyFontStatus::NamedFamilyMissing
        );
        assert!(
            reviewed
                .assessment
                .font_note()
                .unwrap()
                .contains("Original Lab Display")
        );
        let style = reviewed.assessment.badge.unwrap();
        assert!(style.italic);
        assert!(!style.bold);
        assert_eq!(style.text, "Archived\nwork");
        assert_eq!(style.offset_y, 2.5);
        let displayed = NativeBridge::decode_preview(&reviewed.original_preview_data_url).unwrap();
        assert_eq!(
            image::load_from_memory(&displayed).unwrap().to_rgba8(),
            authored_frames(&ico).unwrap()[0]
        );
        let matching_name = ["Original Lab Display".into()];
        let found =
            verify_legacy_appearance(&raw, &ico, &sha256_hex(&ico), Some(&matching_name)).unwrap();
        assert_eq!(
            found.assessment.font_status,
            LegacyFontStatus::NamedFamilyFound
        );
        assert!(found.copy.is_none());
        assert!(NativeBridge::load_design(&raw).is_err());
    }

    #[test]
    fn text_only_frozen_badge_can_be_opened_as_new_artwork_without_replacing_old_json_or_ico() {
        let (raw, ico) = saved_fixture(true, true, false);
        let reviewed = review(&raw, &ico);
        let copy = reviewed.copy.unwrap();
        assert_eq!(copy.mode, LegacyCopyMode::FrozenRecoveredBadge);
        assert_eq!(copy.verified_ico_sizes, ICO_SIZES);
        assert!(
            reviewed
                .assessment
                .notices
                .contains(&LegacyEditNotice::StyledBadgeIsArtworkOnly)
        );
        let (mut options, badge) = copy.into_copy_options();
        assert!(badge.is_empty());
        assert_eq!(
            authored_frames(&ico).unwrap()[0],
            NativeBridge::preview_design_canvas(&options).unwrap()
        );
        let original_layer = options.text_overlay_data_url.clone();
        options.text_rotation_deg = Some(25.0);
        assert_eq!(options.text_overlay_data_url, original_layer);
        let temp = tempdir().unwrap();
        let bridge = NativeBridge::open_with_paths(AppPaths::with_roots(
            temp.path().join("current"),
            temp.path().join("legacy"),
        ))
        .unwrap();
        let old = bridge
            .store()
            .save_icon_to_library(SaveIconInput {
                display_name: "Old badge".into(),
                ico_bytes: ico.clone(),
                design_json: Some(raw.clone()),
                source_type: "designed".into(),
                provider_id: "local-library".into(),
                ..Default::default()
            })
            .unwrap()
            .icon;
        let reported = bridge.review_legacy_saved_design(&old.id, None).unwrap();
        assert_eq!(
            reported.copy.as_ref().unwrap().mode,
            LegacyCopyMode::FrozenRecoveredBadge
        );
        assert!(
            bridge
                .review_tracked_legacy_saved_design(&old.id, &raw, &old.sha256, None)
                .unwrap()
                .copy
                .is_some()
        );
        let changed_document = format!(" {raw}");
        assert!(matches!(
            bridge.review_tracked_legacy_saved_design(
                &old.id,
                &changed_document,
                &old.sha256,
                None
            ),
            Err(LegacyReviewError::ReviewedSourceChanged)
        ));
        assert!(matches!(
            bridge.review_tracked_legacy_saved_design(&old.id, &raw, &"0".repeat(64), None),
            Err(LegacyReviewError::ReviewedSourceChanged)
        ));
        let new = bridge.save_design(&options).unwrap();
        assert_ne!(new.id, old.id);
        let old_entry = bridge.library_icon(&old.id).unwrap();
        assert_eq!(old_entry.design_json.as_deref(), Some(raw.as_str()));
        assert_eq!(std::fs::read(&old_entry.file_path).unwrap(), ico);
        let reopened = NativeBridge::load_design(new.design_json.as_deref().unwrap()).unwrap();
        assert_eq!(reopened.text_overlay_data_url, original_layer);
        assert_eq!(reopened.text_rotation_deg, Some(25.0));
        assert!(NativeBridge::badge_text(new.design_json.as_deref().unwrap()).is_none());
        assert_eq!(bridge.library(&LibraryQuery::default()).unwrap().len(), 2);
    }

    #[test]
    fn embedded_badge_art_and_a_hidden_badge_have_distinct_copy_limits() {
        let (raw, ico) = saved_fixture(false, true, true);
        let copy = review(&raw, &ico).copy.unwrap();
        assert_eq!(copy.mode, LegacyCopyMode::FrozenEmbeddedBadge);
        let (options, text) = copy.into_copy_options();
        assert!(text.is_empty());
        assert!(options.show_base);
        assert!(options.text_overlay_data_url.is_some());

        let (hidden, ico) = saved_fixture(false, false, false);
        let result = review(&hidden, &ico);
        assert!(
            result
                .assessment
                .notices
                .contains(&LegacyEditNotice::HiddenBadgeStaysInOriginal)
        );
        let copy = result.copy.unwrap();
        assert_eq!(copy.mode, LegacyCopyMode::VisibleLayersOnly);
        let (options, _) = copy.into_copy_options();
        assert!(!options.show_text);
        assert!(options.text_overlay_data_url.is_none());
    }

    // Re-encode one ordinary ICO variant with an intentionally different
    // pixel. This keeps a valid original ICO container and exact 256px
    // artwork, proving that comparing just its largest frame is insufficient.
    fn change_small_frame(ico: &[u8]) -> Vec<u8> {
        use image::ImageEncoder;
        let mut frames = authored_frames(ico).unwrap();
        frames[1].put_pixel(0, 0, Rgba([15, 54, 69, 255]));
        let mut header = ico[..70].to_vec();
        let mut payload = Vec::new();
        for (i, frame) in frames.iter().enumerate() {
            let old_at = 6 + i * 16;
            let mut png = Vec::new();
            image::codecs::png::PngEncoder::new(&mut png)
                .write_image(
                    frame.as_raw(),
                    frame.width(),
                    frame.height(),
                    image::ExtendedColorType::Rgba8,
                )
                .unwrap();
            let at = (header.len() + payload.len()) as u32;
            header[old_at + 8..old_at + 12].copy_from_slice(&(png.len() as u32).to_le_bytes());
            header[old_at + 12..old_at + 16].copy_from_slice(&at.to_le_bytes());
            payload.extend(png);
        }
        header.extend(payload);
        header
    }

    #[test]
    fn mismatched_small_variant_blocks_option_even_if_largest_and_badge_source_match() {
        let (raw, original) = saved_fixture(true, true, false);
        let altered = change_small_frame(&original);
        assert_eq!(
            authored_frames(&altered).unwrap()[0],
            authored_frames(&original).unwrap()[0]
        );
        assert!(matches!(
            verify_legacy_appearance(&raw, &altered, &sha256_hex(&original), None),
            Err(LegacyReviewError::SavedAssetChanged)
        ));
        let checked = review(&raw, &altered);
        assert!(checked.copy.is_none());
        assert!(
            checked
                .assessment
                .notices
                .contains(&LegacyEditNotice::OriginalPixelsDidNotMatch)
        );
    }

    #[test]
    fn missing_and_symbolic_layer_sources_are_named_never_followed() {
        let (raw, ico) = saved_fixture(false, true, false);
        let mut doc: Value = serde_json::from_str(&raw).unwrap();
        doc["customCoverPath"] = json!(r"X:\Unavailable\old.png");
        doc["customStickerDataUrl"] = json!("https://example.invalid/old-sticker.png");
        doc["selectedVectorId"] = json!("old-badge-vector");
        doc["selectedEmoji"] = json!("🧪");
        let reviewed = review(&doc.to_string(), &ico);
        assert!(reviewed.copy.is_none());
        for issue in [
            LegacyEditNotice::MissingCoverImage,
            LegacyEditNotice::NonEmbeddedStickerImage,
            LegacyEditNotice::LegacyVectorNeedsOriginalEditor,
            LegacyEditNotice::LegacyEmojiNeedsOriginalEditor,
        ] {
            assert!(reviewed.assessment.notices.contains(&issue));
        }
    }

    #[test]
    fn ordinary_legacy_raster_sticker_reopens_with_original_tint_and_position_behavior() {
        let image = RgbaImage::from_pixel(40, 20, Rgba([61, 112, 199, 255]));
        let url = encode_png_data_url(&image).unwrap();
        let doc = json!({
            "version": 1, "hue": 44.0, "showBase": true,
            "customStickerDataUrl": url, "stickerTintHex": "#FFFFFF"
        });
        let options = DesignOptions {
            sticker_data_url: Some(url),
            sticker_offset_y: 10.0,
            ..Default::default()
        };
        let original = render_designed_icon_bytes(&options).unwrap().0;
        let reviewed = review(&doc.to_string(), &original);
        let (reopened, _) = reviewed.copy.unwrap().into_copy_options();
        assert_eq!(reopened.sticker_offset_y, 10.0);
        assert_eq!(reopened.sticker_tint_hex, None);
    }

    #[test]
    fn saved_reference_must_be_managed_and_does_not_accept_external_or_traversal_paths() {
        let temp = tempdir().unwrap();
        let root = temp.path().join("library_assets");
        std::fs::create_dir(&root).unwrap();
        let external = temp.path().join("external.ico");
        std::fs::write(&external, b"not read").unwrap();
        assert_eq!(
            managed_asset_path(&root, &external),
            Err(LegacyReviewError::SavedAssetUnavailable)
        );
        assert_eq!(
            managed_asset_path(&root, &root.join("../external.ico")),
            Err(LegacyReviewError::SavedAssetUnavailable)
        );
        #[cfg(unix)]
        {
            let linked = root.join("link.ico");
            std::os::unix::fs::symlink(&external, &linked).unwrap();
            assert_eq!(
                managed_asset_path(&root, &linked),
                Err(LegacyReviewError::SavedAssetUnavailable)
            );
        }
    }
}
