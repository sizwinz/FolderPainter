use crate::storage::paths::AppPaths;
use image::imageops::FilterType;
use image::{ExtendedColorType, ImageEncoder, Rgba, RgbaImage, codecs::png::PngEncoder};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PresetColor {
    pub name: String,
    pub hex: String,
    pub hue: f32,
    pub saturation: f32,
    pub lightness: f32,
}

pub fn list_preset_colors() -> Vec<PresetColor> {
    vec![
        PresetColor {
            name: "Default (Windows)".to_string(),
            hex: "#FFDA73".to_string(),
            hue: 44.0,
            saturation: 1.0,
            lightness: 0.73,
        },
        PresetColor {
            name: "Crimson Red".to_string(),
            hex: "#E53935".to_string(),
            hue: 356.0,
            saturation: 0.79,
            lightness: 0.55,
        },
        PresetColor {
            name: "Amber Orange".to_string(),
            hex: "#FB8C00".to_string(),
            hue: 33.0,
            saturation: 1.0,
            lightness: 0.49,
        },
        PresetColor {
            name: "Emerald Green".to_string(),
            hex: "#43A047".to_string(),
            hue: 123.0,
            saturation: 0.41,
            lightness: 0.45,
        },
        PresetColor {
            name: "Teal Mint".to_string(),
            hex: "#00897B".to_string(),
            hue: 174.0,
            saturation: 1.0,
            lightness: 0.27,
        },
        PresetColor {
            name: "Sky Azure".to_string(),
            hex: "#039BE5".to_string(),
            hue: 199.0,
            saturation: 0.97,
            lightness: 0.45,
        },
        PresetColor {
            name: "Cobalt Blue".to_string(),
            hex: "#1E88E5".to_string(),
            hue: 208.0,
            saturation: 0.79,
            lightness: 0.51,
        },
        PresetColor {
            name: "Royal Indigo".to_string(),
            hex: "#3949AB".to_string(),
            hue: 232.0,
            saturation: 0.50,
            lightness: 0.45,
        },
        PresetColor {
            name: "Vibrant Violet".to_string(),
            hex: "#8E24AA".to_string(),
            hue: 287.0,
            saturation: 0.65,
            lightness: 0.40,
        },
        PresetColor {
            name: "Rose Pink".to_string(),
            hex: "#D81B60".to_string(),
            hue: 338.0,
            saturation: 0.78,
            lightness: 0.48,
        },
        PresetColor {
            name: "Warm Brown".to_string(),
            hex: "#6D4C41".to_string(),
            hue: 14.0,
            saturation: 0.25,
            lightness: 0.34,
        },
        PresetColor {
            name: "Slate Gray".to_string(),
            hex: "#546E7A".to_string(),
            hue: 200.0,
            saturation: 0.19,
            lightness: 0.40,
        },
        PresetColor {
            name: "Graphite Black".to_string(),
            hex: "#212121".to_string(),
            hue: 0.0,
            saturation: 0.0,
            lightness: 0.16,
        },
    ]
}

// Clean-room MIT-licensed folder template generated procedurally by FolderPainter.
pub const DEFAULT_WINDOWS_FOLDER_PNG: &[u8] =
    include_bytes!("../../../../src-tauri/assets/windows_default_folder.png");

