use crate::commands::color_icons::{encode_multi_res_ico, encode_png_data_url};
use crate::storage::library::sha256_hex;
use crate::storage::paths::AppPaths;
use image::imageops::FilterType;
use image::{ImageFormat, ImageReader, RgbaImage};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub const MAX_IMPORT_FILE_BYTES: u64 = 10 * 1024 * 1024;
pub const MAX_PREVIEW_FILE_BYTES: u64 = 32 * 1024 * 1024;
pub const MAX_IMPORT_DIMENSION: u32 = 8192;
const MAX_PREVIEW_DIMENSION: u32 = 512;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConvertedIconResult {
    pub icon_path: String,
    pub preview_data_url: String,
    pub preserved_original_ico: bool,
    pub variant_count: u32,
}

#[derive(Debug, Clone)]
pub struct PreparedIconPayload {
    pub ico_bytes: Vec<u8>,
    pub preview_data_url: String,
    pub preserved_original_ico: bool,
    pub variant_count: u32,
    pub max_dimension: u32,
    pub width: u32,
    pub height: u32,
    pub source_format: String,
    pub source_sha256: String,
}

#[derive(Debug, Clone)]
pub struct InspectedImportCandidate {
    pub detected_format: String,
    pub byte_size: u64,
    pub width: u32,
    pub height: u32,
    pub variant_count: u32,
    pub preserved_original_ico: bool,
    pub source_sha256: String,
    pub preview_data_url: String,
}

/// Fallback for ICOs whose embedded PNGs are not RGBA: decode every PNG
/// entry with the PNG decoder (which accepts RGB, palette, grayscale, etc.)
/// and return the largest one converted to RGBA. Returns `Err` when there is
/// no PNG entry or any PNG entry fails to decode, so genuinely corrupted
/// files are still rejected by the caller.
fn decode_png_entries_as_rgba(
    bytes: &[u8],
    entries: &[(u32, u32, std::ops::Range<usize>, bool)],
) -> Result<RgbaImage, String> {
    let mut largest: Option<RgbaImage> = None;
    for (idx, (_ew, _eh, range, is_png)) in entries.iter().enumerate() {
        if !is_png {
            continue;
        }
        let payload = &bytes[range.clone()];
        let (w, h) = ImageReader::with_format(Cursor::new(payload), ImageFormat::Png)
            .into_dimensions()
            .map_err(|e| format!("Corrupted PNG payload in ICO entry #{idx}: {e}"))?;
        if w == 0 || h == 0 || w > MAX_IMPORT_DIMENSION || h > MAX_IMPORT_DIMENSION {
            return Err(format!("Invalid ICO dimensions: {w}x{h}"));
        }
        let rgba = image::load_from_memory_with_format(payload, ImageFormat::Png)
            .map_err(|e| format!("Corrupted PNG payload in ICO entry #{idx}: {e}"))?
            .to_rgba8();
        let is_larger = largest.as_ref().is_none_or(|current| {
            (w as u64 * h as u64) > {
                let (cw, ch) = current.dimensions();
                cw as u64 * ch as u64
            }
        });
        if is_larger {
            largest = Some(rgba);
        }
    }
    largest.ok_or_else(|| "ICO contains no PNG entries to decode".to_string())
}

