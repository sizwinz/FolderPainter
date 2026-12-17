use crate::commands::color_icons::{
    base64_decode, encode_multi_res_ico, encode_png_data_url, tint_windows_folder,
};
#[cfg(feature = "tauri-shell")]
use crate::storage::paths::AppPaths;
use image::RgbaImage;
use image::imageops::FilterType;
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
    pub sticker_path: Option<String>,
    pub sticker_data_url: Option<String>,
    pub sticker_scale: f32,               // 0.15 to 0.95 (default 0.50)
    pub sticker_offset_x: f32,            // -100.0 to 100.0 pixels
    pub sticker_offset_y: f32,            // -100.0 to 100.0 pixels
    pub sticker_opacity: f32,             // 0.0 to 1.0 (default 1.0)
    pub sticker_tint_hex: Option<String>, // e.g. "#FFFFFF" or None
    #[serde(default)]
    pub text_overlay_data_url: Option<String>,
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
            sticker_path: None,
            sticker_data_url: None,
            sticker_scale: 0.50,
            sticker_offset_x: 0.0,
            sticker_offset_y: 0.0,
            sticker_opacity: 1.0,
            sticker_tint_hex: None,
            text_overlay_data_url: None,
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
            let s_alpha_byte = layer_buf[s_off + 3];
            if s_alpha_byte == 0 {
                continue;
            }
            let d_off = (canvas_row + dest_x) * 4;
            if s_alpha_byte == 255 {
                canvas_buf[d_off..d_off + 4].copy_from_slice(&layer_buf[s_off..s_off + 4]);
                continue;
            }

            let s_a = s_alpha_byte as f32 / 255.0;
            let d_a = canvas_buf[d_off + 3] as f32 / 255.0;
            let out_a = s_a + d_a * (1.0 - s_a);
            if out_a > 0.0 {
                let inv_s = 1.0 - s_a;
                canvas_buf[d_off] = ((layer_buf[s_off] as f32 * s_a
                    + canvas_buf[d_off] as f32 * d_a * inv_s)
                    / out_a)
                    .round() as u8;
                canvas_buf[d_off + 1] = ((layer_buf[s_off + 1] as f32 * s_a
                    + canvas_buf[d_off + 1] as f32 * d_a * inv_s)
                    / out_a)
                    .round() as u8;
                canvas_buf[d_off + 2] = ((layer_buf[s_off + 2] as f32 * s_a
                    + canvas_buf[d_off + 2] as f32 * d_a * inv_s)
                    / out_a)
                    .round() as u8;
                canvas_buf[d_off + 3] = (out_a * 255.0).round() as u8;
            }
        }
    }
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

                let resized_cover =
                    image::imageops::resize(&cover_rgba, target_w, target_h, FilterType::Lanczos3);

                let center_x = 128.0 + options.cover_offset_x.unwrap_or(0.0);
                let center_y = 136.0 + options.cover_offset_y.unwrap_or(0.0);
                let top_left_x = (center_x - (target_w as f32 / 2.0)).round() as i32;
                let top_left_y = (center_y - (target_h as f32 / 2.0)).round() as i32;

                composite_layer_clipped(&mut canvas, &resized_cover, top_left_x, top_left_y, true);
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

                // Folder front pocket center is around (128, 154)
                let center_x = 128.0 + options.sticker_offset_x;
                let center_y = 154.0 + options.sticker_offset_y;
                let top_left_x = (center_x - (target_w as f32 / 2.0)).round() as i32;
                let top_left_y = (center_y - (target_h as f32 / 2.0)).round() as i32;

                composite_layer_clipped(
                    &mut canvas,
                    &resized_sticker,
                    top_left_x,
                    top_left_y,
                    false,
                );
            }
        }
    }

    // 4. Composite Text / Badge overlay layer if enabled (already rasterized at 256x256 cleanly by UI canvas)
    if options.show_text
        && let Some(text_rgba) = load_layer_image(
            None,
            options.text_overlay_data_url.as_deref(),
            "Remote text overlay URL is not permitted",
        )?
    {
        let (tw, th) = (text_rgba.width(), text_rgba.height());
        if tw == 256 && th == 256 {
            composite_layer_clipped(&mut canvas, &text_rgba, 0, 0, false);
        } else if tw > 0 && th > 0 {
            let resized_text = image::imageops::resize(&text_rgba, 256, 256, FilterType::Lanczos3);
            composite_layer_clipped(&mut canvas, &resized_text, 0, 0, false);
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
