use crate::commands::color_icons::{encode_multi_res_ico, encode_png_data_url};
use crate::storage::library::sha256_hex;
use crate::storage::paths::AppPaths;
use image::codecs::ico::IcoDecoder;
use image::codecs::png::{PngDecoder, PngEncoder};
use image::imageops::FilterType;
use image::{
    ColorType, DynamicImage, ImageDecoder, ImageEncoder, ImageFormat, ImageReader, Limits,
    RgbaImage,
};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::fs;
use std::io::{self, Cursor, Read};
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub const MAX_IMPORT_FILE_BYTES: u64 = 10 * 1024 * 1024;
pub const MAX_PREVIEW_FILE_BYTES: u64 = 32 * 1024 * 1024;
pub const MAX_IMPORT_DIMENSION: u32 = 8192;
const MAX_PREVIEW_DIMENSION: u32 = 512;
const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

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

struct IcoFrame<'a> {
    directory: &'a [u8],
    payload: &'a [u8],
    offset: usize,
}

impl IcoFrame<'_> {
    fn dimensions(&self) -> (u32, u32) {
        let side = |n| if n == 0 { 256 } else { u32::from(n) };
        (side(self.directory[0]), side(self.directory[1]))
    }

    fn is_png(&self) -> bool {
        self.payload.starts_with(PNG_SIGNATURE)
    }

    fn has_compatible_non_rgba_png(&self) -> bool {
        // PNG IHDR: depth <= 8, grayscale/RGB/indexed/grayscale+alpha.
        // These bytes only select the compatibility path. The bounded PNG
        // decoder checks dimensions and decodes the color and alpha samples.
        self.is_png()
            && self.payload.get(8..16) == Some(b"\0\0\0\rIHDR")
            && self.payload.get(24..26).is_some_and(|header| {
                matches!(header[0], 1 | 2 | 4 | 8) && matches!(header[1], 0 | 2 | 3 | 4)
            })
    }
}

fn parse_ico_directory(bytes: &[u8]) -> Result<Vec<IcoFrame<'_>>, String> {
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

    let mut frames = Vec::with_capacity(count as usize);
    for idx in 0..(count as usize) {
        let entry = &bytes[6 + idx * 16..6 + (idx + 1) * 16];
        let size = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]) as usize;
        let offset = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]) as usize;
        let end = offset
            .checked_add(size)
            .ok_or_else(|| format!("ICO entry {idx} offset overflow"))?;
        if size < 16 || end > bytes.len() {
            return Err(format!("Corrupted or truncated ICO entry #{idx}"));
        }
        let payload = &bytes[offset..end];
        let is_png = payload.starts_with(PNG_SIGNATURE);
        let dib_hdr_size = u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]);
        let is_bmp_dib = dib_hdr_size == 40 || dib_hdr_size == 108 || dib_hdr_size == 124;
        if !is_png && !is_bmp_dib {
            return Err(format!("Unsupported payload in ICO entry #{idx}"));
        }
        frames.push(IcoFrame {
            directory: entry,
            payload,
            offset,
        });
    }
    Ok(frames)
}

pub fn validate_ico_container(bytes: &[u8]) -> Result<(u32, u32, RgbaImage), String> {
    let frames = parse_ico_directory(bytes)?;
    let max_dim = frames
        .iter()
        .map(IcoFrame::dimensions)
        .map(|(w, h)| w.max(h))
        .max()
        .unwrap_or(0);

    let preview_img = image::load_from_memory_with_format(bytes, ImageFormat::Ico)
        .map_err(|e| format!("Corrupted ICO image payload: {e}"))?;
    let rgba = preview_img.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w == 0 || h == 0 || w > MAX_IMPORT_DIMENSION || h > MAX_IMPORT_DIMENSION {
        return Err(format!("Invalid ICO dimensions: {w}x{h}"));
    }

    Ok((frames.len() as u32, max_dim.max(w).max(h), rgba))
}