pub fn validate_ico_container(bytes: &[u8]) -> Result<(u32, u32, RgbaImage), String> {
    if bytes.len() < 22 {
        return Err("Corrupted or empty ICO file".to_string());
    }
    let reserved = u16::from_le_bytes([bytes[0], bytes[1]]);
    let icon_type = u16::from_le_bytes([bytes[2], bytes[3]]);
    let count = u16::from_le_bytes([bytes[4], bytes[5]]);
    if reserved != 0 || icon_type != 1 || count == 0 || count > 64 {
        return Err("Invalid ICO header or unsupported entry count".to_string());
    }

    let dir_end = 6usize
        .checked_add((count as usize) * 16)
        .ok_or_else(|| "ICO directory size overflow".to_string())?;
    if bytes.len() < dir_end {
        return Err("Truncated ICO directory table".to_string());
    }

    let mut max_dim = 0u32;
    // (declared width, declared height, payload range, is_png)
    let mut entries: Vec<(u32, u32, std::ops::Range<usize>, bool)> =
        Vec::with_capacity(count as usize);
    for idx in 0..(count as usize) {
        let entry = &bytes[6 + idx * 16..6 + (idx + 1) * 16];
        let ew = if entry[0] == 0 { 256 } else { entry[0] as u32 };
        let eh = if entry[1] == 0 { 256 } else { entry[1] as u32 };
        max_dim = max_dim.max(ew).max(eh);
        let size = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]) as usize;
        let offset = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]) as usize;
        let end = offset
            .checked_add(size)
            .ok_or_else(|| format!("ICO entry {idx} offset overflow"))?;
        if size < 16 || end > bytes.len() {
            return Err(format!("Corrupted or truncated ICO entry #{idx}"));
        }
        let payload = &bytes[offset..end];
        let is_png = payload.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        let dib_hdr_size = u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]);
        let is_bmp_dib = dib_hdr_size == 40 || dib_hdr_size == 108 || dib_hdr_size == 124;
        if !is_png && !is_bmp_dib {
            return Err(format!("Unsupported payload in ICO entry #{idx}"));
        }
        entries.push((ew, eh, offset..end, is_png));
    }

    let rgba = match image::load_from_memory_with_format(bytes, ImageFormat::Ico) {
        Ok(preview_img) => preview_img.to_rgba8(),
        Err(ico_err) => {
            // The `image` crate's ICO decoder rejects embedded PNGs that are
            // not already RGBA (RGB, palette, grayscale, ...), even though
            // they are valid ICO payloads. Decode the PNG entries directly
            // and convert to RGBA instead of rejecting the whole file.
            decode_png_entries_as_rgba(bytes, &entries)
                .map_err(|_| format!("Corrupted ICO image payload: {ico_err}"))?
        }
    };
    let (w, h) = rgba.dimensions();
    if w == 0 || h == 0 || w > MAX_IMPORT_DIMENSION || h > MAX_IMPORT_DIMENSION {
        return Err(format!("Invalid ICO dimensions: {w}x{h}"));
    }

    Ok((count as u32, max_dim.max(w).max(h), rgba))
}

fn supported_raster_format_label(fmt: ImageFormat) -> Option<&'static str> {
    match fmt {
        ImageFormat::Png => Some("png"),
        ImageFormat::Jpeg => Some("jpeg"),
        ImageFormat::WebP => Some("webp"),
        ImageFormat::Bmp => Some("bmp"),
        _ => None,
    }
}

pub fn read_validated_bytes_with_limit(
    image_path: &Path,
    max_bytes: u64,
) -> Result<Vec<u8>, String> {
    if !image_path.exists() || !image_path.is_file() {
        return Err(format!(
            "Icon or image file does not exist: {}",
            image_path.display()
        ));
    }

    let meta = fs::metadata(image_path)
        .map_err(|e| format!("Cannot inspect file {}: {e}", image_path.display()))?;
    if meta.len() == 0 {
        return Err("Selected file is empty".to_string());
    }
    if meta.len() > max_bytes {
        return Err(format!(
            "File size ({:.1} MiB) exceeds maximum allowed {} MiB",
            meta.len() as f64 / (1024.0 * 1024.0),
            max_bytes / (1024 * 1024)
        ));
    }

    fs::read(image_path).map_err(|e| format!("Failed to read file {}: {e}", image_path.display()))
}

pub fn read_validated_import_bytes(image_path: &Path) -> Result<Vec<u8>, String> {
    read_validated_bytes_with_limit(image_path, MAX_IMPORT_FILE_BYTES)
}

fn sniff_and_decode_image(raw_bytes: &[u8]) -> Result<(String, u32, u32, RgbaImage), String> {
    let reader = ImageReader::new(Cursor::new(raw_bytes))
        .with_guessed_format()
        .map_err(|e| format!("Unsupported image format: {e}"))?;
    let fmt = reader.format().ok_or_else(|| {
        "Unsupported or unrecognized file format (supported: ICO, PNG, JPG, JPEG, WebP, BMP)"
            .to_string()
    })?;
    let label = supported_raster_format_label(fmt).ok_or_else(|| {
        format!("Unsupported image format '{fmt:?}' (supported: ICO, PNG, JPG, JPEG, WebP, BMP)")
    })?;

    let (orig_w, orig_h) = reader
        .into_dimensions()
        .map_err(|e| format!("Invalid or corrupted {label} image: {e}"))?;
    if orig_w == 0 || orig_h == 0 || orig_w > MAX_IMPORT_DIMENSION || orig_h > MAX_IMPORT_DIMENSION
    {
        return Err(format!(
            "Image dimensions ({orig_w}x{orig_h}) exceed safe limits (1..{MAX_IMPORT_DIMENSION})"
        ));
    }

    let img = image::load_from_memory_with_format(raw_bytes, fmt)
        .map_err(|e| format!("Failed to decode {label} image: {e}"))?;
    Ok((label.to_string(), orig_w, orig_h, img.to_rgba8()))
}

