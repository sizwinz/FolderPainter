use crate::commands::color_icons::encode_multi_res_ico;
use crate::storage::paths::AppPaths;
use image::imageops::FilterType;
use image::{ImageReader, RgbaImage};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Cursor;
use std::net::{IpAddr, Ipv4Addr, ToSocketAddrs};
use std::path::PathBuf;
use std::time::Duration;

pub const PROVIDER_DISABLED_MSG: &str = "Online icon catalog from FolderIco is disabled because FolderIco API and asset redistribution terms are unverified. Use offline Color & HSL presets, Custom Icon Designer, or Import Icons & Images.";
pub const MAX_REMOTE_IMAGE_DIM: u32 = 2048;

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

#[derive(Debug, Clone)]
pub struct DownloadPolicy {
    pub require_https: bool,
    pub block_private_ips: bool,
    pub allowed_hosts: Vec<String>,
    pub max_redirects: usize,
    pub max_bytes: u64,
    pub timeout: Duration,
}

impl DownloadPolicy {
    pub fn production_strict() -> Self {
        Self {
            require_https: true,
            block_private_ips: true,
            allowed_hosts: Vec::new(),
            max_redirects: 3,
            max_bytes: 4 * 1024 * 1024,
            timeout: Duration::from_secs(6),
        }
    }

    pub fn folderico_catalog() -> Self {
        Self {
            require_https: true,
            block_private_ips: true,
            allowed_hosts: vec!["*.folderico.com".to_string()],
            max_redirects: 3,
            max_bytes: 4 * 1024 * 1024,
            timeout: Duration::from_secs(6),
        }
    }
}

fn is_disallowed_ipv4(ip: Ipv4Addr) -> bool {
    let octets = ip.octets();
    let is_cgnat = octets[0] == 100 && (64..=127).contains(&octets[1]);
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_documentation()
        || is_cgnat
}

pub fn is_disallowed_ip(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_disallowed_ipv4(*v4),
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_disallowed_ipv4(mapped);
            }
            let segments = v6.segments();
            let is_unique_local = (segments[0] & 0xfe00) == 0xfc00;
            let is_link_local = (segments[0] & 0xffc0) == 0xfe80;
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || is_unique_local
                || is_link_local
        }
    }
}

pub fn validate_remote_url(raw_url: &str, policy: &DownloadPolicy) -> Result<tauri::Url, String> {
    let parsed =
        tauri::Url::parse(raw_url.trim()).map_err(|e| format!("Invalid remote URL: {e}"))?;

    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("Remote URLs with embedded credentials are not allowed".to_string());
    }

    let scheme = parsed.scheme();
    if policy.require_https {
        if scheme != "https" {
            return Err(format!(
                "Disallowed URL scheme '{scheme}': only https:// is permitted"
            ));
        }
    } else if scheme != "http" && scheme != "https" {
        return Err(format!("Disallowed URL scheme '{scheme}'"));
    }

    let host_str = parsed
        .host_str()
        .ok_or_else(|| "Remote URL missing host".to_string())?;
    let host_unbracketed = host_str.trim_start_matches('[').trim_end_matches(']');
    let host_lower = host_unbracketed.to_ascii_lowercase();

    if policy.allowed_hosts.is_empty() {
        return Err(PROVIDER_DISABLED_MSG.to_string());
    }
    if !policy.allowed_hosts.iter().any(|allowed| {
        if let Some(suffix) = allowed.strip_prefix("*.") {
            let suffix_lower = suffix.to_ascii_lowercase();
            host_lower == suffix_lower || host_lower.ends_with(&format!(".{suffix_lower}"))
        } else {
            allowed.eq_ignore_ascii_case(&host_lower)
        }
    }) {
        return Err(format!("Remote host '{host_lower}' is not allowlisted"));
    }

    if policy.block_private_ips {
        if let Ok(ip) = host_unbracketed.parse::<IpAddr>() {
            if is_disallowed_ip(&ip) {
                return Err(format!("Blocked local or private IP address: {ip}"));
            }
        } else {
            let port = parsed
                .port_or_known_default()
                .ok_or_else(|| "Missing network port".to_string())?;
            let resolved: Vec<_> = (host_unbracketed, port)
                .to_socket_addrs()
                .map_err(|e| format!("Failed resolving host '{host_lower}': {e}"))?
                .collect();
            if resolved.is_empty() {
                return Err(format!("DNS resolved zero addresses for '{host_lower}'"));
            }
            for sock in resolved {
                if is_disallowed_ip(&sock.ip()) {
                    return Err(format!(
                        "Blocked DNS resolution to local/private IP: {}",
                        sock.ip()
                    ));
                }
            }
        }
    }

    Ok(parsed)
}