fn rounded_rect_sdf(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> f32 {
    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;
    let hw = (x1 - x0) * 0.5 - r;
    let hh = (y1 - y0) * 0.5 - r;
    let dx = (px - cx).abs() - hw;
    let dy = (py - cy).abs() - hh;
    let out_dist = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt();
    let in_dist = dx.max(dy).min(0.0);
    out_dist + in_dist - r
}

fn back_folder_sdf(px: f32, py: f32) -> f32 {
    let d_body = rounded_rect_sdf(px, py, 16.0, 56.0, 240.0, 212.0, 16.0);
    let step_x = ((px - 98.0) / 22.0).clamp(0.0, 1.0);
    let smooth_x = step_x * step_x * (3.0 - 2.0 * step_x);
    let top_edge = 36.0 + smooth_x * 20.0;
    let d_tab_rect = rounded_rect_sdf(px, py, 16.0, 36.0, 118.0, 120.0, 14.0);
    let d_slope = top_edge - py;
    let d_tab = d_tab_rect.max(d_slope);
    d_body.min(d_tab)
}

/// Renders an original, clean-room 256x256 3D Fluent-style default golden folder image.
pub fn render_clean_room_default_folder() -> RgbaImage {
    let mut img = RgbaImage::new(256, 256);
    let sub = 3usize;
    let inv = 1.0 / sub as f32;

    for y in 0..256u32 {
        for x in 0..256u32 {
            let mut acc_r = 0.0f32;
            let mut acc_g = 0.0f32;
            let mut acc_b = 0.0f32;
            let mut acc_a = 0.0f32;

            for sy in 0..sub {
                for sx in 0..sub {
                    let px = x as f32 + (sx as f32 + 0.5) * inv;
                    let py = y as f32 + (sy as f32 + 0.5) * inv;

                    let d_front = rounded_rect_sdf(px, py, 16.0, 66.0, 240.0, 214.0, 16.0);
                    let d_back = back_folder_sdf(px, py);
                    let d_shadow = rounded_rect_sdf(px, py - 5.0, 20.0, 206.0, 236.0, 222.0, 14.0);

                    let mut r = 0.0f32;
                    let mut g = 0.0f32;
                    let mut b = 0.0f32;
                    let mut a = 0.0f32;

                    // Soft ambient bottom shadow (neutral dark gray tint preserved during HSL tint)
                    if d_shadow < 6.0 {
                        let sh_cov = (1.0 - (d_shadow + 1.0) / 7.0).clamp(0.0, 1.0);
                        let sh_a = sh_cov * sh_cov * 0.28;
                        r = 20.0;
                        g = 20.0;
                        b = 20.0;
                        a = sh_a;
                    }

                    // Back tab & rear folder shell
                    if d_back < 0.8 {
                        let cov = (0.8 - d_back).clamp(0.0, 1.0);
                        let t_y = ((py - 36.0) / 176.0).clamp(0.0, 1.0);
                        let l_back = 0.54 - t_y * 0.08;
                        let (br, bg, bb) = hsl_to_rgb(41.0, 0.96, l_back);
                        let out_a = cov + a * (1.0 - cov);
                        if out_a > 0.0 {
                            r = (br as f32 * cov + r * a * (1.0 - cov)) / out_a;
                            g = (bg as f32 * cov + g * a * (1.0 - cov)) / out_a;
                            b = (bb as f32 * cov + b * a * (1.0 - cov)) / out_a;
                            a = out_a;
                        }
                    }

                    // Inner crevice shadow right above front pocket
                    if d_back < 0.0 && d_front >= -1.0 && (58.0..=72.0).contains(&py) {
                        let depth_sh = ((py - 58.0) / 10.0).clamp(0.0, 1.0) * 0.16;
                        r *= 1.0 - depth_sh;
                        g *= 1.0 - depth_sh;
                        b *= 1.0 - depth_sh;
                    }

                    // Front pocket flap
                    if d_front < 0.8 {
                        let cov = (0.8 - d_front).clamp(0.0, 1.0);
                        let t_y = ((py - 66.0) / 148.0).clamp(0.0, 1.0);
                        let t_x = ((px - 16.0) / 224.0).clamp(0.0, 1.0);
                        let mut lit = 0.74 - t_y * 0.09 + (0.5 - t_x) * 0.03;
                        if py < 68.5 {
                            lit += 0.04;
                        }
                        if py > 211.0 {
                            lit -= 0.04;
                        }
                        let (fr, fg, fb) = hsl_to_rgb(44.5, 0.98, lit.clamp(0.0, 0.98));
                        let out_a = cov + a * (1.0 - cov);
                        if out_a > 0.0 {
                            r = (fr as f32 * cov + r * a * (1.0 - cov)) / out_a;
                            g = (fg as f32 * cov + g * a * (1.0 - cov)) / out_a;
                            b = (fb as f32 * cov + b * a * (1.0 - cov)) / out_a;
                            a = out_a;
                        }
                    }

                    acc_r += r * a;
                    acc_g += g * a;
                    acc_b += b * a;
                    acc_a += a;
                }
            }

            let samples = (sub * sub) as f32;
            let avg_a = acc_a / samples;
            if avg_a > 0.002 {
                let final_r = (acc_r / acc_a).round().clamp(0.0, 255.0) as u8;
                let final_g = (acc_g / acc_a).round().clamp(0.0, 255.0) as u8;
                let final_b = (acc_b / acc_a).round().clamp(0.0, 255.0) as u8;
                let final_a = (avg_a * 255.0).round().clamp(0.0, 255.0) as u8;
                img.put_pixel(x, y, Rgba([final_r, final_g, final_b, final_a]));
            }
        }
    }
    img
}

pub fn is_default_windows_color(hue: f32, sat: f32, lit: f32) -> bool {
    let h = hue.clamp(0.0, 360.0);
    let s = sat.clamp(0.0, 1.0);
    let l = lit.clamp(0.0, 1.0);
    (h - 44.0).abs() <= 2.5 && s >= 0.94 && (l - 0.725).abs() <= 0.05
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneratedIconResult {
    pub icon_path: String,
    pub preview_data_url: String,
}

pub fn build_preset_ico_bytes(
    hue: f32,
    saturation: f32,
    lightness: f32,
) -> Result<Vec<u8>, String> {
    let img256 = tint_windows_folder(hue, saturation, lightness);
    encode_multi_res_ico(&img256).map_err(|e| format!("Failed to encode ICO file: {}", e))
}

pub fn get_default_folder_preview() -> Result<String, String> {
    let b64 = base64_encode(DEFAULT_WINDOWS_FOLDER_PNG);
    Ok(format!("data:image/png;base64,{}", b64))
}

pub fn color_icon_filename(hue: f32, saturation: f32, lightness: f32) -> String {
    let h_int = (hue.clamp(0.0, 360.0) * 10.0).round() as u32;
    let s_int = (saturation.clamp(0.0, 1.0) * 100.0).round() as u32;
    let l_int = (lightness.clamp(0.0, 1.0) * 100.0).round() as u32;
    format!("folder_v3_h{}_s{}_l{}.ico", h_int, s_int, l_int)
}

pub fn ensure_color_icon_file_in_dir(
    base_dir: &Path,
    hue: f32,
    saturation: f32,
    lightness: f32,
    precomputed_ico_hint: Option<&Path>,
) -> Result<PathBuf, String> {
    fs::create_dir_all(base_dir).map_err(|e| format!("Failed to create icons directory: {e}"))?;
    let output_path = base_dir.join(color_icon_filename(hue, saturation, lightness));
    if output_path.is_file() {
        return Ok(output_path);
    }
    if let Some(hint) = precomputed_ico_hint
        && hint.is_file()
        && fs::copy(hint, &output_path).is_ok()
    {
        return Ok(output_path);
    }
    let ico_bytes = build_preset_ico_bytes(hue, saturation, lightness)?;
    fs::write(&output_path, ico_bytes).map_err(|e| format!("Failed to write icon file: {e}"))?;
    Ok(output_path)
}

pub fn generate_color_icon_to_dir(
    base_dir: &Path,
    hue: f32,
    saturation: f32,
    lightness: f32,
) -> Result<GeneratedIconResult, String> {
    fs::create_dir_all(base_dir).map_err(|e| format!("Failed to create icons directory: {e}"))?;

    let filename = color_icon_filename(hue, saturation, lightness);
    let output_path = base_dir.join(filename);

    let img256 = tint_windows_folder(hue, saturation, lightness);
    let preview_data_url = encode_png_data_url(&img256)?;

    if !output_path.exists() {
        let ico_bytes = encode_multi_res_ico(&img256)
            .map_err(|e| format!("Failed to encode ICO file: {}", e))?;
        fs::write(&output_path, ico_bytes)
            .map_err(|e| format!("Failed to write icon file: {}", e))?;
    }

    Ok(GeneratedIconResult {
        icon_path: output_path.to_string_lossy().to_string(),
        preview_data_url,
    })
}

pub fn generate_color_icon_sync(
    hue: f32,
    saturation: f32,
    lightness: f32,
) -> Result<GeneratedIconResult, String> {
    let base_dir = get_icons_cache_dir()?;
    generate_color_icon_to_dir(&base_dir, hue, saturation, lightness)
}

pub fn get_icons_cache_dir() -> Result<PathBuf, String> {
    let paths = AppPaths::default_local()?;
    fs::create_dir_all(paths.icons_dir())
        .map_err(|e| format!("Failed to create icons directory: {}", e))?;
    Ok(paths.icons_dir())
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (u8, u8, u8) {
    let h = (h % 360.0 + 360.0) % 360.0;
    let s = s.clamp(0.0, 1.0);
    let l = l.clamp(0.0, 1.0);

    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;

    let (r_prime, g_prime, b_prime) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };

    (
        ((r_prime + m) * 255.0).round() as u8,
        ((g_prime + m) * 255.0).round() as u8,
        ((b_prime + m) * 255.0).round() as u8,
    )
}

fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;

    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let delta = max - min;

    let l = (max + min) / 2.0;

    if delta == 0.0 {
        return (0.0, 0.0, l);
    }

    let s = if l <= 0.5 {
        delta / (max + min)
    } else {
        delta / (2.0 - max - min)
    };

    let h = if max == rf {
        let seg = (gf - bf) / delta;
        60.0 * (if seg < 0.0 { seg + 6.0 } else { seg })
    } else if max == gf {
        60.0 * (((bf - rf) / delta) + 2.0)
    } else {
        60.0 * (((rf - gf) / delta) + 4.0)
    };

    (h.rem_euclid(360.0), s.clamp(0.0, 1.0), l.clamp(0.0, 1.0))
}

enum TemplatePixel {
    Transparent,
    NeutralShadow([u8; 4]),
    Tinted {
        hue_delta: f32,
        s: f32,
        l: f32,
        alpha: u8,
    },
}

struct CachedFolderTemplate {
    raw: RgbaImage,
    pixels: Vec<TemplatePixel>,
}

static DEFAULT_FOLDER_CACHE: OnceLock<CachedFolderTemplate> = OnceLock::new();
static FOLDER_SILHOUETTE_ALPHA: OnceLock<Vec<u8>> = OnceLock::new();

pub fn folder_silhouette_alpha() -> &'static [u8] {
    FOLDER_SILHOUETTE_ALPHA.get_or_init(|| {
        default_folder_template()
            .pixels
            .iter()
            .map(|p| match *p {
                TemplatePixel::Tinted { alpha, .. } => alpha,
                TemplatePixel::Transparent | TemplatePixel::NeutralShadow(_) => 0,
            })
            .collect()
    })
}