pub fn inspect_import_candidate(path: &Path) -> Result<InspectedImportCandidate, String> {
    let raw_bytes = read_validated_import_bytes(path)?;
    let byte_size = raw_bytes.len() as u64;
    let source_sha256 = sha256_hex(&raw_bytes);

    if raw_bytes.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
        let (variant_count, _max_dim, preview_rgba) = validate_ico_container(&raw_bytes)?;
        let (w, h) = preview_rgba.dimensions();
        let preview_data_url = encode_png_data_url(&preview_rgba)?;
        return Ok(InspectedImportCandidate {
            detected_format: "ico".to_string(),
            byte_size,
            width: w,
            height: h,
            variant_count,
            preserved_original_ico: true,
            source_sha256,
            preview_data_url,
        });
    }

    let (label, orig_w, orig_h, rgba) = sniff_and_decode_image(&raw_bytes)?;
    let thumb = if orig_w > 128 || orig_h > 128 {
        image::imageops::resize(&rgba, 96, 96, FilterType::Triangle)
    } else {
        rgba
    };
    let preview_data_url = encode_png_data_url(&thumb)?;
    Ok(InspectedImportCandidate {
        detected_format: label,
        byte_size,
        width: orig_w,
        height: orig_h,
        variant_count: 4,
        preserved_original_ico: false,
        source_sha256,
        preview_data_url,
    })
}

pub fn prepare_icon_payload_from_bytes(raw_bytes: &[u8]) -> Result<PreparedIconPayload, String> {
    if raw_bytes.is_empty() {
        return Err("Selected file is empty".to_string());
    }
    if (raw_bytes.len() as u64) > MAX_IMPORT_FILE_BYTES {
        return Err(format!(
            "File size exceeds maximum allowed {} MiB",
            MAX_IMPORT_FILE_BYTES / (1024 * 1024)
        ));
    }

    let source_sha256 = sha256_hex(raw_bytes);
    if raw_bytes.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
        let (variant_count, max_dimension, preview_rgba) = validate_ico_container(raw_bytes)?;
        let (w, h) = preview_rgba.dimensions();
        let preview_data_url = encode_png_data_url(&preview_rgba)?;
        return Ok(PreparedIconPayload {
            ico_bytes: raw_bytes.to_vec(),
            preview_data_url,
            preserved_original_ico: true,
            variant_count,
            max_dimension,
            width: w,
            height: h,
            source_format: "ico".to_string(),
            source_sha256,
        });
    }

    let (label, orig_w, orig_h, rgba) = sniff_and_decode_image(raw_bytes)?;
    let target_size = 256u32;
    let (scaled_w, scaled_h) = if orig_w == orig_h {
        (target_size, target_size)
    } else if orig_w > orig_h {
        let h = ((orig_h as f32 / orig_w as f32) * target_size as f32).round() as u32;
        (target_size, h.max(1))
    } else {
        let w = ((orig_w as f32 / orig_h as f32) * target_size as f32).round() as u32;
        (w.max(1), target_size)
    };

    let resized = image::imageops::resize(&rgba, scaled_w, scaled_h, FilterType::Lanczos3);
    let mut canvas = RgbaImage::new(target_size, target_size);
    let offset_x = (target_size - scaled_w) / 2;
    let offset_y = (target_size - scaled_h) / 2;
    image::imageops::overlay(&mut canvas, &resized, offset_x as i64, offset_y as i64);

    let ico_bytes = encode_multi_res_ico(&canvas)
        .map_err(|e| format!("Failed to encode converted icon: {e}"))?;
    let preview_data_url = encode_png_data_url(&canvas)?;

    Ok(PreparedIconPayload {
        ico_bytes,
        preview_data_url,
        preserved_original_ico: false,
        variant_count: 4,
        max_dimension: 256,
        width: orig_w,
        height: orig_h,
        source_format: label,
        source_sha256,
    })
}

fn sanitize_file_stem(path: &Path) -> String {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("custom_icon");
    let safe: String = stem
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    if safe.is_empty() {
        "custom_icon".to_string()
    } else {
        safe.chars().take(48).collect()
    }
}