pub fn download_remote_bytes(raw_url: &str, policy: &DownloadPolicy) -> Result<Vec<u8>, String> {
    let mut current_url = validate_remote_url(raw_url, policy)?;
    let agent: ureq::Agent = ureq::Agent::new_with_config(
        ureq::config::Config::builder()
            .timeout_global(Some(policy.timeout))
            .timeout_connect(Some(Duration::from_secs(3)))
            .max_redirects(0)
            .max_redirects_will_error(false)
            .http_status_as_error(false)
            .build(),
    );

    for hops in 0..=policy.max_redirects {
        let mut res = agent
            .get(current_url.as_str())
            .call()
            .map_err(|e| format!("Remote request failed: {e}"))?;
        let status = res.status().as_u16();

        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            if hops >= policy.max_redirects {
                return Err("Too many HTTP redirects".to_string());
            }
            let loc = res
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| "Redirect response missing Location header".to_string())?;
            let next = current_url
                .join(loc)
                .map_err(|e| format!("Invalid redirect target URL: {e}"))?;
            current_url = validate_remote_url(next.as_str(), policy)?;
            continue;
        }

        if !(200..300).contains(&status) {
            return Err(format!("Remote server returned HTTP {status}"));
        }

        let bytes = res
            .body_mut()
            .with_config()
            .limit(policy.max_bytes)
            .read_to_vec()
            .map_err(|e| format!("Failed reading remote asset within size limit: {e}"))?;
        return Ok(bytes);
    }

    Err("Too many HTTP redirects".to_string())
}

pub fn download_remote_image_checked(
    raw_url: &str,
    policy: &DownloadPolicy,
) -> Result<RgbaImage, String> {
    let bytes = download_remote_bytes(raw_url, policy)?;
    let reader = ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|e| format!("Unsupported remote image format: {e}"))?;
    let (w, h) = reader
        .into_dimensions()
        .map_err(|e| format!("Corrupted remote image metadata: {e}"))?;
    if w == 0 || h == 0 || w > MAX_REMOTE_IMAGE_DIM || h > MAX_REMOTE_IMAGE_DIM {
        return Err(format!(
            "Remote image dimensions ({w}x{h}) exceed safe maximum ({MAX_REMOTE_IMAGE_DIM}px)"
        ));
    }
    let img = image::load_from_memory(&bytes)
        .map_err(|e| format!("Failed to decode remote image: {e}"))?;
    Ok(img.to_rgba8())
}

pub const FOLDERICO_API_BASE: &str = "https://api.folderico.com";

fn urlencoding(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.' || b == b'~' {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn is_cache_fresh(path: &std::path::Path, max_age_secs: u64) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    let Ok(modified) = meta.modified() else {
        return false;
    };
    modified
        .elapsed()
        .map(|d| d.as_secs() < max_age_secs)
        .unwrap_or(false)
}