fn default_folder_template() -> &'static CachedFolderTemplate {
    DEFAULT_FOLDER_CACHE.get_or_init(|| {
        let raw = image::load_from_memory(DEFAULT_WINDOWS_FOLDER_PNG)
            .expect("Valid embedded windows_default_folder.png")
            .to_rgba8();
        let pixels = raw
            .as_raw()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| {
                let alpha = p[3];
                if alpha == 0 {
                    return TemplatePixel::Transparent;
                }
                let (src_h, src_s, src_l) = rgb_to_hsl(p[0], p[1], p[2]);
                if src_s < 0.12 && src_l < 0.25 {
                    TemplatePixel::NeutralShadow([p[0], p[1], p[2], alpha])
                } else {
                    TemplatePixel::Tinted {
                        hue_delta: src_h - 44.0,
                        s: src_s,
                        l: src_l,
                        alpha,
                    }
                }
            })
            .collect();
        CachedFolderTemplate { raw, pixels }
    })
}

pub fn tint_windows_folder(target_hue: f32, target_sat: f32, target_lit: f32) -> RgbaImage {
    let tmpl = default_folder_template();

    if is_default_windows_color(target_hue, target_sat, target_lit) {
        return tmpl.raw.clone();
    }

    let (width, height) = tmpl.raw.dimensions();
    let mut out_bytes = vec![0u8; (width * height * 4) as usize];

    let h_clamped = (target_hue % 360.0 + 360.0) % 360.0;
    let s_clamped = target_sat.clamp(0.0, 1.0);
    let l_clamped = target_lit.clamp(0.0, 1.0);

    for (dst, src) in out_bytes
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(tmpl.pixels.iter())
    {
        match *src {
            TemplatePixel::Transparent => {}
            TemplatePixel::NeutralShadow(px) => {
                dst.copy_from_slice(&px);
            }
            TemplatePixel::Tinted {
                hue_delta,
                s,
                l,
                alpha,
            } => {
                let new_h = (h_clamped + hue_delta).rem_euclid(360.0);
                let new_s = if s_clamped == 0.0 {
                    0.0
                } else {
                    (s * (s_clamped / 0.98)).clamp(0.0, 1.0)
                };
                let new_l = if l_clamped <= 0.725 {
                    l * (l_clamped / 0.725)
                } else {
                    l + (1.0 - l) * ((l_clamped - 0.725) / 0.275)
                }
                .clamp(0.0, 1.0);

                let (r, g, b) = hsl_to_rgb(new_h, new_s, new_l);
                dst[0] = r;
                dst[1] = g;
                dst[2] = b;
                dst[3] = alpha;
            }
        }
    }

    RgbaImage::from_raw(width, height, out_bytes)
        .expect("Tinted output buffer dimensions must match template")
}

