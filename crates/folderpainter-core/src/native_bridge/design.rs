use super::{NativeBridge, validate_hsl};
use crate::commands::icon_designer::DesignOptions;
use crate::commands::{color_icons, icon_convert, icon_designer};
use crate::shell::attributes;
use serde_json::{Value, json};
use std::path::Path;

pub(super) fn inline_snapshot(raw: &str) -> Result<String, String> {
    let mut doc: Value = serde_json::from_str(raw).map_err(|e| format!("Invalid design: {e}"))?;
    let obj = doc
        .as_object_mut()
        .ok_or_else(|| "Invalid design document.".to_string())?;
    for (path, data) in [
        ("customCoverPath", "coverDataUrl"),
        ("customStickerPath", "customStickerDataUrl"),
    ] {
        if obj
            .remove(path)
            .is_some_and(|v| v.as_str().is_some_and(|s| !s.is_empty()))
            && !obj
                .get(data)
                .and_then(Value::as_str)
                .is_some_and(|s| s.starts_with("data:image/"))
        {
            return Err(
                "This design is missing an embedded image. Reopen it in the original editor."
                    .into(),
            );
        }
    }
    Ok(doc.to_string())
}

pub(super) fn invalid_text_color() -> String {
    "Enter a text color as six hex digits, for example #60A5FA.".into()
}

pub(super) fn native_badge_version(doc: &Value) -> Option<u64> {
    match doc["nativeBadgeVersion"].as_u64() {
        Some(version @ (1 | 2)) => Some(version),
        _ => None,
    }
}

// Match the on-disk DesignerDocumentState schema, not serde's snake_case
// command DTO. Only safe raster data crosses this boundary, never saved paths.
pub(super) const DESIGN_FIELDS: &[(&str, &str)] = &[
    ("hue", "hue"),
    ("saturation", "saturation"),
    ("lightness", "lightness"),
    ("gradient", "gradient"),
    ("custom_cover_data_url", "coverDataUrl"),
    ("cover_fit_mode", "coverFitMode"),
    ("cover_scale", "coverScale"),
    ("cover_offset_x", "coverOffsetX"),
    ("cover_offset_y", "coverOffsetY"),
    ("cover_rotation_deg", "coverRotationDeg"),
    ("sticker_layers", "stickerLayers"),
    ("sticker_data_url", "customStickerDataUrl"),
    ("selected_emoji", "selectedEmoji"),
    ("sticker_scale", "stickerScale"),
    ("sticker_offset_x", "stickerOffsetX"),
    ("sticker_offset_y", "stickerOffsetY"),
    ("sticker_opacity", "stickerOpacity"),
    ("sticker_tint_hex", "stickerTintHex"),
    ("sticker_rotation_deg", "stickerRotationDeg"),
    ("text_overlay_data_url", "textOverlayDataUrl"),
    ("text_scale", "textScale"),
    ("text_offset_x", "textOffsetX"),
    ("text_offset_y", "textOffsetY"),
    ("text_rotation_deg", "textRotationDeg"),
    ("show_base", "showBase"),
    ("show_cover", "showCover"),
    ("show_sticker", "showSticker"),
    ("show_text", "showText"),
];

pub(super) fn is_single_sticker_field(field: &str) -> bool {
    matches!(
        field,
        "sticker_data_url"
            | "selected_emoji"
            | "sticker_scale"
            | "sticker_offset_x"
            | "sticker_offset_y"
            | "sticker_opacity"
            | "sticker_tint_hex"
            | "sticker_rotation_deg"
    )
}

pub(super) fn sticker_name(name: Option<&str>) -> String {
    let clean: String = name
        .unwrap_or("Sticker")
        .trim()
        .chars()
        .filter(|ch| !ch.is_control())
        .take(32)
        .collect();
    if clean.trim().is_empty() {
        "Sticker".into()
    } else {
        clean
    }
}

pub(super) fn design_document(options: &DesignOptions, badge_text: &str) -> Result<String, String> {
    let source = serde_json::to_value(options).map_err(|e| e.to_string())?;
    // Earlier native builds refuse v2 documents instead of silently opening
    // or replacing a multilayer sticker design as a singleton.
    let stacked = options.sticker_layers.is_some();
    let version = if stacked { 2 } else { 1 };
    let mut doc = json!({"version":version, "nativeDesignerVersion":version});
    if !badge_text.trim().is_empty() {
        if options.show_text && options.text_overlay_data_url.is_none() {
            return Err("Finish rendering the label before saving this design.".into());
        }
        doc["badgeText"] = json!(badge_text);
        let color = options
            .text_color_hex
            .as_deref()
            .map(NativeBridge::normalize_text_color)
            .transpose()?;
        // Older native builds regenerate editable v1 labels in white. A
        // colored v2 badge makes them decline editing instead of flattening
        // the color on the next save. The enclosing design version stays.
        let badge_version = if color.as_deref().is_some_and(|c| c != "#FFFFFF") {
            2
        } else {
            1
        };
        doc["nativeBadgeVersion"] = json!(badge_version);
        if let Some(color) = color {
            doc["badgeColor"] = json!(color);
        }
    }
    for &(field, key) in DESIGN_FIELDS {
        if (stacked && is_single_sticker_field(field)) || (!stacked && field == "sticker_layers") {
            continue;
        }
        doc[key] = source[field].clone();
    }
    Ok(doc.to_string())
}