pub fn convert_or_import_icon_to_dir(
    image_path: &Path,
    custom_dir: &Path,
) -> Result<ConvertedIconResult, String> {
    let raw_bytes = read_validated_import_bytes(image_path)?;
    let prepared = prepare_icon_payload_from_bytes(&raw_bytes)?;

    fs::create_dir_all(custom_dir)
        .map_err(|e| format!("Failed to prepare custom icons storage: {e}"))?;

    let safe_stem = sanitize_file_stem(image_path);
    let unique = &Uuid::new_v4().simple().to_string()[..10];
    let out_path = custom_dir.join(format!("{safe_stem}_{unique}.ico"));

    fs::write(&out_path, &prepared.ico_bytes)
        .map_err(|e| format!("Failed to write icon into managed storage: {e}"))?;

    Ok(ConvertedIconResult {
        icon_path: out_path.to_string_lossy().into_owned(),
        preview_data_url: prepared.preview_data_url,
        preserved_original_ico: prepared.preserved_original_ico,
        variant_count: prepared.variant_count,
    })
}

#[tauri::command(async)]
pub async fn convert_image_to_icon(image_path: String) -> Result<ConvertedIconResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let custom_dir = get_custom_icons_dir()?;
        convert_or_import_icon_to_dir(Path::new(&image_path), &custom_dir)
    })
    .await
    .map_err(|e| format!("Icon import task failed: {e}"))?
}

pub fn decode_image_bytes_sniffed(raw_bytes: &[u8]) -> Result<RgbaImage, String> {
    if raw_bytes.is_empty() {
        return Err("Selected file is empty".to_string());
    }
    if raw_bytes.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
        let (_count, _max_dim, rgba) = validate_ico_container(raw_bytes)?;
        return Ok(rgba);
    }
    let (_label, _orig_w, _orig_h, rgba) = sniff_and_decode_image(raw_bytes)?;
    Ok(rgba)
}

pub fn decode_image_path_sniffed(image_path: &Path, max_bytes: u64) -> Result<RgbaImage, String> {
    let raw_bytes = read_validated_bytes_with_limit(image_path, max_bytes)?;
    decode_image_bytes_sniffed(&raw_bytes)
}

pub fn encode_rgba_preview_data_url(rgba: &RgbaImage) -> Result<String, String> {
    let (w, h) = rgba.dimensions();
    if w <= MAX_PREVIEW_DIMENSION && h <= MAX_PREVIEW_DIMENSION {
        return encode_png_data_url(rgba);
    }
    let (scaled_w, scaled_h) = if w >= h {
        let nh = ((h as f64 / w as f64) * MAX_PREVIEW_DIMENSION as f64).round() as u32;
        (MAX_PREVIEW_DIMENSION, nh.max(1))
    } else {
        let nw = ((w as f64 / h as f64) * MAX_PREVIEW_DIMENSION as f64).round() as u32;
        (nw.max(1), MAX_PREVIEW_DIMENSION)
    };
    let scaled = image::imageops::resize(rgba, scaled_w, scaled_h, FilterType::Triangle);
    encode_png_data_url(&scaled)
}

pub fn get_icon_preview_data_url_sync(icon_path: &str) -> Result<String, String> {
    let rgba = decode_image_path_sniffed(Path::new(icon_path), MAX_PREVIEW_FILE_BYTES)?;
    encode_rgba_preview_data_url(&rgba)
}

#[tauri::command(async)]
pub async fn get_icon_preview_data_url(icon_path: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || get_icon_preview_data_url_sync(&icon_path))
        .await
        .map_err(|e| format!("Icon preview task failed: {e}"))?
}