pub fn render_folder_canvas(hue: f32, saturation: f32, lightness: f32) -> RgbaImage {
    tint_windows_folder(hue, saturation, lightness)
}

fn sample_gradient_stops(stops: &[(u8, u8, u8, f32, f32)], t: f32) -> (u8, u8, u8, f32) {
    let t = t.clamp(0.0, 1.0);
    if stops.len() == 1 || t <= stops[0].4 {
        let s = stops[0];
        return (s.0, s.1, s.2, s.3);
    }
    let last = stops[stops.len() - 1];
    if t >= last.4 {
        return (last.0, last.1, last.2, last.3);
    }
    for pair in stops.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if t <= b.4 {
            let span = (b.4 - a.4).max(f32::EPSILON);
            let f = ((t - a.4) / span).clamp(0.0, 1.0);
            let lerp = |u: f32, v: f32| u + (v - u) * f;
            return (
                lerp(a.0 as f32, b.0 as f32).round().clamp(0.0, 255.0) as u8,
                lerp(a.1 as f32, b.1 as f32).round().clamp(0.0, 255.0) as u8,
                lerp(a.2 as f32, b.2 as f32).round().clamp(0.0, 255.0) as u8,
                lerp(a.3, b.3).clamp(0.0, 1.0),
            );
        }
    }
    (last.0, last.1, last.2, last.3)
}