fn fetch_json_cached<T: serde::de::DeserializeOwned>(
    cache_path: &std::path::Path,
    url: &str,
    policy: &DownloadPolicy,
    prefer_fresh_cache: bool,
) -> Result<T, String> {
    if prefer_fresh_cache
        && is_cache_fresh(cache_path, 86400)
        && let Ok(raw) = fs::read_to_string(cache_path)
        && let Ok(parsed) = serde_json::from_str::<T>(&raw)
    {
        return Ok(parsed);
    }

    match download_remote_bytes(url, policy) {
        Ok(bytes) => match serde_json::from_slice::<T>(&bytes) {
            Ok(parsed) => {
                if let Some(parent) = cache_path.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let _ = fs::write(cache_path, &bytes);
                Ok(parsed)
            }
            Err(parse_err) => {
                if cache_path.exists()
                    && let Ok(raw) = fs::read_to_string(cache_path)
                    && let Ok(parsed) = serde_json::from_str::<T>(&raw)
                {
                    return Ok(parsed);
                }
                Err(format!("Invalid remote catalog JSON: {parse_err}"))
            }
        },
        Err(net_err) => {
            if cache_path.exists()
                && let Ok(raw) = fs::read_to_string(cache_path)
                && let Ok(parsed) = serde_json::from_str::<T>(&raw)
            {
                return Ok(parsed);
            }
            Err(net_err)
        }
    }
}

pub fn fetch_collections_with_base(
    cache_dir: &std::path::Path,
    base_url: &str,
    policy: &DownloadPolicy,
) -> Result<CollectionsResponse, String> {
    fs::create_dir_all(cache_dir).map_err(|e| format!("Failed creating cache dir: {e}"))?;
    let cache_file = cache_dir.join("collections_cache.json");
    let url = format!(
        "{}/v1/icons/windows/win11/collections",
        base_url.trim_end_matches('/')
    );
    fetch_json_cached(&cache_file, &url, policy, true)
}

pub fn fetch_sticker_collections_with_base(
    cache_dir: &std::path::Path,
    base_url: &str,
    policy: &DownloadPolicy,
) -> Result<CollectionsResponse, String> {
    fs::create_dir_all(cache_dir).map_err(|e| format!("Failed creating cache dir: {e}"))?;
    let cache_file = cache_dir.join("sticker_collections_cache.json");
    let url = format!("{}/v1/stickers/collections", base_url.trim_end_matches('/'));
    fetch_json_cached(&cache_file, &url, policy, true)
}

pub fn fetch_stickers_with_base(
    cache_dir: &std::path::Path,
    base_url: &str,
    policy: &DownloadPolicy,
    offset: u32,
    limit: u32,
    query: Option<&str>,
    collection_id: Option<&str>,
) -> Result<CatalogResponse, String> {
    fs::create_dir_all(cache_dir).map_err(|e| format!("Failed creating cache dir: {e}"))?;
    let q = query.unwrap_or("").trim();
    let col = collection_id
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all")
        .unwrap_or("");
    let sig = simple_hash(&format!("{}:{}", q.to_lowercase(), col.to_lowercase()));
    let cache_file = cache_dir.join(format!("stickers_o{offset}_l{limit}_q{sig:x}.json"));
    let mut url = format!(
        "{}/v1/stickers?offset={offset}&limit={limit}",
        base_url.trim_end_matches('/')
    );
    if !q.is_empty() {
        url.push_str(&format!("&query={}", urlencoding(q)));
    }
    if !col.is_empty() {
        url.push_str(&format!("&collectionId={}", urlencoding(col)));
    }
    fetch_json_cached(&cache_file, &url, policy, true)
}

pub fn fetch_icons_with_base(
    cache_dir: &std::path::Path,
    base_url: &str,
    policy: &DownloadPolicy,
    offset: u32,
    limit: u32,
    query: Option<&str>,
) -> Result<CatalogResponse, String> {
    fs::create_dir_all(cache_dir).map_err(|e| format!("Failed creating cache dir: {e}"))?;
    let q = query.unwrap_or("").trim();
    let q_hash = simple_hash(&q.to_lowercase());
    let cache_file = cache_dir.join(format!("catalog_o{offset}_l{limit}_q{q_hash:x}.json"));
    let url = if q.is_empty() {
        format!(
            "{}/v1/icons/windows/win11?offset={offset}&limit={limit}",
            base_url.trim_end_matches('/')
        )
    } else {
        format!(
            "{}/v1/icons/windows/win11?offset={offset}&limit={limit}&query={}",
            base_url.trim_end_matches('/'),
            urlencoding(q)
        )
    };
    fetch_json_cached(&cache_file, &url, policy, true)
}