pub(super) fn prepare_design(options: &DesignOptions) -> Result<DesignOptions, String> {
    prepare_design_impl(options, true)
}

pub(super) fn prepare_design_for_render(options: &DesignOptions) -> Result<DesignOptions, String> {
    // Visible stack images are decoded and checked by the renderer itself.
    // Don't decode every sticker twice for each preview frame.
    prepare_design_impl(options, false)
}

fn prepare_design_impl(
    options: &DesignOptions,
    validate_stack_images: bool,
) -> Result<DesignOptions, String> {
    validate_hsl(options.hue, options.saturation, options.lightness)?;
    icon_designer::validate_layer_transforms(options)?;
    let mut prepared = options.clone();
    prepared.text_color_hex = options
        .text_color_hex
        .as_deref()
        .map(NativeBridge::normalize_text_color)
        .transpose()?;
    if let Some(layers) = &prepared.sticker_layers {
        if validate_stack_images || !prepared.show_sticker {
            for layer in layers {
                icon_designer::decode_sticker_png(layer)?;
            }
        }
        // Stack is authoritative even when empty; drop old path references
        // rather than re-read, serialize or accidentally render them.
        prepared.sticker_path = None;
        prepared.sticker_data_url = None;
        prepared.selected_emoji = None;
    }
    for (path, data, restrict_aspect) in [
        (
            prepared.custom_cover_path.take(),
            &mut prepared.custom_cover_data_url,
            options.cover_fit_mode.as_deref() != Some("contain"),
        ),
        (
            prepared.sticker_path.take(),
            &mut prepared.sticker_data_url,
            false,
        ),
        (None, &mut prepared.text_overlay_data_url, false),
    ] {
        *data = prepare_design_image(path.as_deref(), data.as_deref(), restrict_aspect)?;
    }
    if let Some(emoji) = prepared.selected_emoji.as_deref() {
        if emoji.len() > 128 || emoji.trim().is_empty() || emoji.chars().any(char::is_control) {
            return Err("Choose a single emoji sticker.".into());
        }
        if prepared.sticker_data_url.is_none() {
            return Err("Render the emoji sticker before saving or applying this design.".into());
        }
    }
    Ok(prepared)
}

pub(super) fn prepare_design_image(
    path: Option<&str>,
    data_url: Option<&str>,
    restrict_aspect: bool,
) -> Result<Option<String>, String> {
    let rgba = if let Some(selected) = path {
        let file = Path::new(selected);
        if !file.is_absolute() || attributes::is_reparse_point_or_symlink(file) {
            return Err("Choose a local image file, not a shortcut or link.".into());
        }
        icon_convert::decode_image_path_sniffed(file, icon_convert::MAX_IMPORT_FILE_BYTES)?
    } else if let Some(url) = data_url {
        let (mime, encoded) = url.split_once(";base64,").ok_or_else(|| {
            "Only embedded images are supported. Choose a local image.".to_string()
        })?;
        if !matches!(
            mime,
            "data:image/png"
                | "data:image/jpeg"
                | "data:image/webp"
                | "data:image/bmp"
                | "data:image/x-icon"
        ) || encoded.len() > (icon_convert::MAX_IMPORT_FILE_BYTES as usize).div_ceil(3) * 4
        {
            return Err("Choose a PNG, JPEG, WebP, BMP or ICO file under 10 MiB.".into());
        }
        let bytes = color_icons::base64_decode(encoded)
            .ok_or_else(|| "Could not decode the embedded image.".to_string())?;
        icon_convert::decode_image_bytes_sniffed(&bytes)?
    } else {
        return Ok(None);
    };
    if restrict_aspect {
        let (w, h) = rgba.dimensions();
        if w.max(h) > 16 * w.min(h) {
            return Err(
                "This cover is too wide or tall. Choose Contain or crop the image first.".into(),
            );
        }
    }
    icon_convert::encode_rgba_preview_data_url(&rgba).map(Some)
}