/// Renders a folder base tinted with a 2- or 3-stop gradient while preserving
/// the clean-room 3D shading and drop shadow. `kind`: 0=linear, 1=radial, 2=conic.
pub fn tint_windows_folder_gradient(
    raw_stops: &[(u8, u8, u8, f32, f32)],
    kind: u8,
    angle_deg: f32,
) -> RgbaImage {
    let mut stops = raw_stops.to_vec();
    stops.sort_by(|a, b| a.4.total_cmp(&b.4));
    let tmpl = default_folder_template();
    let (width, height) = tmpl.raw.dimensions();
    let mut out_bytes = vec![0u8; (width * height * 4) as usize];
    let rad = angle_deg.to_radians();
    let (cos_a, sin_a) = (rad.cos(), rad.sin());
    for (idx, (dst, src)) in out_bytes
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(tmpl.pixels.iter())
        .enumerate()
    {
        match *src {
            TemplatePixel::Transparent => {}
            TemplatePixel::NeutralShadow(px) => dst.copy_from_slice(&px),
            TemplatePixel::Tinted {
                hue_delta,
                s,
                l,
                alpha,
            } => {
                let x = (idx % width as usize) as f32;
                let y = (idx / width as usize) as f32;
                let nx = ((x - 16.0) / 224.0).clamp(0.0, 1.0) - 0.5;
                let ny = ((y - 36.0) / 176.0).clamp(0.0, 1.0) - 0.5;
                let t = match kind {
                    1 => (nx.hypot(ny) * 1.85).clamp(0.0, 1.0),
                    2 => {
                        let angle = ny.atan2(nx) - rad;
                        angle.rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU
                    }
                    _ => (0.5 + nx * cos_a + ny * sin_a).clamp(0.0, 1.0),
                };
                let (gr, gg, gb, stop_alpha) = sample_gradient_stops(&stops, t);
                let (gh, gs, gl) = rgb_to_hsl(gr, gg, gb);
                let new_h = (gh + hue_delta).rem_euclid(360.0);
                let new_s = if gs == 0.0 {
                    0.0
                } else {
                    (s * (gs / 0.98)).clamp(0.0, 1.0)
                };
                let new_l = if gl <= 0.725 {
                    l * (gl / 0.725)
                } else {
                    l + (1.0 - l) * ((gl - 0.725) / 0.275)
                }
                .clamp(0.0, 1.0);
                let (r, g, b) = hsl_to_rgb(new_h, new_s, new_l);
                dst[0] = r;
                dst[1] = g;
                dst[2] = b;
                dst[3] = ((alpha as f32) * stop_alpha).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    RgbaImage::from_raw(width, height, out_bytes)
        .expect("Gradient output buffer dimensions must match template")
}

pub fn encode_multi_res_ico(source_256: &RgbaImage) -> Result<Vec<u8>, image::ImageError> {
    let sizes = [256u32, 48, 32, 16];
    let mut png_buffers: Vec<(u32, Vec<u8>)> = Vec::with_capacity(sizes.len());

    for &size in &sizes {
        let resized: Cow<'_, RgbaImage> = if size == 256 {
            Cow::Borrowed(source_256)
        } else {
            Cow::Owned(image::imageops::resize(
                source_256,
                size,
                size,
                FilterType::Lanczos3,
            ))
        };

        let mut buf = Vec::new();
        let encoder = PngEncoder::new(&mut buf);
        encoder.write_image(resized.as_raw(), size, size, ExtendedColorType::Rgba8)?;

        png_buffers.push((size, buf));
    }

    let mut ico = Vec::new();
    ico.extend_from_slice(&0u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&(png_buffers.len() as u16).to_le_bytes());

    let header_size = 6 + (png_buffers.len() * 16);
    let mut current_offset = header_size as u32;

    for (size, data) in &png_buffers {
        let width_byte = if *size >= 256 { 0 } else { *size as u8 };
        let height_byte = width_byte;
        let bytes_in_res = data.len() as u32;

        ico.push(width_byte);
        ico.push(height_byte);
        ico.push(0u8);
        ico.push(0u8);
        ico.extend_from_slice(&1u16.to_le_bytes());
        ico.extend_from_slice(&32u16.to_le_bytes());
        ico.extend_from_slice(&bytes_in_res.to_le_bytes());
        ico.extend_from_slice(&current_offset.to_le_bytes());

        current_offset += bytes_in_res;
    }

    for (_, data) in &png_buffers {
        ico.extend_from_slice(data);
    }

    Ok(ico)
}

pub fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let clean = s.trim();
    let mut table = [255u8; 256];
    for (i, &b) in b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
        .iter()
        .enumerate()
    {
        table[b as usize] = i as u8;
    }

    let mut out = Vec::new();
    let mut buffer = 0u32;
    let mut bits = 0;

    for &b in clean.as_bytes() {
        if b == b'=' {
            break;
        }
        let val = table[b as usize];
        if val == 255 {
            if b.is_ascii_whitespace() {
                continue;
            }
            return None;
        }
        buffer = (buffer << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buffer >> bits) & 0xFF) as u8);
        }
    }
    Some(out)
}