pub fn get_custom_icons_dir() -> Result<PathBuf, String> {
    let paths = AppPaths::default_local()?;
    fs::create_dir_all(paths.custom_icons_dir())
        .map_err(|e| format!("Failed to create custom icons directory: {e}"))?;
    Ok(paths.custom_icons_dir())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageEncoder, Rgba, RgbaImage};
    use std::fs;
    use std::path::Path;

    #[test]
    fn test_convert_png_to_valid_ico() {
        let tmp = tempfile::tempdir().unwrap();
        let src_dir = tmp.path().join("src");
        let dst_dir = tmp.path().join("custom_icons");
        fs::create_dir_all(&src_dir).unwrap();

        let png_path = src_dir.join("input.png");
        let mut sample_img = RgbaImage::new(100, 100);
        for pixel in sample_img.pixels_mut() {
            *pixel = Rgba([255, 100, 50, 255]);
        }
        sample_img.save(&png_path).unwrap();

        let res = convert_or_import_icon_to_dir(&png_path, &dst_dir).unwrap();
        let ico_path = Path::new(&res.icon_path);

        assert!(!res.preserved_original_ico);
        assert!(ico_path.exists(), "Converted icon should exist");
        assert!(res.preview_data_url.starts_with("data:image/png;base64,"));
        let bytes = fs::read(ico_path).unwrap();
        assert!(bytes.len() > 100, "ICO file should contain icon data");
        assert_eq!(
            &bytes[0..4],
            &[0x00, 0x00, 0x01, 0x00],
            "Should have valid ICO header"
        );
    }

    #[test]
    fn test_preserve_multires_ico_verbatim_and_reject_corrupted_ico() {
        let tmp = tempfile::tempdir().unwrap();
        let src_dir = tmp.path().join("src");
        let dst_dir = tmp.path().join("custom_icons");
        fs::create_dir_all(&src_dir).unwrap();

        let mut png16 = Vec::new();
        let img16 = RgbaImage::from_pixel(16, 16, Rgba([20, 200, 80, 255]));
        image::codecs::png::PngEncoder::new(&mut png16)
            .write_image(img16.as_raw(), 16, 16, image::ExtendedColorType::Rgba8)
            .unwrap();

        let mut png32 = Vec::new();
        let img32 = RgbaImage::from_pixel(32, 32, Rgba([20, 200, 80, 255]));
        image::codecs::png::PngEncoder::new(&mut png32)
            .write_image(img32.as_raw(), 32, 32, image::ExtendedColorType::Rgba8)
            .unwrap();

        let mut ico_bytes = Vec::new();
        ico_bytes.extend_from_slice(&0u16.to_le_bytes());
        ico_bytes.extend_from_slice(&1u16.to_le_bytes());
        ico_bytes.extend_from_slice(&2u16.to_le_bytes());
        let off1 = (6 + 32) as u32;
        let off2 = off1 + png16.len() as u32;
        for (sz, data_len, off) in [
            (16u8, png16.len() as u32, off1),
            (32u8, png32.len() as u32, off2),
        ] {
            ico_bytes.push(sz);
            ico_bytes.push(sz);
            ico_bytes.push(0);
            ico_bytes.push(0);
            ico_bytes.extend_from_slice(&1u16.to_le_bytes());
            ico_bytes.extend_from_slice(&32u16.to_le_bytes());
            ico_bytes.extend_from_slice(&data_len.to_le_bytes());
            ico_bytes.extend_from_slice(&off.to_le_bytes());
        }
        ico_bytes.extend_from_slice(&png16);
        ico_bytes.extend_from_slice(&png32);

        let src_ico = src_dir.join("multi_orig.ico");
        fs::write(&src_ico, &ico_bytes).unwrap();

        let imported = convert_or_import_icon_to_dir(&src_ico, &dst_dir)
            .expect("valid multi-res ICO should import cleanly");
        assert!(imported.preserved_original_ico);
        assert_eq!(imported.variant_count, 2);
        assert!(
            imported
                .preview_data_url
                .starts_with("data:image/png;base64,")
        );
        assert_eq!(fs::read(&imported.icon_path).unwrap(), ico_bytes);

        // Corrupted/truncated ICO must fail clearly
        let corrupt = src_dir.join("corrupt.ico");
        fs::write(&corrupt, b"\x00\x00\x01\x00\x02\x00\x10\x10\x00\x00").unwrap();
        assert!(convert_or_import_icon_to_dir(&corrupt, &dst_dir).is_err());

        // Corrupted non-ICO image masquerading with .png extension
        let fake_png = src_dir.join("fake.png");
        fs::write(&fake_png, b"not an image").unwrap();
        assert!(convert_or_import_icon_to_dir(&fake_png, &dst_dir).is_err());

        // Empty file rejected cleanly
        let empty = src_dir.join("empty.ico");
        fs::write(&empty, b"").unwrap();
        assert!(convert_or_import_icon_to_dir(&empty, &dst_dir).is_err());
    }

    #[test]
    fn test_import_ico_with_non_rgba_png_entries() {
        // Regression test for issue #6: an otherwise valid ICO whose embedded
        // PNGs are RGB (no alpha channel) must import instead of failing with
        // "The PNG is not in RGBA format!".
        let tmp = tempfile::tempdir().unwrap();
        let src_dir = tmp.path().join("src");
        let dst_dir = tmp.path().join("custom_icons");
        fs::create_dir_all(&src_dir).unwrap();

        let encode_png = |width: u32, height: u32, color: image::ExtendedColorType| {
            let channels = match color {
                image::ExtendedColorType::Rgb8 => 3usize,
                image::ExtendedColorType::L8 => 1usize,
                _ => panic!("unsupported test color type"),
            };
            let raw = vec![0xA0u8; (width * height) as usize * channels];
            let mut png = Vec::new();
            image::codecs::png::PngEncoder::new(&mut png)
                .write_image(&raw, width, height, color)
                .unwrap();
            png
        };
        let png_rgb32 = encode_png(32, 32, image::ExtendedColorType::Rgb8);
        let png_gray16 = encode_png(16, 16, image::ExtendedColorType::L8);

        let mut ico_bytes = Vec::new();
        ico_bytes.extend_from_slice(&0u16.to_le_bytes());
        ico_bytes.extend_from_slice(&1u16.to_le_bytes());
        ico_bytes.extend_from_slice(&2u16.to_le_bytes());
        let off1 = (6 + 32) as u32;
        let off2 = off1 + png_rgb32.len() as u32;
        for (sz, bit_count, data_len, off) in [
            (32u8, 24u16, png_rgb32.len() as u32, off1),
            (16u8, 8u16, png_gray16.len() as u32, off2),
        ] {
            ico_bytes.push(sz);
            ico_bytes.push(sz);
            ico_bytes.push(0);
            ico_bytes.push(0);
            ico_bytes.extend_from_slice(&1u16.to_le_bytes());
            ico_bytes.extend_from_slice(&bit_count.to_le_bytes());
            ico_bytes.extend_from_slice(&data_len.to_le_bytes());
            ico_bytes.extend_from_slice(&off.to_le_bytes());
        }
        ico_bytes.extend_from_slice(&png_rgb32);
        ico_bytes.extend_from_slice(&png_gray16);

        // Validation converts the largest entry to RGBA for the preview.
        let (variant_count, max_dim, rgba) =
            validate_ico_container(&ico_bytes).expect("non-RGBA PNG ICO should validate");
        assert_eq!(variant_count, 2);
        assert_eq!(max_dim, 32);
        assert_eq!(rgba.dimensions(), (32, 32));
        assert_eq!(rgba.get_pixel(0, 0).0, [0xA0, 0xA0, 0xA0, 255]);

        // And the full import path accepts it, preserving the original ICO.
        let src_ico = src_dir.join("nintendo_ds.ico");
        fs::write(&src_ico, &ico_bytes).unwrap();
        let imported = convert_or_import_icon_to_dir(&src_ico, &dst_dir)
            .expect("non-RGBA PNG ICO should import cleanly");
        assert!(imported.preserved_original_ico);
        assert_eq!(imported.variant_count, 2);
        assert_eq!(fs::read(&imported.icon_path).unwrap(), ico_bytes);
    }

    #[test]
    fn test_preview_data_url_sniffs_mismatched_extension_and_scales_large_images() {
        let tmp = tempfile::tempdir().unwrap();

        // PNG bytes saved with .jpg extension (common for downloaded web images)
        let mut png_bytes = Vec::new();
        let small = RgbaImage::from_pixel(48, 32, Rgba([10, 140, 220, 255]));
        image::codecs::png::PngEncoder::new(&mut png_bytes)
            .write_image(small.as_raw(), 48, 32, image::ExtendedColorType::Rgba8)
            .unwrap();
        let mismatched = tmp.path().join("downloaded.jpg");
        fs::write(&mismatched, &png_bytes).unwrap();

        let preview_url = get_icon_preview_data_url_sync(mismatched.to_str().unwrap())
            .expect("content-sniffed preview should decode PNG bytes saved as .jpg");
        assert!(preview_url.starts_with("data:image/png;base64,"));

        // Large 1200x600 image should scale down to max 512px while preserving 2:1 aspect ratio
        let large = RgbaImage::from_pixel(1200, 600, Rgba([200, 80, 40, 255]));
        let large_path = tmp.path().join("large_photo.png");
        large.save(&large_path).unwrap();

        let large_url = get_icon_preview_data_url_sync(large_path.to_str().unwrap())
            .expect("large image preview should succeed");
        let b64 = large_url.split(',').nth(1).unwrap();
        let decoded =
            image::load_from_memory(&crate::commands::color_icons::base64_decode(b64).unwrap())
                .unwrap();
        assert_eq!(decoded.width(), 512);
        assert_eq!(decoded.height(), 256);
    }
}