fn prepare_compatible_ico_frame<'a>(frame: &IcoFrame<'a>) -> Result<Cow<'a, [u8]>, String> {
    let (w, h) = frame.dimensions();
    if frame.is_png() {
        // Decode just this frame, never bytes beyond its declared payload.
        let mut limits = Limits::default();
        limits.max_image_width = Some(w);
        limits.max_image_height = Some(h);
        limits.max_alloc = Some(MAX_IMPORT_FILE_BYTES);
        let decoder = PngDecoder::with_limits(Cursor::new(frame.payload), limits)
            .map_err(|e| e.to_string())?;
        if decoder.dimensions() != (w, h) {
            return Err("PNG dimensions do not match the ICO directory".into());
        }
        let normalize = frame.has_compatible_non_rgba_png();
        if normalize && decoder.is_apng().map_err(|e| e.to_string())? {
            return Err("Animated PNG frames cannot be normalized as ICO images".into());
        }
        if !normalize && decoder.color_type() != ColorType::Rgba8 {
            return Err("The PNG is not in RGBA format".into());
        }
        let image = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
        if !normalize {
            return Ok(Cow::Borrowed(frame.payload));
        }
        let rgba = image.into_rgba8();
        let mut png = Vec::new();
        PngEncoder::new(&mut png)
            .write_image(rgba.as_raw(), w, h, ColorType::Rgba8.into())
            .map_err(|e| e.to_string())?;
        return Ok(Cow::Owned(png));
    }

    // Unaffected DIB frames retain their original bytes, including the AND
    // mask. Verify each with the ordinary ICO decoder in a bounded container.
    let mut single = Vec::with_capacity(22 + frame.payload.len());
    single.extend_from_slice(&[0, 0, 1, 0, 1, 0]);
    single.extend_from_slice(frame.directory);
    single[18..22].copy_from_slice(&22u32.to_le_bytes());
    single.extend_from_slice(frame.payload);
    let decoder = IcoDecoder::new(Cursor::new(single)).map_err(|e| e.to_string())?;
    if decoder.dimensions() != (w, h) {
        return Err("Bitmap dimensions do not match the ICO directory".into());
    }
    DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    Ok(Cow::Borrowed(frame.payload))
}

/// Opt-in normalization for explicitly imported local files, not strict
/// consumers such as packs, gallery downloads or legacy-referenced assets.
fn normalize_local_ico_pngs(bytes: &[u8]) -> Result<Option<Vec<u8>>, String> {
    if bytes.len() as u64 > MAX_IMPORT_FILE_BYTES {
        return Err("ICO exceeds the local import size limit".into());
    }
    let frames = parse_ico_directory(bytes)?;
    if !frames.iter().any(IcoFrame::has_compatible_non_rgba_png) {
        return Ok(None);
    }
    let dir_end = 6 + frames.len() * 16;
    let mut output = bytes[..dir_end].to_vec();
    for (idx, frame) in frames.iter().enumerate() {
        // Keep the existing directory-field bounds even for frames we will
        // replace, and never rewrite one that points into the directory.
        let planes = u16::from_le_bytes([frame.directory[4], frame.directory[5]]);
        let depth = u16::from_le_bytes([frame.directory[6], frame.directory[7]]);
        if frame.offset < dir_end || planes > 256 || depth > 256 {
            return Err(format!("Invalid ICO directory for entry #{idx}"));
        }
        let data = prepare_compatible_ico_frame(frame)
            .map_err(|e| format!("Invalid ICO image entry #{idx}: {e}"))?;
        let offset = output.len();
        if offset as u64 + data.len() as u64 > MAX_IMPORT_FILE_BYTES {
            return Err("Normalized ICO exceeds the local import size limit".into());
        }
        let entry = &mut output[6 + idx * 16..6 + (idx + 1) * 16];
        if matches!(&data, Cow::Owned(_)) {
            entry[2..8].copy_from_slice(&[0, 0, 1, 0, 32, 0]);
        }
        entry[8..12].copy_from_slice(&(data.len() as u32).to_le_bytes());
        entry[12..16].copy_from_slice(&(offset as u32).to_le_bytes());
        output.extend_from_slice(&data);
    }
    Ok(Some(output))
}

#[derive(Clone, Copy)]
enum IcoImportPolicy {
    Strict,
    NormalizeLocalPngs,
}

struct PreparedIco {
    // None means the source bytes will be kept exactly as supplied.
    replacement: Option<Vec<u8>>,
    variant_count: u32,
    max_dimension: u32,
    preview: RgbaImage,
}

fn prepare_ico(bytes: &[u8], policy: IcoImportPolicy) -> Result<PreparedIco, String> {
    let replacement = match policy {
        IcoImportPolicy::Strict => None,
        IcoImportPolicy::NormalizeLocalPngs => normalize_local_ico_pngs(bytes)?,
    };
    let (variant_count, max_dimension, preview) =
        validate_ico_container(replacement.as_deref().unwrap_or(bytes))?;
    Ok(PreparedIco {
        replacement,
        variant_count,
        max_dimension,
        preview,
    })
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

    let file = fs::File::open(image_path)
        .map_err(|e| format!("Failed to open file {}: {e}", image_path.display()))?;
    let opened = file
        .metadata()
        .map_err(|e| format!("Cannot inspect opened file {}: {e}", image_path.display()))?;
    if !opened.is_file() {
        return Err("Choose a regular icon or image file.".into());
    }
    read_icon_stream(file, max_bytes)
        .map_err(|e| format!("Failed to read file {}: {e}", image_path.display()))
}

