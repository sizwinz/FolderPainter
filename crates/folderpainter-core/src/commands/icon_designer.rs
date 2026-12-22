use crate::commands::color_icons::{
    base64_decode, encode_multi_res_ico, encode_png_data_url, folder_silhouette_alpha,
    tint_windows_folder, tint_windows_folder_gradient,
};
use image::imageops::FilterType;
use image::{Rgba, RgbaImage};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Cursor;
use std::path::Path;

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GradientKind {
    Linear,
    Radial,
    Conic,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GradientStop {
    pub color_hex: String,
    pub opacity: f32,
    pub position: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GradientOptions {
    pub kind: GradientKind,
    pub angle_deg: f32,
    pub stops: Vec<GradientStop>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesignOptions {
    pub hue: f32,
    pub saturation: f32,
    pub lightness: f32,
    #[serde(default)]
    pub gradient: Option<GradientOptions>,
    pub custom_cover_path: Option<String>,
    #[serde(default)]
    pub custom_cover_data_url: Option<String>,
    #[serde(default)]
    pub cover_fit_mode: Option<String>,
    #[serde(default)]
    pub cover_scale: Option<f32>,
    #[serde(default)]
    pub cover_offset_x: Option<f32>,
    #[serde(default)]
    pub cover_offset_y: Option<f32>,
    /// Clockwise degrees about the center of the cover image.
    #[serde(default)]
    pub cover_rotation_deg: Option<f32>,
    pub sticker_path: Option<String>,
    pub sticker_data_url: Option<String>,
    pub sticker_scale: f32,               // 0.15 to 0.95 (default 0.50)
    pub sticker_offset_x: f32,            // -100.0 to 100.0 pixels
    pub sticker_offset_y: f32,            // -100.0 to 100.0 pixels
    pub sticker_opacity: f32,             // 0.0 to 1.0 (default 1.0)
    pub sticker_tint_hex: Option<String>, // e.g. "#FFFFFF" or None
    #[serde(default)]
    pub sticker_rotation_deg: Option<f32>,
    /// Optional editable emoji choice. The actual art is the embedded sticker.
    #[serde(default)]
    pub selected_emoji: Option<String>,
    /// Bottom to top. None uses the older single-sticker fields; an explicit
    /// empty stack hides them without resurrecting a deleted sticker.
    #[serde(default)]
    pub sticker_layers: Option<Vec<StickerLayer>>,
    #[serde(default)]
    pub text_overlay_data_url: Option<String>,
    /// Editable native label fill. Its rendered PNG already includes the
    /// glyph color and shadow; the compositor must not tint the whole layer.
    #[serde(default)]
    pub text_color_hex: Option<String>,
    /// Multiplier of the original label raster, relative to the 256px canvas.
    #[serde(default)]
    pub text_scale: Option<f32>,
    #[serde(default)]
    pub text_offset_x: Option<f32>,
    #[serde(default)]
    pub text_offset_y: Option<f32>,
    #[serde(default)]
    pub text_rotation_deg: Option<f32>,
    #[serde(default = "default_true")]
    pub show_base: bool,
    #[serde(default = "default_true")]
    pub show_cover: bool,
    #[serde(default = "default_true")]
    pub show_sticker: bool,
    #[serde(default = "default_true")]
    pub show_text: bool,
}

impl Default for DesignOptions {
    fn default() -> Self {
        Self {
            hue: 44.0,
            saturation: 0.98,
            lightness: 0.725,
            gradient: None,
            custom_cover_path: None,
            custom_cover_data_url: None,
            cover_fit_mode: None,
            cover_scale: None,
            cover_offset_x: None,
            cover_offset_y: None,
            cover_rotation_deg: None,
            sticker_path: None,
            sticker_data_url: None,
            sticker_scale: 0.50,
            sticker_offset_x: 0.0,
            sticker_offset_y: 0.0,
            sticker_opacity: 1.0,
            sticker_tint_hex: None,
            sticker_rotation_deg: None,
            selected_emoji: None,
            sticker_layers: None,
            text_overlay_data_url: None,
            text_color_hex: None,
            text_scale: None,
            text_offset_x: None,
            text_offset_y: None,
            text_rotation_deg: None,
            show_base: true,
            show_cover: true,
            show_sticker: true,
            show_text: true,
        }
    }
}

pub const MAX_STICKER_LAYERS: usize = 8;
pub(crate) const MAX_STICKER_STACK_URL_BYTES: usize = 8 * 1024 * 1024;
const MAX_STICKER_DIMENSION: u32 = 512;
const MAX_STICKER_URL_BYTES: usize = 1_500_000;
const STICKER_PNG_PREFIX: &str = "data:image/png;base64,";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct StickerLayer {
    pub name: String,
    pub data_url: String,
    pub selected_emoji: Option<String>,
    pub scale: f32,
    pub offset_x: f32,
    pub offset_y: f32,
    pub opacity: f32,
    pub rotation_deg: Option<f32>,
    pub tint_hex: Option<String>,
}

impl Default for StickerLayer {
    fn default() -> Self {
        Self {
            name: "Sticker".into(),
            data_url: String::new(),
            selected_emoji: None,
            scale: 0.38,
            offset_x: 0.0,
            offset_y: 10.0,
            opacity: 1.0,
            rotation_deg: None,
            tint_hex: None,
        }
    }
}

pub(crate) fn validate_sticker_layer(layer: &StickerLayer) -> Result<(), String> {
    if layer.name.trim().is_empty()
        || layer.name.len() > 128
        || layer.name.chars().any(char::is_control)
    {
        return Err("Give each sticker a short, single-line name.".into());
    }
    if let Some(emoji) = layer.selected_emoji.as_deref()
        && (emoji.trim().is_empty() || emoji.len() > 128 || emoji.chars().any(char::is_control))
    {
        return Err(format!("Choose a single emoji for “{}”.", layer.name));
    }
    let bounds = [
        (layer.scale, 0.15, 1.0, "size"),
        (layer.offset_x, -32_768.0, 32_768.0, "horizontal position"),
        (layer.offset_y, -32_768.0, 32_768.0, "vertical position"),
        (layer.opacity, 0.0, 1.0, "opacity"),
        (layer.rotation_deg.unwrap_or(0.0), -180.0, 180.0, "angle"),
    ];
    for (value, min, max, label) in bounds {
        if !(min..=max).contains(&value) {
            return Err(format!(
                "“{}” {label} must be between {min} and {max}.",
                layer.name
            ));
        }
    }
    if layer
        .tint_hex
        .as_deref()
        .is_some_and(|tint| parse_hex_color(tint).is_none())
    {
        return Err(format!("“{}” needs a valid RGB tint color.", layer.name));
    }
    if layer.data_url.len() > MAX_STICKER_URL_BYTES
        || !layer
            .data_url
            .strip_prefix(STICKER_PNG_PREFIX)
            .is_some_and(|s| !s.is_empty())
    {
        return Err(format!(
            "“{}” needs an embedded PNG at most {MAX_STICKER_DIMENSION}px on a side.",
            layer.name
        ));
    }
    Ok(())
}

pub(crate) fn validate_sticker_stack(layers: &[StickerLayer]) -> Result<(), String> {
    if layers.len() > MAX_STICKER_LAYERS {
        return Err(format!(
            "You can use up to {MAX_STICKER_LAYERS} stickers in one design."
        ));
    }
    let mut encoded_size = 0usize;
    for layer in layers {
        validate_sticker_layer(layer)?;
        encoded_size += layer.data_url.len();
        if encoded_size > MAX_STICKER_STACK_URL_BYTES {
            return Err(
                "These sticker images are too large together. Choose smaller images.".into(),
            );
        }
    }
    Ok(())
}

pub(crate) fn decode_sticker_png(layer: &StickerLayer) -> Result<RgbaImage, String> {
    // Do not sniff a different MIME, read a path, or download anything.
    // Check the encoded size before base64 decoding and the PNG dimensions
    // before allocating a pixel buffer.
    let payload = layer
        .data_url
        .strip_prefix(STICKER_PNG_PREFIX)
        .filter(|_| layer.data_url.len() <= MAX_STICKER_URL_BYTES)
        .and_then(base64_decode)
        .ok_or_else(|| format!("Couldn’t read the embedded sticker “{}”.", layer.name))?;
    let mut reader = image::ImageReader::with_format(Cursor::new(payload), image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_STICKER_DIMENSION);
    limits.max_image_height = Some(MAX_STICKER_DIMENSION);
    limits.max_alloc = Some(8 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().map(|image| image.to_rgba8()).map_err(|_| {
        format!(
            "“{}” isn’t a readable PNG up to {MAX_STICKER_DIMENSION} × {MAX_STICKER_DIMENSION}px.",
            layer.name
        )
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesignedIconResult {
    pub icon_path: String,
    pub preview_data_url: String,
}

pub(crate) fn parse_hex_color(hex: &str) -> Option<(u8, u8, u8)> {
    let s = hex.trim().trim_start_matches('#');
    if !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    if s.len() == 6 {
        let r = u8::from_str_radix(&s[0..2], 16).ok()?;
        let g = u8::from_str_radix(&s[2..4], 16).ok()?;
        let b = u8::from_str_radix(&s[4..6], 16).ok()?;
        Some((r, g, b))
    } else if s.len() == 3 {
        let r = u8::from_str_radix(&s[0..1], 16).ok()? * 17;
        let g = u8::from_str_radix(&s[1..2], 16).ok()? * 17;
        let b = u8::from_str_radix(&s[2..3], 16).ok()? * 17;
        Some((r, g, b))
    } else {
        None
    }
}

fn is_in_front_flap(px: f32, py: f32) -> bool {
    let front_left = 16.0;
    let front_right = 240.0;
    let front_top = 62.0;
    let front_bottom = 210.0;
    let corner_radius = 16.0;

    if px < front_left || px > front_right || py < front_top || py > front_bottom {
        return false;
    }

    let is_top_left = px < front_left + corner_radius && py < front_top + corner_radius;
    let is_top_right = px > front_right - corner_radius && py < front_top + corner_radius;
    let is_bottom_left = px < front_left + corner_radius && py > front_bottom - corner_radius;
    let is_bottom_right = px > front_right - corner_radius && py > front_bottom - corner_radius;

    if is_top_left {
        let dx = px - (front_left + corner_radius);
        let dy = py - (front_top + corner_radius);
        if dx * dx + dy * dy > corner_radius * corner_radius {
            return false;
        }
    } else if is_top_right {
        let dx = px - (front_right - corner_radius);
        let dy = py - (front_top + corner_radius);
        if dx * dx + dy * dy > corner_radius * corner_radius {
            return false;
        }
    } else if is_bottom_left {
        let dx = px - (front_left + corner_radius);
        let dy = py - (front_bottom - corner_radius);
        if dx * dx + dy * dy > corner_radius * corner_radius {
            return false;
        }
    } else if is_bottom_right {
        let dx = px - (front_right - corner_radius);
        let dy = py - (front_bottom - corner_radius);
        if dx * dx + dy * dy > corner_radius * corner_radius {
            return false;
        }
    }

    true
}

static FRONT_FLAP_MASK: std::sync::OnceLock<Vec<bool>> = std::sync::OnceLock::new();

fn front_flap_mask() -> &'static [bool] {
    FRONT_FLAP_MASK.get_or_init(|| {
        let mut mask = vec![false; 256 * 256];
        for y in 0..256 {
            for x in 0..256 {
                mask[y * 256 + x] = is_in_front_flap(x as f32, y as f32);
            }
        }
        mask
    })
}

fn load_layer_image(
    path_opt: Option<&str>,
    data_url_opt: Option<&str>,
    remote_err_msg: &str,
) -> Result<Option<RgbaImage>, String> {
    if let Some(path_str) = path_opt {
        let path = Path::new(path_str);
        if path.exists()
            && let Ok(img) = crate::commands::icon_convert::decode_image_path_sniffed(
                path,
                crate::commands::icon_convert::MAX_PREVIEW_FILE_BYTES,
            )
        {
            return Ok(Some(img));
        }
    }
    if let Some(data_url) = data_url_opt {
        if data_url.starts_with("http://") || data_url.starts_with("https://") {
            let policy = crate::commands::icon_library::DownloadPolicy::production_strict();
            return Err(
                crate::commands::icon_library::download_remote_image_checked(data_url, &policy)
                    .err()
                    .unwrap_or_else(|| remote_err_msg.to_string()),
            );
        }
        let b64 = if let Some(idx) = data_url.find("base64,") {
            &data_url[idx + 7..]
        } else {
            data_url
        };
        if let Some(bytes) = base64_decode(b64)
            && let Ok(img) = crate::commands::icon_convert::decode_image_bytes_sniffed(&bytes)
        {
            return Ok(Some(img));
        }
    }
    Ok(None)
}

#[derive(Clone, Copy)]
enum ClipMask {
    None,
    FrontFlap,
    FolderSilhouette,
}

impl ClipMask {
    fn alpha_at(self, idx: usize) -> u8 {
        match self {
            Self::None => 255,
            Self::FrontFlap => {
                if front_flap_mask()[idx] {
                    255
                } else {
                    0
                }
            }
            Self::FolderSilhouette => folder_silhouette_alpha()[idx],
        }
    }
}

fn apply_mask_alpha(source: &[u8], mask_alpha: u8) -> [u8; 4] {
    if mask_alpha == 255 {
        return [source[0], source[1], source[2], source[3]];
    }
    let alpha = ((u16::from(source[3]) * u16::from(mask_alpha) + 127) / 255) as u8;
    [source[0], source[1], source[2], alpha]
}

fn composite_layer_clipped(
    canvas: &mut RgbaImage,
    layer: &RgbaImage,
    top_left_x: i32,
    top_left_y: i32,
    clip: ClipMask,
) {
    let (lw, lh) = (layer.width() as i32, layer.height() as i32);
    let x_start = 0.max(-top_left_x);
    let y_start = 0.max(-top_left_y);
    let x_end = lw.min(256 - top_left_x);
    let y_end = lh.min(256 - top_left_y);
    if x_start >= x_end || y_start >= y_end {
        return;
    }

    let canvas_buf = canvas.as_mut();
    let layer_buf = layer.as_raw();
    let lw_usize = lw as usize;

    for sy in y_start..y_end {
        let dest_y = (top_left_y + sy) as usize;
        let layer_row = (sy as usize) * lw_usize;
        let canvas_row = dest_y * 256;
        for sx in x_start..x_end {
            let dest_x = (top_left_x + sx) as usize;
            let mask_alpha = clip.alpha_at(canvas_row + dest_x);
            if mask_alpha == 0 {
                continue;
            }
            let s_off = (layer_row + sx as usize) * 4;
            let d_off = (canvas_row + dest_x) * 4;
            let src = apply_mask_alpha(&layer_buf[s_off..s_off + 4], mask_alpha);
            blend_pixel(&mut canvas_buf[d_off..d_off + 4], &src);
        }
    }
}

fn blend_pixel(dest: &mut [u8], source: &[u8]) {
    match source[3] {
        0 => {}
        255 => dest.copy_from_slice(source),
        alpha => {
            let s_a = alpha as f32 / 255.0;
            let d_a = dest[3] as f32 / 255.0;
            let inv_s = 1.0 - s_a;
            let out_a = s_a + d_a * inv_s;
            for c in 0..3 {
                dest[c] =
                    ((source[c] as f32 * s_a + dest[c] as f32 * d_a * inv_s) / out_a).round() as u8;
            }
            dest[3] = (out_a * 255.0).round() as u8;
        }
    }
}

struct LayerTransform {
    source_pivot: [f32; 2],
    destination_pivot: [f32; 2],
    source_pixels_per_canvas_pixel: [f32; 2],
    clockwise_deg: f32,
}

fn sample_bilinear(layer: &RgbaImage, x: f32, y: f32) -> Rgba<u8> {
    let (w, h) = layer.dimensions();
    if x <= -1.0 || x >= w as f32 || y <= -1.0 || y >= h as f32 {
        return Rgba([0; 4]);
    }
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let (xf, yf) = (x - xi as f32, y - yi as f32);
    let mut premul = [0.0f32; 3];
    let mut alpha = 0.0;
    for (sy, yw) in [(yi, 1.0 - yf), (yi + 1, yf)] {
        for (sx, xw) in [(xi, 1.0 - xf), (xi + 1, xf)] {
            if let Some(px) = layer.get_pixel_checked(sx as u32, sy as u32) {
                let effective_alpha = px[3] as f32 * xw * yw;
                alpha += effective_alpha;
                for (out, color) in premul.iter_mut().zip(px.0) {
                    *out += color as f32 * effective_alpha;
                }
            }
        }
    }
    if alpha.round() == 0.0 {
        return Rgba([0; 4]);
    }
    Rgba([
        (premul[0] / alpha).round() as u8,
        (premul[1] / alpha).round() as u8,
        (premul[2] / alpha).round() as u8,
        alpha.round() as u8,
    ])
}

/// Inverse map each visible destination pixel; no rotated or zoomed buffer
/// larger than the icon is needed. Interpolate premultiplied color so that
/// transparent pixels do not put colored fringes around a rotated layer.
fn composite_transformed_layer(
    canvas: &mut RgbaImage,
    layer: &RgbaImage,
    transform: LayerTransform,
    clip: ClipMask,
) {
    let [from_x, from_y] = transform.source_pivot;
    let [to_x, to_y] = transform.destination_pivot;
    let [inv_x, inv_y] = transform.source_pixels_per_canvas_pixel;
    let (sin, cos) = transform.clockwise_deg.to_radians().sin_cos();
    for (x, y, dest) in canvas.enumerate_pixels_mut() {
        let mask_alpha = clip.alpha_at((y * 256 + x) as usize);
        if mask_alpha == 0 {
            continue;
        }
        let dx = x as f32 + 0.5 - to_x;
        let dy = y as f32 + 0.5 - to_y;
        let source = sample_bilinear(
            layer,
            from_x + (cos * dx + sin * dy) * inv_x - 0.5,
            from_y + (cos * dy - sin * dx) * inv_y - 0.5,
        );
        let masked = apply_mask_alpha(&source.0, mask_alpha);
        blend_pixel(&mut dest.0, &masked);
    }
}

pub(crate) fn validate_layer_transforms(options: &DesignOptions) -> Result<(), String> {
    if let Some(gradient) = &options.gradient {
        if !(2..=3).contains(&gradient.stops.len()) {
            return Err("Gradients support 2 or 3 color stops.".into());
        }
        if !gradient.angle_deg.is_finite() || !(-360.0..=360.0).contains(&gradient.angle_deg) {
            return Err("Gradient angle must be between -360 and 360.".into());
        }
        for stop in &gradient.stops {
            if parse_hex_color(&stop.color_hex).is_none() {
                return Err(format!("Invalid gradient stop color: {}", stop.color_hex));
            }
            if !stop.opacity.is_finite() || !(0.0..=1.0).contains(&stop.opacity) {
                return Err("Gradient stop opacity must be between 0% and 100%.".into());
            }
            if !stop.position.is_finite() || !(0.0..=1.0).contains(&stop.position) {
                return Err("Gradient stop position must be between 0% and 100%.".into());
            }
        }
    }
    for (value, min, max, name) in [
        (options.cover_rotation_deg, -180.0, 180.0, "Cover angle"),
        (options.text_rotation_deg, -180.0, 180.0, "Text angle"),
        (options.text_scale, 0.35, 2.7, "Text size"),
        (
            options.text_offset_x,
            -256.0,
            256.0,
            "Text horizontal offset",
        ),
        (options.text_offset_y, -256.0, 256.0, "Text vertical offset"),
    ] {
        if value.is_some_and(|v| !(min..=max).contains(&v)) {
            return Err(format!("{name} must be between {min} and {max}."));
        }
    }
    for (value, name) in [
        (options.cover_scale, "Cover scale"),
        (options.cover_offset_x, "Cover horizontal offset"),
        (options.cover_offset_y, "Cover vertical offset"),
    ] {
        if value.is_some_and(|v| !v.is_finite()) {
            return Err(format!("{name} must be finite."));
        }
    }
    if let Some(layers) = &options.sticker_layers {
        validate_sticker_stack(layers)?;
    } else {
        if options
            .sticker_rotation_deg
            .is_some_and(|v| !(-180.0..=180.0).contains(&v))
        {
            return Err("Sticker angle must be between -180 and 180.".into());
        }
        if [
            options.sticker_scale,
            options.sticker_offset_x,
            options.sticker_offset_y,
            options.sticker_opacity,
        ]
        .into_iter()
        .any(|v| !v.is_finite())
        {
            return Err("Sticker position, size and opacity must be finite.".into());
        }
    }
    Ok(())
}

pub const COVER_PIVOT: [f32; 2] = [128.0, 136.0];
pub const OVERLAY_PIVOT: [f32; 2] = [128.0, 154.0];
// Generous limit for existing cover/sticker offsets (legacy drag can exceed
// its slider range), so integer clipping still cannot overflow.
fn layer_offset(value: f32) -> f32 {
    value.clamp(-32_768.0, 32_768.0)
}

struct StickerPlacement<'a> {
    scale: f32,
    offset: [f32; 2],
    opacity: f32,
    rotation_deg: Option<f32>,
    tint_hex: Option<&'a str>,
}

// Single legacy stickers and stack entries take the same raster path so
// upgrading a document never changes its existing sticker's appearance.
fn composite_sticker(
    canvas: &mut RgbaImage,
    sticker: &RgbaImage,
    placement: StickerPlacement<'_>,
    clip: ClipMask,
) {
    let (sw, sh) = sticker.dimensions();
    if sw == 0 || sh == 0 {
        return;
    }
    let scale = placement.scale.clamp(0.15, 1.0);
    let max_box = (256.0 * scale).round() as u32;
    let (target_w, target_h) = if sw >= sh {
        let h = ((sh as f32 / sw as f32) * max_box as f32).round() as u32;
        (max_box.max(1), h.max(1))
    } else {
        let w = ((sw as f32 / sh as f32) * max_box as f32).round() as u32;
        (w.max(1), max_box.max(1))
    };
    let mut resized = image::imageops::resize(sticker, target_w, target_h, FilterType::Lanczos3);
    let tint = placement.tint_hex.and_then(parse_hex_color);
    let opacity = placement.opacity.clamp(0.0, 1.0);
    if tint.is_some() || opacity < 1.0 {
        for pixel in resized.pixels_mut() {
            if pixel[3] > 0 {
                if let Some((r, g, b)) = tint {
                    pixel[0] = r;
                    pixel[1] = g;
                    pixel[2] = b;
                }
                if opacity < 1.0 {
                    pixel[3] = ((pixel[3] as f32) * opacity).round() as u8;
                }
            }
        }
    }
    let center_x = OVERLAY_PIVOT[0] + layer_offset(placement.offset[0]);
    let center_y = OVERLAY_PIVOT[1] + layer_offset(placement.offset[1]);
    let degrees = placement.rotation_deg.unwrap_or(0.0);
    if degrees == 0.0 {
        let left = (center_x - target_w as f32 / 2.0).round() as i32;
        let top = (center_y - target_h as f32 / 2.0).round() as i32;
        composite_layer_clipped(canvas, &resized, left, top, clip);
    } else {
        composite_transformed_layer(
            canvas,
            &resized,
            LayerTransform {
                source_pivot: [target_w as f32 / 2.0, target_h as f32 / 2.0],
                destination_pivot: [center_x, center_y],
                source_pixels_per_canvas_pixel: [1.0, 1.0],
                clockwise_deg: degrees,
            },
            clip,
        );
    }
}

pub fn render_designed_icon_bytes(options: &DesignOptions) -> Result<(Vec<u8>, String), String> {
    let canvas = render_designed_icon_canvas(options)?;
    // Encode multi-resolution ICO & preview data URL cleanly
    let preview_data_url = encode_png_data_url(&canvas)?;
    let ico_bytes = encode_multi_res_ico(&canvas)
        .map_err(|e| format!("Failed to encode designed ICO file: {}", e))?;
    Ok((ico_bytes, preview_data_url))
}

pub fn render_designed_icon_canvas(options: &DesignOptions) -> Result<RgbaImage, String> {
    validate_layer_transforms(options)?;
    // 1. Base Folder Canvas (256x256): authentic Windows default folder tinted with HSL, or transparent when base layer is hidden
    let mut canvas: RgbaImage = if options.show_base {
        if let Some(gradient) = &options.gradient {
            let stops: Vec<(u8, u8, u8, f32, f32)> = gradient
                .stops
                .iter()
                .filter_map(|s| {
                    parse_hex_color(&s.color_hex).map(|(r, g, b)| (r, g, b, s.opacity, s.position))
                })
                .collect();
            let kind = match gradient.kind {
                GradientKind::Linear => 0,
                GradientKind::Radial => 1,
                GradientKind::Conic => 2,
            };
            tint_windows_folder_gradient(&stops, kind, gradient.angle_deg)
        } else {
            tint_windows_folder(options.hue, options.saturation, options.lightness)
        }
    } else {
        RgbaImage::new(256, 256)
    };

    // 2. Load Cover Image if enabled and composite clipped onto front flap
    if options.show_cover {
        let cover_img_opt = load_layer_image(
            options.custom_cover_path.as_deref(),
            options.custom_cover_data_url.as_deref(),
            "Remote cover image URL is not permitted",
        )?;

        if let Some(cover_rgba) = cover_img_opt {
            let (cw, ch) = (cover_rgba.width(), cover_rgba.height());
            if cw > 0 && ch > 0 {
                let flap_w = 224.0f32;
                let flap_h = 148.0f32;
                let fit_mode = options.cover_fit_mode.as_deref().unwrap_or("cover");
                let user_scale = options.cover_scale.unwrap_or(1.0).clamp(0.2, 5.0);

                let base_scale = match fit_mode {
                    "contain" => (flap_w / cw as f32).min(flap_h / ch as f32),
                    _ => (flap_w / cw as f32).max(flap_h / ch as f32),
                };
                let scale = base_scale * user_scale;

                let target_w = ((cw as f32 * scale).round() as u32).max(1);
                let target_h = ((ch as f32 * scale).round() as u32).max(1);

                let center_x = COVER_PIVOT[0] + layer_offset(options.cover_offset_x.unwrap_or(0.0));
                let center_y = COVER_PIVOT[1] + layer_offset(options.cover_offset_y.unwrap_or(0.0));
                let degrees = options.cover_rotation_deg.unwrap_or(0.0);

                // Keep the legacy unrotated path pixel-identical for ordinary
                // covers. At extreme zoom or aspect ratios, sample just the
                // visible flap instead of allocating a huge cropped bitmap.
                if degrees == 0.0 && u64::from(target_w) * u64::from(target_h) <= 4_194_304 {
                    let resized = image::imageops::resize(
                        &cover_rgba,
                        target_w,
                        target_h,
                        FilterType::Lanczos3,
                    );
                    let left = (center_x - target_w as f32 / 2.0).round() as i32;
                    let top = (center_y - target_h as f32 / 2.0).round() as i32;
                    composite_layer_clipped(&mut canvas, &resized, left, top, ClipMask::FrontFlap);
                } else {
                    composite_transformed_layer(
                        &mut canvas,
                        &cover_rgba,
                        LayerTransform {
                            source_pivot: [cw as f32 / 2.0, ch as f32 / 2.0],
                            destination_pivot: [center_x, center_y],
                            source_pixels_per_canvas_pixel: [
                                cw as f32 / target_w as f32,
                                ch as f32 / target_h as f32,
                            ],
                            clockwise_deg: degrees,
                        },
                        ClipMask::FrontFlap,
                    );
                }
            }
        }
    }

    // 3. Composite independent stickers from bottom to top. When the folder
    // base is visible, clip overlays to the folder silhouette so stickers and
    // labels stay inside the rounded folder bounds.
    let overlay_clip = if options.show_base {
        ClipMask::FolderSilhouette
    } else {
        ClipMask::None
    };
    if options.show_sticker {
        if let Some(layers) = &options.sticker_layers {
            for layer in layers {
                let image = decode_sticker_png(layer)?;
                composite_sticker(
                    &mut canvas,
                    &image,
                    StickerPlacement {
                        scale: layer.scale,
                        offset: [layer.offset_x, layer.offset_y],
                        opacity: layer.opacity,
                        rotation_deg: layer.rotation_deg,
                        tint_hex: layer.tint_hex.as_deref(),
                    },
                    overlay_clip,
                );
            }
        } else if let Some(image) = load_layer_image(
            options.sticker_path.as_deref(),
            options.sticker_data_url.as_deref(),
            "Remote sticker URL is not permitted",
        )? {
            composite_sticker(
                &mut canvas,
                &image,
                StickerPlacement {
                    scale: options.sticker_scale,
                    offset: [options.sticker_offset_x, options.sticker_offset_y],
                    opacity: options.sticker_opacity,
                    rotation_deg: options.sticker_rotation_deg,
                    tint_hex: options.sticker_tint_hex.as_deref(),
                },
                overlay_clip,
            );
        }
    }

    // 4. Composite the embedded label. Legacy frontends hand over an
    // already positioned raster, so neutral transforms preserve that image.
    if options.show_text
        && let Some(text_rgba) = load_layer_image(
            None,
            options.text_overlay_data_url.as_deref(),
            "Remote text overlay URL is not permitted",
        )?
    {
        let (tw, th) = text_rgba.dimensions();
        let scale = options.text_scale.unwrap_or(1.0);
        let degrees = options.text_rotation_deg.unwrap_or(0.0);
        let offset_x = options.text_offset_x.unwrap_or(0.0);
        let offset_y = options.text_offset_y.unwrap_or(0.0);
        if tw > 0 && th > 0 {
            if (scale, degrees, offset_x, offset_y) == (1.0, 0.0, 0.0, 0.0) {
                if tw == 256 && th == 256 {
                    composite_layer_clipped(&mut canvas, &text_rgba, 0, 0, overlay_clip);
                } else {
                    let resized =
                        image::imageops::resize(&text_rgba, 256, 256, FilterType::Lanczos3);
                    composite_layer_clipped(&mut canvas, &resized, 0, 0, overlay_clip);
                }
            } else {
                let (source_x, source_y) = (tw as f32 / 256.0, th as f32 / 256.0);
                composite_transformed_layer(
                    &mut canvas,
                    &text_rgba,
                    LayerTransform {
                        source_pivot: [OVERLAY_PIVOT[0] * source_x, OVERLAY_PIVOT[1] * source_y],
                        destination_pivot: [
                            OVERLAY_PIVOT[0] + offset_x,
                            OVERLAY_PIVOT[1] + offset_y,
                        ],
                        source_pixels_per_canvas_pixel: [source_x / scale, source_y / scale],
                        clockwise_deg: degrees,
                    },
                    overlay_clip,
                );
            }
        }
    }

    Ok(canvas)
}

pub fn generate_designed_icon_to_dir(
    options: DesignOptions,
    base_dir: &Path,
) -> Result<DesignedIconResult, String> {
    let (ico_bytes, preview_data_url) = render_designed_icon_bytes(&options)?;
    fs::create_dir_all(base_dir)
        .map_err(|e| format!("Failed to create designed icons directory: {e}"))?;

    let sha = crate::storage::library::sha256_hex(&ico_bytes);
    let output_path = base_dir.join(format!("design_v3_{}.ico", &sha[..24]));

    crate::storage::library::atomic_write_durable_ico(&output_path, &ico_bytes)?;

    Ok(DesignedIconResult {
        icon_path: output_path.to_string_lossy().to_string(),
        preview_data_url,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn overlapping_transformed_stickers_follow_stack_order_and_layer_alpha() {
        let red = Rgba([255, 0, 0, 255]);
        let blue = Rgba([0, 0, 255, 255]);
        let raised = |color, name: &str, offset_x, offset_y, scale, rotation, opacity| {
            let image = RgbaImage::from_pixel(64, 32, color);
            StickerLayer {
                name: name.into(),
                data_url: encode_png_data_url(&image).unwrap(),
                scale,
                offset_x,
                offset_y,
                opacity,
                rotation_deg: Some(rotation),
                ..Default::default()
            }
        };
        let mut options = DesignOptions {
            show_base: false,
            sticker_layers: Some(vec![
                raised(red, "Bottom", -14.0, 0.0, 0.45, 90.0, 1.0),
                raised(blue, "Top", 15.0, -4.0, 0.50, -90.0, 0.5),
            ]),
            // An explicit stack must never render the old singleton too.
            sticker_data_url: Some(
                encode_png_data_url(&RgbaImage::from_pixel(64, 64, Rgba([0, 255, 0, 255])))
                    .unwrap(),
            ),
            sticker_scale: f32::NAN,
            ..Default::default()
        };
        let composited = render_designed_icon_canvas(&options).unwrap();
        assert_eq!(composited.get_pixel(100, 150).0, red.0);
        assert_eq!(composited.get_pixel(130, 150).0, [127, 0, 128, 255]);
        assert_eq!(composited.get_pixel(164, 150).0, [0, 0, 255, 128]);

        options.sticker_layers.as_mut().unwrap().swap(0, 1);
        let reordered = render_designed_icon_canvas(&options).unwrap();
        assert_eq!(reordered.get_pixel(130, 150).0, red.0);

        options.sticker_layers.as_mut().unwrap().clear();
        let empty = render_designed_icon_canvas(&options).unwrap();
        assert!(empty.pixels().all(|pixel| pixel[3] == 0));
    }

    #[test]
    fn sticker_stack_bounds_count_bytes_transform_and_png_dimensions() {
        let mut layer = StickerLayer {
            data_url: encode_png_data_url(&RgbaImage::from_pixel(16, 16, Rgba([255, 0, 0, 255])))
                .unwrap(),
            ..Default::default()
        };
        assert!(validate_sticker_stack(&vec![layer.clone(); MAX_STICKER_LAYERS]).is_ok());
        assert!(
            validate_sticker_stack(&vec![layer.clone(); MAX_STICKER_LAYERS + 1])
                .unwrap_err()
                .contains("up to")
        );
        layer.rotation_deg = Some(f32::NAN);
        assert!(
            validate_sticker_layer(&layer)
                .unwrap_err()
                .contains("angle")
        );
        layer.rotation_deg = None;
        layer.data_url = format!("{STICKER_PNG_PREFIX}{}", "A".repeat(1_200_000));
        assert!(
            validate_sticker_stack(&vec![layer.clone(); MAX_STICKER_LAYERS])
                .unwrap_err()
                .contains("too large together")
        );
        layer.data_url = "https://example.invalid/not-a-sticker.png".into();
        assert!(validate_sticker_layer(&layer).is_err());
        layer.data_url =
            encode_png_data_url(&RgbaImage::new(MAX_STICKER_DIMENSION + 1, 1)).unwrap();
        assert!(
            decode_sticker_png(&layer)
                .unwrap_err()
                .contains("readable PNG")
        );
    }

    #[test]
    fn rotated_cover_keeps_fit_zoom_and_offsets_and_clips_to_flap() {
        let red = Rgba([255, 40, 10, 255]);
        let blue = Rgba([20, 40, 255, 255]);
        let mut cover = RgbaImage::new(64, 32);
        for (x, _, pixel) in cover.enumerate_pixels_mut() {
            *pixel = if x < 32 { red } else { blue };
        }
        let mut options = DesignOptions {
            show_base: false,
            custom_cover_data_url: Some(encode_png_data_url(&cover).unwrap()),
            cover_fit_mode: Some("contain".into()),
            cover_scale: Some(0.8),
            cover_offset_x: Some(10.0),
            cover_offset_y: Some(-8.0),
            cover_rotation_deg: Some(90.0),
            ..Default::default()
        };
        let rendered = render_designed_icon_canvas(&options).unwrap();
        assert_eq!(*rendered.get_pixel(138, 90), red);
        assert_eq!(*rendered.get_pixel(138, 160), blue);
        assert_eq!(rendered.get_pixel(138, 58)[3], 0, "not on the folder tab");
        assert_eq!(
            rendered.get_pixel(195, 130)[3],
            0,
            "beyond the rotated cover"
        );
        options.cover_rotation_deg = Some(-90.0);
        let reversed = render_designed_icon_canvas(&options).unwrap();
        assert_eq!(*reversed.get_pixel(138, 90), blue);
        assert_eq!(*reversed.get_pixel(138, 160), red);

        options.cover_scale = Some(5.0);
        options.cover_rotation_deg = Some(43.0);
        let fills_flap = render_designed_icon_canvas(&options).unwrap();
        assert_eq!(
            fills_flap.get_pixel(16, 62)[3],
            0,
            "round corner is clipped"
        );
        assert_eq!(
            fills_flap.get_pixel(128, 62)[3],
            255,
            "flap center is filled"
        );
        assert_eq!(fills_flap.get_pixel(128, 215)[3], 0, "below the flap");

        options.show_cover = false;
        let hidden = render_designed_icon_canvas(&options).unwrap();
        assert!(hidden.pixels().all(|p| p[3] == 0));
    }

    #[test]
    fn text_moves_and_resizes_about_the_document_anchor() {
        let ink = Rgba([5, 240, 90, 255]);
        let mut original = RgbaImage::new(256, 256);
        for y in 147..155 {
            for x in 140..156 {
                original.put_pixel(x, y, ink);
            }
        }
        let mut options = DesignOptions {
            show_base: false,
            text_overlay_data_url: Some(encode_png_data_url(&original).unwrap()),
            ..Default::default()
        };
        assert_eq!(render_designed_icon_canvas(&options).unwrap(), original);
        options.text_scale = Some(1.0);
        options.text_rotation_deg = Some(0.0);
        options.text_offset_x = Some(0.0);
        options.text_offset_y = Some(0.0);
        assert_eq!(render_designed_icon_canvas(&options).unwrap(), original);

        options.text_offset_x = Some(15.0);
        options.text_offset_y = Some(-12.0);
        let moved = render_designed_icon_canvas(&options).unwrap();
        assert_eq!(*moved.get_pixel(163, 138), ink);
        assert_eq!(moved.get_pixel(148, 150)[3], 0);

        options.text_scale = Some(2.0);
        options.text_rotation_deg = Some(90.0);
        let transformed = render_designed_icon_canvas(&options).unwrap();
        assert_eq!(*transformed.get_pixel(151, 182), ink);
        assert_eq!(*transformed.get_pixel(151, 191), ink);
        assert_eq!(transformed.get_pixel(151, 205)[3], 0);
        assert_eq!(transformed.get_pixel(163, 138)[3], 0);

        options.text_offset_x = Some(256.0);
        let off_canvas = render_designed_icon_canvas(&options).unwrap();
        assert!(off_canvas.pixels().all(|p| p[3] == 0));
    }

    #[test]
    fn rotated_sticker_preserves_opacity_and_tint() {
        let sticker = RgbaImage::from_pixel(64, 32, Rgba([0, 255, 17, 255]));
        let options = DesignOptions {
            show_base: false,
            sticker_data_url: Some(encode_png_data_url(&sticker).unwrap()),
            sticker_scale: 0.5,
            sticker_opacity: 0.5,
            sticker_tint_hex: Some("#FF8811".into()),
            sticker_rotation_deg: Some(90.0),
            ..Default::default()
        };
        let rotated = render_designed_icon_canvas(&options).unwrap();
        assert_eq!(rotated.get_pixel(128, 200).0, [255, 136, 17, 128]);
        assert_eq!(rotated.get_pixel(172, 154)[3], 0);
    }

    #[test]
    fn affine_sampling_does_not_blend_hidden_rgb_into_rotated_edges() {
        let mut pixels = RgbaImage::new(2, 1);
        pixels.put_pixel(0, 0, Rgba([255, 0, 0, 255]));
        pixels.put_pixel(1, 0, Rgba([0, 0, 255, 0]));
        assert_eq!(sample_bilinear(&pixels, 0.5, 0.0).0, [255, 0, 0, 128]);
        assert_eq!(sample_bilinear(&pixels, -2.0, 0.0).0, [0; 4]);
    }

    #[test]
    fn invalid_transform_values_are_rejected_before_loading_assets() {
        let mut options = DesignOptions {
            cover_rotation_deg: Some(f32::NAN),
            ..Default::default()
        };
        assert!(
            render_designed_icon_canvas(&options)
                .unwrap_err()
                .contains("Cover angle")
        );
        options.cover_rotation_deg = None;
        options.text_scale = Some(1000.0);
        assert!(
            render_designed_icon_canvas(&options)
                .unwrap_err()
                .contains("Text size")
        );
        options.text_scale = None;
        options.text_offset_x = Some(f32::INFINITY);
        assert!(
            render_designed_icon_canvas(&options)
                .unwrap_err()
                .contains("Text horizontal")
        );
    }

    #[test]
    fn test_generate_designed_icon_composites_folder_and_sticker() {
        let temp_dir = std::env::temp_dir().join(format!(
            "test_designer_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&temp_dir).unwrap();

        // 1. Create a dummy sticker PNG (32x32 white star/box)
        let sticker_file = temp_dir.join("sticker.png");
        let mut sticker_img = RgbaImage::new(32, 32);
        for pixel in sticker_img.pixels_mut() {
            *pixel = Rgba([255, 255, 255, 255]);
        }
        sticker_img.save(&sticker_file).unwrap();

        let options = DesignOptions {
            hue: 210.0,
            saturation: 0.85,
            lightness: 0.55,
            custom_cover_path: None,
            custom_cover_data_url: None,
            cover_fit_mode: None,
            cover_scale: None,
            cover_offset_x: None,
            cover_offset_y: None,
            sticker_path: Some(sticker_file.to_str().unwrap().to_string()),
            sticker_data_url: None,
            sticker_scale: 0.5,
            sticker_offset_x: 0.0,
            sticker_offset_y: 0.0,
            sticker_opacity: 1.0,
            sticker_tint_hex: Some("#FFFFFF".to_string()),
            ..Default::default()
        };

        let result = generate_designed_icon_to_dir(options, &temp_dir)
            .expect("Should generate designed icon");
        assert!(
            result
                .preview_data_url
                .starts_with("data:image/png;base64,")
        );
        assert!(Path::new(&result.icon_path).exists());

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_generate_designed_icon_masks_cover_to_folder_front_flap() {
        let temp_dir = tempfile::tempdir().unwrap();
        let temp_path = temp_dir.path();

        let cover_file = temp_path.join("red_cover.png");
        let mut red_img = RgbaImage::new(100, 100);
        for pixel in red_img.pixels_mut() {
            *pixel = Rgba([255, 0, 0, 255]);
        }
        red_img.save(&cover_file).unwrap();

        let options = DesignOptions {
            hue: 210.0,
            saturation: 0.85,
            lightness: 0.55,
            custom_cover_path: Some(cover_file.to_str().unwrap().to_string()),
            custom_cover_data_url: None,
            cover_fit_mode: Some("cover".to_string()),
            cover_scale: Some(1.0),
            cover_offset_x: Some(0.0),
            cover_offset_y: Some(0.0),
            sticker_path: None,
            sticker_data_url: None,
            sticker_scale: 0.5,
            sticker_offset_x: 0.0,
            sticker_offset_y: 0.0,
            sticker_opacity: 1.0,
            sticker_tint_hex: None,
            ..Default::default()
        };

        let result = generate_designed_icon_to_dir(options, temp_path)
            .expect("Should generate designed icon");
        // Decode the preview to verify pixels
        let b64 = result.preview_data_url.split(',').nth(1).unwrap();
        let bytes = base64_decode(b64).expect("valid base64");
        let decoded = image::load_from_memory(&bytes)
            .expect("load image")
            .to_rgba8();

        // Folder top tab at (50, 45) must NOT be pure red (it must preserve folder tab base color)
        let tab_pixel = decoded.get_pixel(50, 45);
        assert_ne!(
            tab_pixel[0], 255,
            "Folder tab pixel at (50, 45) should not be overwritten by cover"
        );
        assert!(
            tab_pixel[2] > 100,
            "Folder tab pixel should preserve blue folder color"
        );

        // Front flap at (128, 120) MUST be red from the cover
        let flap_pixel = decoded.get_pixel(128, 120);
        assert_eq!(
            flap_pixel[0], 255,
            "Front flap pixel at (128, 120) should be covered by red cover"
        );

        // Front flap center at (128, 150) must be red (cover is placed there)
        let flap_pixel = decoded.get_pixel(128, 150);
        assert_eq!(
            flap_pixel[0], 255,
            "Front flap at (128, 150) should contain cover red pixel"
        );
        assert_eq!(flap_pixel[1], 0);
        assert_eq!(flap_pixel[2], 0);
    }

    #[test]
    fn test_designer_layer_visibility_and_text_overlay_composition() {
        let mut badge_img = RgbaImage::new(256, 256);
        for y in 120..140 {
            for x in 110..146 {
                badge_img.put_pixel(x, y, Rgba([20, 220, 90, 255]));
            }
        }
        let text_url = encode_png_data_url(&badge_img).unwrap();

        let mut cover_img = RgbaImage::new(64, 64);
        for px in cover_img.pixels_mut() {
            *px = Rgba([255, 0, 0, 255]);
        }
        let cover_url = encode_png_data_url(&cover_img).unwrap();

        let options = DesignOptions {
            hue: 210.0,
            saturation: 0.85,
            lightness: 0.55,
            custom_cover_data_url: Some(cover_url),
            text_overlay_data_url: Some(text_url),
            show_base: false,
            show_cover: false,
            show_sticker: true,
            show_text: true,
            ..Default::default()
        };

        let (_ico, preview_url) = render_designed_icon_bytes(&options).unwrap();
        let b64 = preview_url.split(',').nth(1).unwrap();
        let decoded = image::load_from_memory(&base64_decode(b64).unwrap())
            .unwrap()
            .to_rgba8();

        // With show_base=false and show_cover=false, folder corners & tab remain transparent
        assert_eq!(decoded.get_pixel(50, 45)[3], 0);
        assert_eq!(decoded.get_pixel(200, 100)[3], 0);

        // Text overlay badge pixels at (128, 130) must be green from text overlay
        let text_px = decoded.get_pixel(128, 130);
        assert_eq!(text_px, &Rgba([20, 220, 90, 255]));
    }

    #[test]
    fn test_render_designed_icon_sniffs_mismatched_cover_extension_and_falls_back_to_data_url() {
        use image::ImageEncoder;

        let tmp = tempfile::tempdir().unwrap();
        let mut png_bytes = Vec::new();
        let green_img = RgbaImage::from_pixel(64, 64, Rgba([20, 210, 80, 255]));
        image::codecs::png::PngEncoder::new(&mut png_bytes)
            .write_image(green_img.as_raw(), 64, 64, image::ExtendedColorType::Rgba8)
            .unwrap();

        let mismatched_cover = tmp.path().join("cover_mismatch.jpg");
        fs::write(&mismatched_cover, &png_bytes).unwrap();

        let options = DesignOptions {
            hue: 210.0,
            saturation: 0.85,
            lightness: 0.55,
            custom_cover_path: Some(mismatched_cover.to_str().unwrap().to_string()),
            custom_cover_data_url: None,
            show_cover: true,
            ..Default::default()
        };
        let (_ico, preview_url) = render_designed_icon_bytes(&options).unwrap();
        let b64 = preview_url.split(',').nth(1).unwrap();
        let decoded = image::load_from_memory(&base64_decode(b64).unwrap())
            .unwrap()
            .to_rgba8();
        let flap_px = decoded.get_pixel(128, 120);
        assert_eq!(flap_px[0], 20);
        assert_eq!(flap_px[1], 210);
        assert_eq!(flap_px[2], 80);

        // Corrupt path should fall back to custom_cover_data_url
        let corrupt_cover = tmp.path().join("corrupt.jpg");
        fs::write(&corrupt_cover, b"not an image").unwrap();
        let fallback_options = DesignOptions {
            hue: 210.0,
            saturation: 0.85,
            lightness: 0.55,
            custom_cover_path: Some(corrupt_cover.to_str().unwrap().to_string()),
            custom_cover_data_url: Some(encode_png_data_url(&green_img).unwrap()),
            show_cover: true,
            ..Default::default()
        };
        let (_ico2, preview_url2) = render_designed_icon_bytes(&fallback_options).unwrap();
        let b64_2 = preview_url2.split(',').nth(1).unwrap();
        let decoded2 = image::load_from_memory(&base64_decode(b64_2).unwrap())
            .unwrap()
            .to_rgba8();
        let flap_px2 = decoded2.get_pixel(128, 120);
        assert_eq!(flap_px2[1], 210);
    }

    #[test]
    fn test_generate_designed_icon_uses_content_addressed_sha256_and_full_sticker_scale() {
        let tmp = tempfile::tempdir().unwrap();
        let cover_v1 = tmp.path().join("asset.png");
        image::RgbaImage::from_pixel(64, 64, Rgba([240, 20, 40, 255]))
            .save(&cover_v1)
            .unwrap();

        let opts = DesignOptions {
            show_base: false,
            show_cover: false,
            show_sticker: true,
            show_text: false,
            sticker_path: Some(cover_v1.to_string_lossy().to_string()),
            sticker_scale: 1.0,
            sticker_offset_x: 0.0,
            sticker_offset_y: -26.0,
            ..Default::default()
        };
        let res1 = generate_designed_icon_to_dir(opts.clone(), tmp.path()).unwrap();
        let file_name1 = Path::new(&res1.icon_path)
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_string();
        assert!(file_name1.starts_with("design_v3_"));

        let b64 = res1.preview_data_url.split(',').nth(1).unwrap();
        let decoded = image::load_from_memory(&base64_decode(b64).unwrap())
            .unwrap()
            .to_rgba8();
        // Corner pixels inside 256x256 should be filled when sticker_scale == 1.0 (not clamped to 0.95).
        assert_eq!(decoded.get_pixel(2, 2)[3], 255);

        // Overwrite the source file with a different color while keeping identical options JSON:
        // content-addressed naming must yield a distinct file path so old renders aren't reused stale.
        image::RgbaImage::from_pixel(64, 64, Rgba([20, 220, 40, 255]))
            .save(&cover_v1)
            .unwrap();
        let res2 = generate_designed_icon_to_dir(opts, tmp.path()).unwrap();
        assert_ne!(res1.icon_path, res2.icon_path);
    }

    #[test]
    fn overlays_clip_to_folder_silhouette_when_base_is_visible() {
        let red_sticker = RgbaImage::from_pixel(64, 64, Rgba([255, 0, 0, 255]));
        let mut label_img = RgbaImage::new(256, 256);
        for y in 0..256 {
            for x in 0..256 {
                label_img.put_pixel(x, y, Rgba([0, 255, 0, 255]));
            }
        }
        let options = DesignOptions {
            show_base: true,
            show_cover: false,
            show_sticker: true,
            show_text: true,
            sticker_data_url: Some(encode_png_data_url(&red_sticker).unwrap()),
            sticker_scale: 1.0,
            sticker_offset_x: 0.0,
            sticker_offset_y: 0.0,
            text_overlay_data_url: Some(encode_png_data_url(&label_img).unwrap()),
            ..Default::default()
        };
        let rendered = render_designed_icon_canvas(&options).unwrap();
        assert_eq!(
            rendered.get_pixel(2, 2)[3],
            0,
            "Sticker and label must not paint outside the folder silhouette"
        );
        assert_eq!(
            rendered.get_pixel(250, 20)[3],
            0,
            "Top-right corner outside folder tab must remain transparent"
        );
        assert_eq!(
            rendered.get_pixel(128, 150)[3],
            255,
            "Inside the folder body must remain visible"
        );
    }

    #[test]
    fn gradient_base_renders_linear_radial_and_conic_with_opacity() {
        let stops = vec![
            GradientStop {
                color_hex: "#FF0000".into(),
                opacity: 1.0,
                position: 0.0,
            },
            GradientStop {
                color_hex: "#00FF00".into(),
                opacity: 1.0,
                position: 0.5,
            },
            GradientStop {
                color_hex: "#0000FF".into(),
                opacity: 0.5,
                position: 1.0,
            },
        ];
        for kind in [
            GradientKind::Linear,
            GradientKind::Radial,
            GradientKind::Conic,
        ] {
            let options = DesignOptions {
                show_base: true,
                gradient: Some(GradientOptions {
                    kind,
                    angle_deg: 0.0,
                    stops: stops.clone(),
                }),
                ..Default::default()
            };
            let rendered = render_designed_icon_canvas(&options).unwrap();
            assert_eq!(rendered.get_pixel(2, 2)[3], 0);
            assert!(rendered.get_pixel(128, 140)[3] > 0);
        }
        let linear = render_designed_icon_canvas(&DesignOptions {
            show_base: true,
            gradient: Some(GradientOptions {
                kind: GradientKind::Linear,
                angle_deg: 0.0,
                stops,
            }),
            ..Default::default()
        })
        .unwrap();
        let left = linear.get_pixel(30, 140);
        let right = linear.get_pixel(226, 140);
        assert!(left[0] > left[2], "left edge should favor red stop");
        assert!(right[2] > right[0], "right edge should favor blue stop");
        assert!(
            right[3] < left[3],
            "right stop at 0.5 opacity should be more translucent than left stop"
        );
    }
}