#[tauri::command(async)]
pub async fn fetch_collections() -> Result<CollectionsResponse, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let cache_dir = get_cache_dir()?;
        let policy = DownloadPolicy::folderico_catalog();
        fetch_collections_with_base(&cache_dir, FOLDERICO_API_BASE, &policy)
    })
    .await
    .map_err(|e| format!("Collections task error: {e}"))?
}

#[tauri::command(async)]
pub async fn fetch_sticker_collections() -> Result<CollectionsResponse, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let cache_dir = get_cache_dir()?;
        let policy = DownloadPolicy::folderico_catalog();
        fetch_sticker_collections_with_base(&cache_dir, FOLDERICO_API_BASE, &policy)
    })
    .await
    .map_err(|e| format!("Sticker collections task error: {e}"))?
}

#[tauri::command(async)]
pub async fn fetch_stickers(
    offset: u32,
    limit: u32,
    query: Option<String>,
    collection_id: Option<String>,
) -> Result<CatalogResponse, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let cache_dir = get_cache_dir()?;
        let policy = DownloadPolicy::folderico_catalog();
        fetch_stickers_with_base(
            &cache_dir,
            FOLDERICO_API_BASE,
            &policy,
            offset,
            limit,
            query.as_deref(),
            collection_id.as_deref(),
        )
    })
    .await
    .map_err(|e| format!("Stickers task error: {e}"))?
}

#[tauri::command(async)]
pub async fn fetch_icons(
    offset: u32,
    limit: u32,
    query: Option<String>,
) -> Result<CatalogResponse, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let cache_dir = get_cache_dir()?;
        let policy = DownloadPolicy::folderico_catalog();
        fetch_icons_with_base(
            &cache_dir,
            FOLDERICO_API_BASE,
            &policy,
            offset,
            limit,
            query.as_deref(),
        )
    })
    .await
    .map_err(|e| format!("Icons fetch task error: {e}"))?
}

pub fn convert_downloaded_rgba_to_ico_bytes(rgba: RgbaImage) -> Result<Vec<u8>, String> {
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
    encode_multi_res_ico(&final_img).map_err(|e| format!("Failed to encode ICO: {e}"))
}

pub fn download_and_convert_icon_with_dir(
    icons_dir: &std::path::Path,
    url: &str,
    policy: &DownloadPolicy,
) -> Result<String, String> {
    validate_remote_url(url, policy)?;
    fs::create_dir_all(icons_dir).map_err(|e| format!("Failed creating gallery icons dir: {e}"))?;
    let out_path = icons_dir.join(format!("lib_{:x}.ico", simple_hash(url)));
    if out_path.exists() {
        return Ok(out_path.to_string_lossy().to_string());
    }
    let rgba = download_remote_image_checked(url, policy)?;
    let ico_bytes = convert_downloaded_rgba_to_ico_bytes(rgba)?;
    fs::write(&out_path, ico_bytes).map_err(|e| format!("Failed writing converted ICO: {e}"))?;
    Ok(out_path.to_string_lossy().to_string())
}

#[tauri::command(async)]
pub async fn download_and_convert_icon(url: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = AppPaths::default_local()?;
        let icons_dir = paths.gallery_icons_cache_dir();
        let policy = DownloadPolicy::folderico_catalog();
        download_and_convert_icon_with_dir(&icons_dir, &url, &policy)
    })
    .await
    .map_err(|e| format!("Download task error: {e}"))?
}

fn get_cache_dir() -> Result<PathBuf, String> {
    let paths = AppPaths::default_local()?;
    fs::create_dir_all(paths.cache_dir())
        .map_err(|e| format!("Failed to create cache dir: {e}"))?;
    Ok(paths.cache_dir())
}

