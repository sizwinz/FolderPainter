use crate::commands::color_icons::encode_multi_res_ico;
use image::RgbaImage;
use image::imageops::FilterType;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::LazyLock;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollectionAuthor {
    pub name: String,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollectionItem {
    pub id: String,
    pub title: String,
    pub author: Option<CollectionAuthor>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollectionsResponse {
    pub total: u32,
    pub collections: Vec<CollectionItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IconAsset {
    pub size: u32,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IconItem {
    pub id: String,
    pub name: String,
    #[serde(rename = "collectionId")]
    pub collection_id: String,
    pub library: Option<String>,
    pub tags: Option<Vec<String>>,
    pub assets: Vec<IconAsset>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogResponse {
    pub offset: u32,
    pub limit: u32,
    pub total: u32,
    pub collections: Option<Vec<CollectionItem>>,
    pub items: Vec<IconItem>,
}

pub(crate) fn get_http_agent() -> ureq::Agent {
    static HTTP: LazyLock<ureq::Agent> = LazyLock::new(|| ureq::Agent::new_with_config(
        ureq::config::Config::builder()
            .timeout_global(Some(Duration::from_secs(6)))
            .build(),
    ));
    HTTP.clone()
}

#[tauri::command]
pub async fn fetch_collections() -> Result<CollectionsResponse, String> {
    super::run_blocking(load_collections).await
}

fn load_collections() -> Result<CollectionsResponse, String> {
    let cache_file = get_cache_dir()?.join("collections_cache.json");
    if let Some(cached) = read_fresh_json(&cache_file) {
        return Ok(cached);
    }

    let url = "https://api.folderico.com/v1/icons/windows/win11/collections";
    let body = match get_http_agent().get(url).call() {
        Ok(mut res) => {
            if let Ok(s) = res.body_mut().read_to_string() {
                let _ = fs::write(&cache_file, &s);
                s
            } else if cache_file.exists() {
                fs::read_to_string(&cache_file).map_err(|e| e.to_string())?
            } else {
                return Err("Failed to read response body".to_string());
            }
        }
        Err(_) => {
            if cache_file.exists() {
                fs::read_to_string(&cache_file).map_err(|e| e.to_string())?
            } else {
                return Err(
                    "Failed to connect to icon collection service and no cache exists".to_string(),
                );
            }
        }
    };

    serde_json::from_str::<CollectionsResponse>(&body).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn fetch_sticker_collections() -> Result<CollectionsResponse, String> {
    super::run_blocking(load_sticker_collections).await
}

fn load_sticker_collections() -> Result<CollectionsResponse, String> {
    let cache_file = get_cache_dir()?.join("sticker_collections_cache.json");
    if let Some(cached) = read_fresh_json(&cache_file) {
        return Ok(cached);
    }

    let url = "https://api.folderico.com/v1/stickers/collections";
    let body = match get_http_agent().get(url).call() {
        Ok(mut res) => {
            if let Ok(s) = res.body_mut().read_to_string() {
                let _ = fs::write(&cache_file, &s);
                s
            } else if cache_file.exists() {
                fs::read_to_string(&cache_file).map_err(|e| e.to_string())?
            } else {
                return Err("Failed to read response body".to_string());
            }
        }
        Err(_) => {
            if cache_file.exists() {
                fs::read_to_string(&cache_file).map_err(|e| e.to_string())?
            } else {
                return Err(
                    "Failed to connect to sticker collection service and no cache exists".to_string(),
                );
            }
        }
    };

    serde_json::from_str::<CollectionsResponse>(&body).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn fetch_stickers(
    offset: u32,
    limit: u32,
    query: Option<String>,
    collection_id: Option<String>,
) -> Result<CatalogResponse, String> {
    super::run_blocking(move || load_stickers(offset, limit, query, collection_id)).await
}

fn load_stickers(
    offset: u32,
    limit: u32,
    query: Option<String>,
    collection_id: Option<String>,
) -> Result<CatalogResponse, String> {
    let cache_dir = get_cache_dir()?;
    let query_ref = query.as_deref();
    let col_ref = collection_id.as_deref().filter(|s| !s.trim().is_empty() && *s != "all");

    if let Some(cached) = load_sticker_catalog_cache(&cache_dir, offset, limit, query_ref, col_ref) {
        let file_path = cache_dir.join(get_sticker_catalog_cache_filename(offset, limit, query_ref, col_ref));
        if let Ok(metadata) = fs::metadata(&file_path) {
            if let Ok(modified) = metadata.modified() {
                if let Ok(elapsed) = modified.elapsed() {
                    if elapsed.as_secs() < 86400 {
                        return Ok(cached);
                    }
                }
            }
        }
    }

    let mut url = format!(
        "https://api.folderico.com/v1/stickers?offset={}&limit={}",
        offset, limit
    );
    if let Some(q) = query_ref.filter(|s| !s.trim().is_empty()) {
        url.push_str(&format!("&query={}", urlencoding(q)));
    }
    if let Some(cid) = col_ref {
        url.push_str(&format!("&collectionId={}", urlencoding(cid)));
    }

    match get_http_agent().get(&url).call() {
        Ok(mut res) => {
            if let Ok(body) = res.body_mut().read_to_string() {
                if let Ok(catalog) = serde_json::from_str::<CatalogResponse>(&body) {
                    let _ = save_sticker_catalog_cache(&cache_dir, offset, limit, query_ref, col_ref, &catalog);
                    return Ok(catalog);
                }
            }
        }
        Err(_) => {
            if let Some(cached) = load_sticker_catalog_cache(&cache_dir, offset, limit, query_ref, col_ref) {
                return Ok(cached);
            }
        }
    }

    if let Some(cached) = load_sticker_catalog_cache(&cache_dir, offset, limit, query_ref, col_ref) {
        return Ok(cached);
    }

    Err("Failed to fetch sticker catalog and no cached data is available".to_string())
}

#[tauri::command]
pub async fn fetch_icons(
    offset: u32,
    limit: u32,
    query: Option<String>,
) -> Result<CatalogResponse, String> {
    super::run_blocking(move || load_icons(offset, limit, query)).await
}

fn load_icons(
    offset: u32,
    limit: u32,
    query: Option<String>,
) -> Result<CatalogResponse, String> {
    let cache_dir = get_cache_dir()?;
    let query_ref = query.as_deref();

    if let Some(cached) = load_catalog_cache(&cache_dir, offset, limit, query_ref) {
        let file_path = cache_dir.join(get_catalog_cache_filename(offset, limit, query_ref));
        if let Ok(metadata) = fs::metadata(&file_path) {
            if let Ok(modified) = metadata.modified() {
                if let Ok(elapsed) = modified.elapsed() {
                    if elapsed.as_secs() < 86400 {
                        return Ok(cached);
                    }
                }
            }
        }
    }

    let url = if let Some(q) = query_ref.filter(|s| !s.trim().is_empty()) {
        format!(
            "https://api.folderico.com/v1/icons/windows/win11?offset={}&limit={}&query={}",
            offset,
            limit,
            urlencoding(q)
        )
    } else {
        format!(
            "https://api.folderico.com/v1/icons/windows/win11?offset={}&limit={}",
            offset, limit
        )
    };

    match get_http_agent().get(&url).call() {
        Ok(mut res) => {
            if let Ok(body) = res.body_mut().read_to_string() {
                if let Ok(catalog) = serde_json::from_str::<CatalogResponse>(&body) {
                    let _ = save_catalog_cache(&cache_dir, offset, limit, query_ref, &catalog);
                    return Ok(catalog);
                }
            }
        }
        Err(_) => {
            if let Some(cached) = load_catalog_cache(&cache_dir, offset, limit, query_ref) {
                return Ok(cached);
            }
        }
    }

    if let Some(cached) = load_catalog_cache(&cache_dir, offset, limit, query_ref) {
        return Ok(cached);
    }

    Err("Failed to fetch icon catalog and no cached data is available".to_string())
}

#[tauri::command]
pub async fn download_and_convert_icon(url: String) -> Result<String, String> {
    super::run_blocking(move || download_icon(url)).await
}

fn download_icon(url: String) -> Result<String, String> {
    let icons_dir = get_library_icons_dir()?;

    let url_hash = simple_hash(&url);
    let out_path = icons_dir.join(format!("lib_{:x}.ico", url_hash));

    if out_path.exists() {
        return Ok(out_path.to_string_lossy().to_string());
    }

    let mut res = get_http_agent()
        .get(&url)
        .call()
        .map_err(|e| format!("Failed to download icon asset: {}", e))?;

    let bytes = res
        .body_mut()
        .read_to_vec()
        .map_err(|e| format!("Failed to read asset bytes: {}", e))?;

    let img =
        image::load_from_memory(&bytes).map_err(|e| format!("Failed to decode image: {}", e))?;

    let rgba = img.to_rgba8();
    let target_size = 256u32;
    let (w, h) = rgba.dimensions();

    let final_img = if w == target_size && h == target_size {
        rgba
    } else {
        let (scaled_w, scaled_h) = if w >= h {
            let new_h = ((h as f32 / w as f32) * target_size as f32).round() as u32;
            (target_size, new_h.max(1))
        } else {
            let new_w = ((w as f32 / h as f32) * target_size as f32).round() as u32;
            (new_w.max(1), target_size)
        };

        let resized = image::imageops::resize(&rgba, scaled_w, scaled_h, FilterType::Lanczos3);
        let mut canvas = RgbaImage::new(target_size, target_size);
        let offset_x = (target_size - scaled_w) / 2;
        let offset_y = (target_size - scaled_h) / 2;
        image::imageops::overlay(&mut canvas, &resized, offset_x as i64, offset_y as i64);
        canvas
    };

    let ico_bytes = encode_multi_res_ico(&final_img)
        .map_err(|e| format!("Failed to encode multi-resolution ICO: {}", e))?;

    fs::write(&out_path, ico_bytes).map_err(|e| format!("Failed to write icon file: {}", e))?;

    Ok(out_path.to_string_lossy().to_string())
}

fn get_cache_dir() -> Result<PathBuf, String> {
    let base = super::data_dir().unwrap_or_else(|| std::env::temp_dir().join("FolderPainter"))
        .join("cache");
    if !base.exists() {
        let _ = fs::create_dir_all(&base);
    }
    Ok(base)
}

fn read_fresh_json<T: serde::de::DeserializeOwned>(path: &std::path::Path) -> Option<T> {
    let age = std::fs::metadata(path).ok()?.modified().ok()?.elapsed().ok()?;
    if age >= Duration::from_secs(86_400) {
        return None;
    }
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

#[tauri::command]
pub async fn load_sticker_image(url: String) -> Result<String, String> {
    super::run_blocking(move || {
        if !url.starts_with("https://static.folderico.com/emojis/") {
            return Err("Invalid online sticker address".into());
        }
        let mut response = get_http_agent().get(&url).call().map_err(|error| error.to_string())?;
        let bytes = response.body_mut().with_config().limit(4 * 1024 * 1024)
            .read_to_vec().map_err(|error| error.to_string())?;
        let image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
            .map_err(|error| error.to_string())?;
        super::color_icons::encode_png_data_url(&image.to_rgba8())
    }).await
}

fn get_library_icons_dir() -> Result<PathBuf, String> {
    let base = super::data_dir().unwrap_or_else(|| std::env::temp_dir().join("FolderPainter"))
        .join("library_icons");
    if !base.exists() {
        let _ = fs::create_dir_all(&base);
    }
    Ok(base)
}

fn simple_hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h = h.wrapping_mul(0x100000001b3);
        h ^= b as u64;
    }
    h
}

fn urlencoding(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.' || b == b'~' {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn get_catalog_cache_filename(offset: u32, limit: u32, query: Option<&str>) -> String {
    let q = query.unwrap_or("").trim().to_lowercase();
    let q_hash = simple_hash(&q);
    format!("catalog_o{}_l{}_q{:x}.json", offset, limit, q_hash)
}

pub fn save_catalog_cache(
    cache_dir: &std::path::Path,
    offset: u32,
    limit: u32,
    query: Option<&str>,
    catalog: &CatalogResponse,
) -> Result<(), String> {
    let file_path = cache_dir.join(get_catalog_cache_filename(offset, limit, query));
    let json = serde_json::to_string(catalog).map_err(|e| e.to_string())?;
    fs::write(&file_path, json).map_err(|e| e.to_string())
}

pub fn load_catalog_cache(
    cache_dir: &std::path::Path,
    offset: u32,
    limit: u32,
    query: Option<&str>,
) -> Option<CatalogResponse> {
    let file_path = cache_dir.join(get_catalog_cache_filename(offset, limit, query));
    if !file_path.exists() {
        return None;
    }
    let content = fs::read_to_string(&file_path).ok()?;
    serde_json::from_str::<CatalogResponse>(&content).ok()
}

fn get_sticker_catalog_cache_filename(
    offset: u32,
    limit: u32,
    query: Option<&str>,
    collection_id: Option<&str>,
) -> String {
    let q = query.unwrap_or("").trim().to_lowercase();
    let c = collection_id.unwrap_or("").trim().to_lowercase();
    let q_hash = simple_hash(&format!("{}:{}", q, c));
    format!("stickers_o{}_l{}_q{:x}.json", offset, limit, q_hash)
}

pub fn save_sticker_catalog_cache(
    cache_dir: &std::path::Path,
    offset: u32,
    limit: u32,
    query: Option<&str>,
    collection_id: Option<&str>,
    catalog: &CatalogResponse,
) -> Result<(), String> {
    let file_path = cache_dir.join(get_sticker_catalog_cache_filename(offset, limit, query, collection_id));
    let json = serde_json::to_string(catalog).map_err(|e| e.to_string())?;
    fs::write(&file_path, json).map_err(|e| e.to_string())
}

pub fn load_sticker_catalog_cache(
    cache_dir: &std::path::Path,
    offset: u32,
    limit: u32,
    query: Option<&str>,
    collection_id: Option<&str>,
) -> Option<CatalogResponse> {
    let file_path = cache_dir.join(get_sticker_catalog_cache_filename(offset, limit, query, collection_id));
    if !file_path.exists() {
        return None;
    }
    let content = fs::read_to_string(&file_path).ok()?;
    serde_json::from_str::<CatalogResponse>(&content).ok()
}

#[tauri::command(async)]
pub fn clear_icon_cache() -> Result<(), String> {
    let cache_dir = get_cache_dir()?;
    if cache_dir.exists() {
        let _ = fs::remove_dir_all(&cache_dir);
        let _ = fs::create_dir_all(&cache_dir);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cached_catalog_roundtrip() {
        let temp_dir = std::env::temp_dir().join("test_icon_catalog_cache");
        let _ = fs::remove_dir_all(&temp_dir);
        fs::create_dir_all(&temp_dir).unwrap();

        let dummy = CatalogResponse {
            offset: 0,
            limit: 50,
            total: 1,
            collections: None,
            items: vec![IconItem {
                id: "test_1".to_string(),
                name: "Test Icon".to_string(),
                collection_id: "test_col".to_string(),
                library: None,
                tags: None,
                assets: vec![],
            }],
        };

        let save_res = save_catalog_cache(&temp_dir, 0, 50, Some("test"), &dummy);
        assert!(save_res.is_ok());

        let loaded = load_catalog_cache(&temp_dir, 0, 50, Some("test"));
        assert!(loaded.is_some());
        let loaded_catalog = loaded.unwrap();
        assert_eq!(loaded_catalog.total, 1);
        assert_eq!(loaded_catalog.items[0].name, "Test Icon");

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_fetch_collections_returns_valid_catalog() {
        let resp = load_collections().unwrap();
        assert!(resp.total > 0, "Should have collections");
        assert!(
            !resp.collections.is_empty(),
            "Collections list should not be empty"
        );
    }

    #[test]
    fn test_fetch_sticker_collections_returns_valid_catalog() {
        let resp = load_sticker_collections().unwrap();
        assert!(resp.total > 0, "Should have sticker collections");
        assert!(
            !resp.collections.is_empty(),
            "Sticker collections list should not be empty"
        );
    }
}