const BASE64_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0];
        let b1 = if chunk.len() > 1 { chunk[1] } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] } else { 0 };

        out.push(BASE64_ALPHABET[(b0 >> 2) as usize] as char);
        out.push(BASE64_ALPHABET[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);

        if chunk.len() > 1 {
            out.push(BASE64_ALPHABET[(((b1 & 0x0F) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }

        if chunk.len() > 2 {
            out.push(BASE64_ALPHABET[(b2 & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub fn encode_png_data_url(img: &RgbaImage) -> Result<String, String> {
    let mut buf = Vec::new();
    let encoder = PngEncoder::new(&mut buf);
    encoder
        .write_image(
            img.as_raw(),
            img.width(),
            img.height(),
            ExtendedColorType::Rgba8,
        )
        .map_err(|e| format!("PNG encode error: {}", e))?;

    let b64 = base64_encode(&buf);
    Ok(format!("data:image/png;base64,{}", b64))
}

pub fn color_design_json(hue: f32, saturation: f32, lightness: f32) -> String {
    serde_json::json!({
        "version": 1,
        "hue": hue,
        "saturation": saturation,
        "lightness": lightness,
        "showBase": true,
        "showCover": false,
        "showSticker": false,
        "showText": false,
        "stickerTintHex": null
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    #[test]
    fn test_tint_windows_folder_uses_default_icon_and_preserves_alpha_and_silhouette() {
        let tinted = tint_windows_folder(210.0, 0.85, 0.55);
        assert_eq!(tinted.width(), 256);
        assert_eq!(tinted.height(), 256);

        let corner_pixel = tinted.get_pixel(0, 0);
        assert_eq!(corner_pixel[3], 0, "Top-left corner must be transparent");

        let flap_pixel = tinted.get_pixel(128, 120);
        assert_eq!(flap_pixel[3], 255, "Folder flap must be opaque");
        assert!(
            flap_pixel[2] > flap_pixel[0],
            "Blue channel must dominate for 210 hue"
        );

        let slot_pixel = tinted.get_pixel(100, 75);
        assert!(
            slot_pixel[2] > slot_pixel[0],
            "Position (100, 75) must be folder body, not white paper"
        );
    }

    #[test]
    fn test_encode_png_data_url_valid() {
        let img = render_folder_canvas(48.0, 0.98, 0.60);
        let data_url = encode_png_data_url(&img).unwrap();
        assert!(data_url.starts_with("data:image/png;base64,"));
        assert!(data_url.len() > 100);
    }

    #[test]
    fn test_generate_color_icon_produces_valid_ico() {
        let tmp = tempfile::tempdir().unwrap();
        let res = generate_color_icon_to_dir(tmp.path(), 210.0, 0.85, 0.55).unwrap();
        let icon_path = Path::new(&res.icon_path);

        assert!(icon_path.exists(), "Generated icon file should exist");
        assert!(res.preview_data_url.starts_with("data:image/png;base64,"));
        let b64 = res.preview_data_url.split(',').nth(1).unwrap();
        let decoded_bytes = base64_decode(b64).expect("valid base64");
        let decoded = image::load_from_memory(&decoded_bytes)
            .expect("load image")
            .to_rgba8();
        assert_eq!(
            decoded.get_pixel(0, 0)[3],
            0,
            "Top-left corner must be transparent"
        );

        let bytes = fs::read(icon_path).unwrap();
        assert!(bytes.len() > 100, "ICO file should contain icon data");
        assert_eq!(
            &bytes[0..4],
            &[0x00, 0x00, 0x01, 0x00],
            "Should have valid ICO header"
        );

        let presets = list_preset_colors();
        assert_eq!(presets.len(), 13, "Should have 13 preset colors");
    }

    #[test]
    fn test_default_windows_folder_uses_clean_room_golden_template() {
        let tmp = tempfile::tempdir().unwrap();
        let preview_url = get_default_folder_preview().expect("default preview");
        let b64 = preview_url.split(',').nth(1).unwrap();
        let bytes = base64_decode(b64).expect("valid base64");
        let default_img = image::load_from_memory(&bytes)
            .expect("valid png")
            .to_rgba8();

        let center = default_img.get_pixel(128, 128);
        assert_eq!(center[3], 255, "Center pixel must be opaque");
        assert!(
            center[0] >= 245 && (200..=235).contains(&center[1]) && center[2] >= 80,
            "Default folder preview must be golden-amber, got {:?}",
            center
        );

        let presets = list_preset_colors();
        let default_preset = &presets[0];
        assert_eq!(default_preset.name, "Default (Windows)");
        let res = generate_color_icon_to_dir(
            tmp.path(),
            default_preset.hue,
            default_preset.saturation,
            default_preset.lightness,
        )
        .expect("default preset generation");
        let p_b64 = res.preview_data_url.split(',').nth(1).unwrap();
        let p_bytes = base64_decode(p_b64).expect("valid preset base64");
        let preset_img = image::load_from_memory(&p_bytes)
            .expect("valid preset png")
            .to_rgba8();
        let preset_center = preset_img.get_pixel(128, 128);
        assert!(
            preset_center[0] >= 245
                && (200..=235).contains(&preset_center[1])
                && preset_center[2] >= 80,
            "Default preset must generate clean golden folder, got {:?}",
            preset_center
        );
    }
}
