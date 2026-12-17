use crate::commands::color_icons::{
    base64_decode, encode_multi_res_ico, encode_png_data_url, tint_windows_folder,
};
#[cfg(feature = "tauri-shell")]
use crate::storage::paths::AppPaths;
use image::imageops::FilterType;
use image::{Rgba, RgbaImage};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesignOptions {
    pub hue: f32,
    pub saturation: f32,
    pub lightness: f32,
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
    #[serde(default)]
    pub text_overlay_data_url: Option<String>,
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
            text_overlay_data_url: None,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesignedIconResult {
    pub icon_path: String,
    pub preview_data_url: String,
}

fn parse_hex_color(hex: &str) -> Option<(u8, u8, u8)> {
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

fn composite_layer_clipped(
    canvas: &mut RgbaImage,
    layer: &RgbaImage,
    top_left_x: i32,
    top_left_y: i32,
    clip_to_front_flap: bool,
) {
    let (lw, lh) = (layer.width() as i32, layer.height() as i32);
    let x_start = 0.max(-top_left_x);
    let y_start = 0.max(-top_left_y);
    let x_end = lw.min(256 - top_left_x);
    let y_end = lh.min(256 - top_left_y);
    if x_start >= x_end || y_start >= y_end {
        return;
    }

    let flap_mask = if clip_to_front_flap {
        Some(front_flap_mask())
    } else {
        None
    };
    let canvas_buf = canvas.as_mut();
    let layer_buf = layer.as_raw();
    let lw_usize = lw as usize;

    for sy in y_start..y_end {
        let dest_y = (top_left_y + sy) as usize;
        let layer_row = (sy as usize) * lw_usize;
        let canvas_row = dest_y * 256;
        for sx in x_start..x_end {
            let dest_x = (top_left_x + sx) as usize;
            if let Some(mask) = flap_mask
                && !mask[canvas_row + dest_x]
            {
                continue;
            }
            let s_off = (layer_row + sx as usize) * 4;
            let d_off = (canvas_row + dest_x) * 4;
            blend_pixel(
                &mut canvas_buf[d_off..d_off + 4],
                &layer_buf[s_off..s_off + 4],
            );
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
    clip_to_front_flap: bool,
) {
    let [from_x, from_y] = transform.source_pivot;
    let [to_x, to_y] = transform.destination_pivot;
    let [inv_x, inv_y] = transform.source_pixels_per_canvas_pixel;
    let (sin, cos) = transform.clockwise_deg.to_radians().sin_cos();
    let mask = clip_to_front_flap.then(front_flap_mask);
    for (x, y, dest) in canvas.enumerate_pixels_mut() {
        if mask.is_some_and(|m| !m[(y * 256 + x) as usize]) {
            continue;
        }
        let dx = x as f32 + 0.5 - to_x;
        let dy = y as f32 + 0.5 - to_y;
        let source = sample_bilinear(
            layer,
            from_x + (cos * dx + sin * dy) * inv_x - 0.5,
            from_y + (cos * dy - sin * dx) * inv_y - 0.5,
        );
        blend_pixel(&mut dest.0, &source.0);
    }
}

pub(crate) fn validate_layer_transforms(options: &DesignOptions) -> Result<(), String> {
    for (value, min, max, name) in [
        (options.cover_rotation_deg, -180.0, 180.0, "Cover angle"),
        (options.sticker_rotation_deg, -180.0, 180.0, "Sticker angle"),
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
        (Some(options.sticker_scale), "Sticker scale"),
        (Some(options.sticker_offset_x), "Sticker horizontal offset"),
        (Some(options.sticker_offset_y), "Sticker vertical offset"),
        (Some(options.sticker_opacity), "Sticker opacity"),
    ] {
        if value.is_some_and(|v| !v.is_finite()) {
            return Err(format!("{name} must be finite."));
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

#[cfg(feature = "tauri-shell")]
#[tauri::command(async)]
pub async fn generate_designed_icon(options: DesignOptions) -> Result<DesignedIconResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base_dir = AppPaths::default_local()
            .map(|p| p.designed_icons_dir())
            .map_err(|e| format!("Failed to locate designed icons storage: {e}"))?;
        generate_designed_icon_to_dir(options, &base_dir)
    })
    .await
    .map_err(|e| format!("Icon designer task failed: {e}"))?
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
        tint_windows_folder(options.hue, options.saturation, options.lightness)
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
                    composite_layer_clipped(&mut canvas, &resized, left, top, true);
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
                        true,
                    );
                }
            }
        }
    }

    // 3. Load and composite Sticker layer if enabled
    if options.show_sticker {
        let sticker_img_opt = load_layer_image(
            options.sticker_path.as_deref(),
            options.sticker_data_url.as_deref(),
            "Remote sticker URL is not permitted",
        )?;

        if let Some(sticker_rgba) = sticker_img_opt {
            let (sw, sh) = (sticker_rgba.width(), sticker_rgba.height());
            if sw > 0 && sh > 0 {
                let scale = options.sticker_scale.clamp(0.15, 1.0);
                let max_box = (256.0 * scale).round() as u32;

                let (target_w, target_h) = if sw >= sh {
                    let h = ((sh as f32 / sw as f32) * max_box as f32).round() as u32;
                    (max_box.max(1), h.max(1))
                } else {
                    let w = ((sw as f32 / sh as f32) * max_box as f32).round() as u32;
                    (w.max(1), max_box.max(1))
                };

                let mut resized_sticker = image::imageops::resize(
                    &sticker_rgba,
                    target_w,
                    target_h,
                    FilterType::Lanczos3,
                );

                let tint_rgb = options
                    .sticker_tint_hex
                    .as_deref()
                    .and_then(parse_hex_color);
                let opacity = options.sticker_opacity.clamp(0.0, 1.0);

                if tint_rgb.is_some() || opacity < 1.0 {
                    for pixel in resized_sticker.pixels_mut() {
                        if pixel[3] > 0 {
                            if let Some((tr, tg, tb)) = tint_rgb {
                                pixel[0] = tr;
                                pixel[1] = tg;
                                pixel[2] = tb;
                            }
                            if opacity < 1.0 {
                                pixel[3] = ((pixel[3] as f32) * opacity).round() as u8;
                            }
                        }
                    }
                }

                let center_x = OVERLAY_PIVOT[0] + layer_offset(options.sticker_offset_x);
                let center_y = OVERLAY_PIVOT[1] + layer_offset(options.sticker_offset_y);
                let degrees = options.sticker_rotation_deg.unwrap_or(0.0);
                if degrees == 0.0 {
                    let left = (center_x - target_w as f32 / 2.0).round() as i32;
                    let top = (center_y - target_h as f32 / 2.0).round() as i32;
                    composite_layer_clipped(&mut canvas, &resized_sticker, left, top, false);
                } else {
                    composite_transformed_layer(
                        &mut canvas,
                        &resized_sticker,
                        LayerTransform {
                            source_pivot: [target_w as f32 / 2.0, target_h as f32 / 2.0],
                            destination_pivot: [center_x, center_y],
                            source_pixels_per_canvas_pixel: [1.0, 1.0],
                            clockwise_deg: degrees,
                        },
                        false,
                    );
                }
            }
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
                    composite_layer_clipped(&mut canvas, &text_rgba, 0, 0, false);
                } else {
                    let resized =
                        image::imageops::resize(&text_rgba, 256, 256, FilterType::Lanczos3);
                    composite_layer_clipped(&mut canvas, &resized, 0, 0, false);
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
                    false,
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
}