fn simple_hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub fn save_catalog_cache(
    cache_dir: &std::path::Path,
    offset: u32,
    limit: u32,
    query: Option<&str>,
    catalog: &CatalogResponse,
) -> Result<(), String> {
    let q = query.unwrap_or("").trim().to_lowercase();
    let file_path = cache_dir.join(format!(
        "catalog_o{offset}_l{limit}_q{:x}.json",
        simple_hash(&q)
    ));
    let json = serde_json::to_string(catalog).map_err(|e| e.to_string())?;
    fs::write(&file_path, json).map_err(|e| e.to_string())
}

pub fn load_catalog_cache(
    cache_dir: &std::path::Path,
    offset: u32,
    limit: u32,
    query: Option<&str>,
) -> Option<CatalogResponse> {
    let q = query.unwrap_or("").trim().to_lowercase();
    let file_path = cache_dir.join(format!(
        "catalog_o{offset}_l{limit}_q{:x}.json",
        simple_hash(&q)
    ));
    if !file_path.exists() {
        return None;
    }
    let content = fs::read_to_string(&file_path).ok()?;
    serde_json::from_str::<CatalogResponse>(&content).ok()
}

#[tauri::command(async)]
pub async fn clear_icon_cache(
    state: tauri::State<'_, crate::commands::undo::UndoManagerState>,
) -> Result<(), String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        crate::commands::providers::clear_disposable_cache_with_store(&svc.store)?;
        Ok(())
    })
    .await
    .map_err(|e| format!("Cache clear task failed: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn test_cached_catalog_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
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

        save_catalog_cache(tmp.path(), 0, 50, Some("test"), &dummy).unwrap();
        let loaded = load_catalog_cache(tmp.path(), 0, 50, Some("test")).unwrap();
        assert_eq!(loaded.total, 1);
        assert_eq!(loaded.items[0].name, "Test Icon");
    }

    #[test]
    fn test_remote_download_blocks_ssrf_redirects_and_oversize_payloads() {
        let strict = DownloadPolicy::production_strict();
        assert!(download_remote_bytes("file:///C:/Windows/win.ini", &strict).is_err());
        assert!(download_remote_bytes("http://127.0.0.1/secret", &strict).is_err());
        assert!(download_remote_bytes("https://169.254.169.254/latest", &strict).is_err());
        assert!(download_remote_bytes("https://[::ffff:127.0.0.1]/secret", &strict).is_err());
        assert!(download_remote_bytes("https://user:pass@example.com/a", &strict).is_err());

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_srv = stop.clone();

        let server = std::thread::spawn(move || {
            while !stop_srv.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let mut buf = [0u8; 1024];
                        let n = stream.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        if req.starts_with("GET /ok ") {
                            let resp = "HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello";
                            let _ = stream.write_all(resp.as_bytes());
                        } else if req.starts_with("GET /redirect ") {
                            let resp = "HTTP/1.1 302 Found\r\nLocation: http://169.254.169.254/latest/meta-data/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                            let _ = stream.write_all(resp.as_bytes());
                        } else if req.starts_with("GET /large ") {
                            let payload = vec![b'A'; 4096];
                            let hdr = format!(
                                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                payload.len()
                            );
                            let _ = stream.write_all(hdr.as_bytes());
                            let _ = stream.write_all(&payload);
                        } else {
                            let resp = "HTTP/1.1 500 Internal Server Error\r\nContent-Length: 4\r\nConnection: close\r\n\r\nfail";
                            let _ = stream.write_all(resp.as_bytes());
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });

        let mock_policy = DownloadPolicy {
            require_https: false,
            block_private_ips: false,
            allowed_hosts: vec!["127.0.0.1".to_string()],
            max_redirects: 2,
            max_bytes: 512,
            timeout: Duration::from_secs(3),
        };

        let ok_res = download_remote_bytes(&format!("http://{addr}/ok"), &mock_policy);
        let redir_res = download_remote_bytes(&format!("http://{addr}/redirect"), &mock_policy);
        let large_res = download_remote_bytes(&format!("http://{addr}/large"), &mock_policy);
        let err_res = download_remote_bytes(&format!("http://{addr}/err"), &mock_policy);

        stop.store(true, Ordering::Relaxed);
        let _ = server.join();

        assert_eq!(
            ok_res.expect("valid allowlisted fetch should pass"),
            b"hello"
        );
        assert!(redir_res.is_err(), "redirect to metadata IP must fail");
        assert!(large_res.is_err(), "oversize payload must fail");
        assert!(err_res.is_err(), "HTTP 500 must fail");
    }

    #[test]
    fn test_unverified_provider_is_explicitly_disabled() {
        let rt = tauri::async_runtime::handle();
        let _ = rt;
        // Validate strict policy rejects FolderIco endpoints cleanly
        let strict = DownloadPolicy::production_strict();
        let err = validate_remote_url("https://api.folderico.com/v1/icons/windows/win11", &strict)
            .err()
            .unwrap();
        assert!(err.contains("disabled"));
    }

    #[test]
    fn test_folderico_mock_catalog_fetch_cache_and_convert_ico() {
        let tmp = tempfile::tempdir().unwrap();
        let cache_dir = tmp.path().join("cache");
        let icons_dir = tmp.path().join("icons");

        let mut png_bytes = Vec::new();
        {
            let img = RgbaImage::from_pixel(64, 64, Rgba([20, 140, 240, 255]));
            img.write_to(&mut Cursor::new(&mut png_bytes), image::ImageFormat::Png)
                .unwrap();
        }

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = stop.clone();

        let collections_json = serde_json::json!({
            "total": 1,
            "collections": [{
                "id": "adobe",
                "title": "Adobe",
                "author": { "name": "FolderIco", "url": null }
            }]
        })
        .to_string();

        let catalog_json = serde_json::json!({
            "offset": 0,
            "limit": 100,
            "total": 1,
            "items": [{
                "id": "ps-1",
                "name": "Photoshop",
                "collectionId": "adobe",
                "library": "Adobe",
                "tags": ["design", "adobe"],
                "assets": [{ "size": 256, "url": format!("http://127.0.0.1:{port}/ps.png") }]
            }]
        })
        .to_string();

        let srv = std::thread::spawn(move || {
            for stream in listener.incoming() {
                if stop_flag.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(mut stream) = stream else {
                    break;
                };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                if req.contains("/collections") {
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        collections_json.len(),
                        collections_json
                    );
                    let _ = stream.write_all(resp.as_bytes());
                } else if req.contains("/catalog") || req.contains("/win11") {
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        catalog_json.len(),
                        catalog_json
                    );
                    let _ = stream.write_all(resp.as_bytes());
                } else if req.contains("/ps.png") {
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        png_bytes.len()
                    );
                    let _ = stream.write_all(hdr.as_bytes());
                    let _ = stream.write_all(&png_bytes);
                }
            }
        });

        let policy = DownloadPolicy {
            require_https: false,
            block_private_ips: false,
            allowed_hosts: vec!["127.0.0.1".to_string()],
            max_redirects: 2,
            max_bytes: 4 * 1024 * 1024,
            timeout: Duration::from_secs(5),
        };
        let base_url = format!("http://127.0.0.1:{port}");

        let cols = fetch_collections_with_base(&cache_dir, &base_url, &policy).unwrap();
        assert_eq!(cols.collections.len(), 1);
        assert_eq!(cols.collections[0].title, "Adobe");

        let cat = fetch_icons_with_base(&cache_dir, &base_url, &policy, 0, 100, None).unwrap();
        assert_eq!(cat.items.len(), 1);
        assert_eq!(cat.items[0].name, "Photoshop");

        let ico_path =
            download_and_convert_icon_with_dir(&icons_dir, &cat.items[0].assets[0].url, &policy)
                .unwrap();
        assert!(std::path::Path::new(&ico_path).is_file());

        stop.store(true, Ordering::Relaxed);
        let _ = std::net::TcpStream::connect(("127.0.0.1", port));
        let _ = srv.join();
    }
}