// Metadata is a fast rejection, not a read bound. A file can grow while
// an open handle is being read. Read exactly one excess byte to distinguish
// oversize input from an exact-limit icon without allocating the full file.
fn read_icon_stream(reader: impl Read, max_bytes: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader
        .take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)?;
    if bytes.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Selected file is empty",
        ));
    }
    if bytes.len() as u64 > max_bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("File exceeds the {max_bytes}-byte limit"),
        ));
    }
    Ok(bytes)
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
    inspect_import_candidate_with_policy(path, IcoImportPolicy::Strict)
}

pub(crate) fn inspect_local_import_candidate(
    path: &Path,
) -> Result<InspectedImportCandidate, String> {
    inspect_import_candidate_with_policy(path, IcoImportPolicy::NormalizeLocalPngs)
}

fn inspect_import_candidate_with_policy(
    path: &Path,
    ico_policy: IcoImportPolicy,
) -> Result<InspectedImportCandidate, String> {
    let raw_bytes = read_validated_import_bytes(path)?;
    let byte_size = raw_bytes.len() as u64;
    let source_sha256 = sha256_hex(&raw_bytes);

    if raw_bytes.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
        let ico = prepare_ico(&raw_bytes, ico_policy)?;
        let (w, h) = ico.preview.dimensions();
        let preview_data_url = encode_png_data_url(&ico.preview)?;
        return Ok(InspectedImportCandidate {
            detected_format: "ico".to_string(),
            byte_size,
            width: w,
            height: h,
            variant_count: ico.variant_count,
            preserved_original_ico: ico.replacement.is_none(),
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
    prepare_icon_payload(raw_bytes, IcoImportPolicy::Strict)
}

pub(crate) fn prepare_local_icon_payload_from_bytes(
    raw_bytes: &[u8],
) -> Result<PreparedIconPayload, String> {
    prepare_icon_payload(raw_bytes, IcoImportPolicy::NormalizeLocalPngs)
}

fn prepare_icon_payload(
    raw_bytes: &[u8],
    ico_policy: IcoImportPolicy,
) -> Result<PreparedIconPayload, String> {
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
        let ico = prepare_ico(raw_bytes, ico_policy)?;
        let (w, h) = ico.preview.dimensions();
        let preview_data_url = encode_png_data_url(&ico.preview)?;
        return Ok(PreparedIconPayload {
            preserved_original_ico: ico.replacement.is_none(),
            ico_bytes: ico.replacement.unwrap_or_else(|| raw_bytes.to_vec()),
            preview_data_url,
            variant_count: ico.variant_count,
            max_dimension: ico.max_dimension,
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
    let prepared = prepare_local_icon_payload_from_bytes(&raw_bytes)?;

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

#[cfg(feature = "tauri-shell")]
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

#[cfg(feature = "tauri-shell")]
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

    fn fixture_png(side: u8, color: image::ExtendedColorType, pixel: &[u8]) -> Vec<u8> {
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(
                &pixel.repeat(usize::from(side).pow(2)),
                u32::from(side),
                u32::from(side),
                color,
            )
            .unwrap();
        png
    }

    fn fixture_ico(frames: &[(u8, u16, &[u8])]) -> Vec<u8> {
        let mut ico = vec![0, 0, 1, 0];
        ico.extend_from_slice(&(frames.len() as u16).to_le_bytes());
        let mut offset = (6 + frames.len() * 16) as u32;
        for &(side, depth, payload) in frames {
            ico.extend_from_slice(&[side, side, 0, 0, 1, 0]);
            ico.extend_from_slice(&depth.to_le_bytes());
            ico.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            ico.extend_from_slice(&offset.to_le_bytes());
            offset += payload.len() as u32;
        }
        for &(_, _, payload) in frames {
            ico.extend_from_slice(payload);
        }
        ico
    }

    #[test]
    fn icon_stream_rejects_extra_bytes_without_reading_the_rest() {
        let mut exact = Cursor::new(b"abcd");
        assert_eq!(read_icon_stream(&mut exact, 4).unwrap(), b"abcd");
        assert_eq!(exact.position(), 4);

        let mut larger = Cursor::new(b"abcdefghijk");
        assert_eq!(
            read_icon_stream(&mut larger, 4).unwrap_err().kind(),
            io::ErrorKind::InvalidData,
        );
        assert_eq!(larger.position(), 5);
    }

    #[test]
    fn imports_an_rgb_png_inside_a_multiframe_ico() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("rgb-compat.ico");
        let rgba_png = fixture_png(16, image::ExtendedColorType::Rgba8, &[17, 50, 90, 128]);
        let rgb_png = fixture_png(32, image::ExtendedColorType::Rgb8, &[201, 102, 43]);
        // Include a classic 8 x 8 DIB/AND mask alongside the PNGs.
        let mut dib = vec![0; 40];
        dib[..4].copy_from_slice(&40u32.to_le_bytes());
        dib[4..8].copy_from_slice(&8i32.to_le_bytes());
        dib[8..12].copy_from_slice(&16i32.to_le_bytes());
        dib[12..16].copy_from_slice(&[1, 0, 32, 0]);
        dib.extend_from_slice(&[153, 119, 45, 255].repeat(64));
        dib.extend_from_slice(&[0; 32]);
        let raw = fixture_ico(&[(8, 32, &dib), (32, 32, &rgb_png), (16, 32, &rgba_png)]);
        assert!(
            validate_ico_container(&raw)
                .unwrap_err()
                .contains("The PNG is not in RGBA format!")
        );
        fs::write(&source, &raw).unwrap();

        let imported = convert_or_import_icon_to_dir(&source, &tmp.path().join("library"))
            .expect("a local ICO with an ordinary RGB PNG should import");
        assert!(!imported.preserved_original_ico);
        assert_eq!(imported.variant_count, 3);
        assert_eq!(fs::read(&source).unwrap(), raw);
        let saved = fs::read(&imported.icon_path).unwrap();
        assert_ne!(saved, raw);
        let (n, size, preview) = validate_ico_container(&saved).unwrap();
        assert_eq!((n, size, preview.dimensions()), (3, 32, (32, 32)));
        assert_eq!(*preview.get_pixel(3, 9), Rgba([201, 102, 43, 255]));
        let frames = parse_ico_directory(&saved).unwrap();
        assert_eq!(frames[0].dimensions(), (8, 8));
        assert_eq!(frames[0].payload, dib);
        assert_eq!(frames[1].dimensions(), (32, 32));
        assert_eq!(frames[1].payload[24..26], [8, 6]); // RGBA PNG
        assert_eq!(frames[2].dimensions(), (16, 16));
        assert_eq!(frames[2].payload, rgba_png);
    }

    #[test]
    fn normalizes_nonpreferred_frames_and_preserves_grayscale_and_palette_alpha() {
        // Standard 16 x 16 indexed PNG: alternating palette entries (11,40,79)
        // and (241,177,67) with tRNS alpha values 0 and 128.
        let indexed = crate::commands::color_icons::base64_decode(concat!(
            "iVBORw0KGgoAAAANSUhEUgAAABAAAAAQAQMAAAAlPW0iAAAABlBMVEULKE/xsUNba/OW",
            "AAAAAnRSTlMAgJsrThgAAAAOSURBVHicYwgNZSAFAQD/MAqhH46CowAAAABJRU5ErkJggg=="
        ))
        .unwrap();
        let grayscale = fixture_png(24, image::ExtendedColorType::L8, &[73]);
        let grayscale_alpha = fixture_png(28, image::ExtendedColorType::La8, &[86, 113]);
        let rgba_png = fixture_png(32, image::ExtendedColorType::Rgba8, &[30, 50, 70, 90]);
        let raw = fixture_ico(&[
            (16, 1, &indexed),
            (24, 8, &grayscale),
            (28, 16, &grayscale_alpha),
            (32, 32, &rgba_png),
        ]);
        // The old strict decoder only renders its preferred frame, which is
        // already RGBA. Explicit local import still normalizes all variants.
        let (_, _, strict_preview) = validate_ico_container(&raw).unwrap();
        let imported = prepare_local_icon_payload_from_bytes(&raw).unwrap();
        assert!(!imported.preserved_original_ico);
        assert_eq!(imported.variant_count, 4);
        let frames = parse_ico_directory(&imported.ico_bytes).unwrap();
        let decode = |idx: usize| {
            let f = &frames[idx];
            assert_eq!(f.payload[24..26], [8, 6]);
            image::load_from_memory_with_format(f.payload, ImageFormat::Png)
                .unwrap()
                .into_rgba8()
        };
        let palette = decode(0);
        assert_eq!(*palette.get_pixel(0, 0), Rgba([11, 40, 79, 0]));
        assert_eq!(*palette.get_pixel(1, 0), Rgba([241, 177, 67, 128]));
        assert_eq!(*decode(1).get_pixel(0, 0), Rgba([73, 73, 73, 255]));
        assert_eq!(*decode(2).get_pixel(0, 0), Rgba([86, 86, 86, 113]));
        assert_eq!(frames[3].payload, rgba_png);
        assert_eq!(
            decode_image_bytes_sniffed(&imported.ico_bytes).unwrap(),
            strict_preview
        );
    }

    #[test]
    fn does_not_silently_quantize_sixteen_bit_png_channels() {
        let rgb_16 = fixture_png(
            16,
            image::ExtendedColorType::Rgb16,
            &[38, 23, 72, 90, 43, 30],
        );
        let raw = fixture_ico(&[(16, 32, &rgb_16)]);
        assert!(prepare_local_icon_payload_from_bytes(&raw).is_err());
    }

    #[test]
    fn local_ico_preview_library_dedup_and_cli_apply_use_same_canonical_bytes() {
        use crate::cli::{CliAction, execute_cli_with_store};
        use crate::commands::icon_import::preview_import_candidates_with_store;
        use crate::commands::undo::PORTABLE_ICON_FILENAME;
        use crate::native_bridge::NativeBridge;
        use crate::storage::db::StorageStore;

        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::with_roots(tmp.path().join("db"), tmp.path().join("legacy"));
        let store = StorageStore::open(paths.clone()).unwrap();
        let bridge = NativeBridge::open_with_paths(paths).unwrap();
        let source = tmp.path().join("source.ico");
        let rgb_png = fixture_png(32, image::ExtendedColorType::Rgb8, &[201, 102, 43]);
        let raw = fixture_ico(&[(32, 24, &rgb_png)]);
        fs::write(&source, &raw).unwrap();
        let sources = [source.to_str().unwrap().to_owned()];

        assert!(inspect_import_candidate(&source).is_err());
        assert!(prepare_icon_payload_from_bytes(&raw).is_err());
        let (before, warnings) =
            preview_import_candidates_with_store(&store, &sources, false, false).unwrap();
        assert!(warnings.is_empty());
        let preview = &before[0];
        assert!(preview.valid && !preview.is_duplicate && !preview.preserved_original_ico);
        assert_eq!(preview.detected_format, "ico");
        assert_eq!(preview.variant_count, Some(1));

        let saved = bridge.import_file(&source).unwrap();
        let canonical = fs::read(&saved.file_path).unwrap();
        assert_ne!(canonical, raw);
        assert_eq!(saved.sha256, sha256_hex(&canonical));
        assert_eq!(saved.source_type, "imported_ico");
        assert_eq!(saved.source_format, "ico");
        assert_eq!(saved.preview_data_url, preview.preview_data_url);
        assert!(!saved.preserved_original_ico);
        assert_eq!(
            store
                .find_icon_by_source_sha256(&sha256_hex(&raw))
                .unwrap()
                .unwrap()
                .id,
            saved.id
        );
        let (after, _) =
            preview_import_candidates_with_store(&store, &sources, false, false).unwrap();
        assert!(after[0].is_duplicate);

        let cli_target = tmp.path().join("cli-target");
        fs::create_dir(&cli_target).unwrap();
        let cli = execute_cli_with_store(
            &CliAction::ApplyFile {
                file_path: sources[0].clone(),
                folders: vec![cli_target.to_str().unwrap().into()],
                recursive: false,
                portable: true,
                json: true,
            },
            &store,
        );
        assert_eq!(cli.exit_code, 0, "{}", cli.stderr);
        assert_eq!(
            fs::read(cli_target.join(PORTABLE_ICON_FILENAME)).unwrap(),
            canonical
        );

        assert_eq!(fs::read(&source).unwrap(), raw);
        fs::remove_file(&source).unwrap();
        let bridge_target = tmp.path().join("bridge-target");
        fs::create_dir(&bridge_target).unwrap();
        let outcome = bridge
            .apply_library(&bridge_target, &saved.id, false, true)
            .unwrap();
        assert_eq!(outcome.succeeded, 1);
        assert_eq!(
            fs::read(bridge_target.join(PORTABLE_ICON_FILENAME)).unwrap(),
            canonical
        );
        assert_eq!(
            bridge.undo(Some(&outcome.operation_id)).unwrap().status,
            "completed"
        );
        assert!(!bridge_target.join(PORTABLE_ICON_FILENAME).exists());
    }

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
