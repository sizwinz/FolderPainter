use crate::commands::color_icons::encode_multi_res_ico;
use crate::commands::icon_convert::validate_ico_container;
use image::imageops::FilterType;
use image::{ImageReader, RgbaImage};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::Cursor;
use std::net::{IpAddr, Ipv4Addr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
#[cfg(feature = "tauri-shell")]
use tauri::{AppHandle, Emitter, State};

pub const PROVIDER_DISABLED_MSG: &str = "This online icon catalog is disabled because its API and asset redistribution terms are unverified. Use offline Color & HSL presets, Custom Icon Designer, or Import Icons & Images.";

pub fn ensure_online_providers_enabled(
    store: &crate::storage::db::StorageStore,
) -> Result<(), String> {
    if store.get_library_settings()?.disable_all_online_providers {
        return Err(
            "Online galleries are disabled while Offline Lock is enabled. Enable online providers in Settings or Icons & Packs to browse upstream repositories."
                .to_string(),
        );
    }
    Ok(())
}
pub const MAX_REMOTE_IMAGE_DIM: u32 = 2048;

pub const FOLDER11_INDEX_URL: &str =
    "https://raw.githubusercontent.com/icon11-community/Folder-Ico/main/Folder11.json";
pub const FOLDER11_REPO_URL: &str = "https://github.com/icon11-community/Folder11";
pub const SAMEERASW_TREE_URL: &str =
    "https://api.github.com/repos/sameerasw/folder-icons/git/trees/main?recursive=1";
pub const SAMEERASW_RAW_BASE: &str =
    "https://raw.githubusercontent.com/sameerasw/folder-icons/main";
pub const SAMEERASW_REPO_URL: &str = "https://github.com/sameerasw/folder-icons";
pub const SAMEERASW_PROFILE_URL: &str = "https://github.com/sameerasw";
pub const SAMEERASW_WEBSITE_URL: &str = "https://www.sameerasw.com/icons/categories";
pub const DALPS_TREE_URL: &str =
    "https://api.github.com/repos/dalps/minecraft11/git/trees/main?recursive=1";
pub const DALPS_RAW_BASE: &str = "https://raw.githubusercontent.com/dalps/minecraft11/main";
pub const DALPS_REPO_URL: &str = "https://github.com/dalps/minecraft11";
pub const DALPS_PROFILE_URL: &str = "https://github.com/dalps";

const UPSTREAM_USER_AGENT: &str = "FolderPainter/0.3.2 (https://github.com/sizwinz/FolderPainter)";

#[derive(Debug, Clone)]
pub struct UpstreamSources {
    pub folder11_index_url: String,
    pub sameerasw_tree_url: String,
    pub sameerasw_raw_base: String,
    pub dalps_tree_url: String,
    pub dalps_raw_base: String,
}

impl UpstreamSources {
    pub fn production() -> Self {
        Self {
            folder11_index_url: FOLDER11_INDEX_URL.to_string(),
            sameerasw_tree_url: SAMEERASW_TREE_URL.to_string(),
            sameerasw_raw_base: SAMEERASW_RAW_BASE.to_string(),
            dalps_tree_url: DALPS_TREE_URL.to_string(),
            dalps_raw_base: DALPS_RAW_BASE.to_string(),
        }
    }
}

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
    #[serde(default)]
    pub contributors: Option<Vec<CollectionAuthor>>,
    #[serde(default)]
    pub source_name: Option<String>,
    #[serde(default)]
    pub source_url: Option<String>,
    #[serde(default)]
    pub license_note: Option<String>,
    #[serde(default)]
    pub icon_count: Option<u32>,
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
    #[serde(default)]
    pub preview_url: Option<String>,
    #[serde(default)]
    pub author: Option<CollectionAuthor>,
    #[serde(default)]
    pub source_name: Option<String>,
    #[serde(default)]
    pub license_note: Option<String>,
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

    pub fn upstream_github_catalog() -> Self {
        Self {
            require_https: true,
            block_private_ips: true,
            allowed_hosts: vec![
                "raw.githubusercontent.com".to_string(),
                "api.github.com".to_string(),
            ],
            max_redirects: 3,
            max_bytes: 8 * 1024 * 1024,
            timeout: Duration::from_secs(12),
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

pub fn validate_remote_url(raw_url: &str, policy: &DownloadPolicy) -> Result<url::Url, String> {
    let parsed = url::Url::parse(raw_url.trim()).map_err(|e| format!("Invalid remote URL: {e}"))?;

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
    download_remote_bytes_with_agent(raw_url, policy, &new_remote_agent(policy.timeout))
}

pub(crate) fn new_remote_agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::new_with_config(
        ureq::config::Config::builder()
            .timeout_global(Some(timeout))
            .timeout_connect(Some(Duration::from_secs(3)))
            .max_redirects(0)
            .max_redirects_will_error(false)
            .http_status_as_error(false)
            .build(),
    )
}

pub(crate) fn download_remote_bytes_with_agent(
    raw_url: &str,
    policy: &DownloadPolicy,
    agent: &ureq::Agent,
) -> Result<Vec<u8>, String> {
    let mut current_url = validate_remote_url(raw_url, policy)?;
    for hops in 0..=policy.max_redirects {
        let mut res = agent
            .get(current_url.as_str())
            .header("User-Agent", UPSTREAM_USER_AGENT)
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

fn encode_url_path(rel_path: &str) -> String {
    rel_path
        .split('/')
        .filter(|seg| !seg.is_empty())
        .map(urlencoding)
        .collect::<Vec<_>>()
        .join("/")
}

fn is_cache_fresh(path: &Path, max_age_secs: u64) -> bool {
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
    cache_path: &Path,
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

#[derive(Debug, Deserialize)]
struct Folder11IndexPayload {
    #[serde(default)]
    icons: Vec<Folder11Entry>,
}

#[derive(Debug, Deserialize)]
struct Folder11Entry {
    name: String,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    author_link: Option<String>,
    url_icon: String,
    #[serde(default)]
    is_history: bool,
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    tags: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct GitHubTreePayload {
    #[serde(default)]
    tree: Vec<GitHubTreeEntry>,
}

#[derive(Debug, Deserialize)]
struct GitHubTreeEntry {
    path: String,
    #[serde(rename = "type")]
    entry_type: String,
}

pub(crate) fn humanize_label(raw: &str) -> String {
    let words: Vec<String> = raw
        .split(['_', '-', ' '])
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => {
                    let upper = first.to_uppercase().to_string();
                    let lower_rest = chars.as_str();
                    format!("{upper}{lower_rest}")
                }
                None => String::new(),
            }
        })
        .collect();
    if words.is_empty() {
        raw.trim().to_string()
    } else {
        words.join(" ")
    }
}

pub(crate) fn format_category_title(slug: &str) -> String {
    match slug {
        "ai" => "AI & Machine Learning".to_string(),
        "development" => "Development".to_string(),
        "applications" => "Applications".to_string(),
        "gaming" => "Gaming".to_string(),
        "media" => "Media".to_string(),
        "design" => "Design".to_string(),
        "productivity" => "Productivity".to_string(),
        "operating-systems" => "Operating Systems".to_string(),
        "hardware" => "Hardware".to_string(),
        "communication" => "Communication".to_string(),
        "system-tools" => "System Tools".to_string(),
        "download-transfer" => "Downloads & Transfer".to_string(),
        "security-privacy" => "Security & Privacy".to_string(),
        "education" => "Education".to_string(),
        "cloud" => "Cloud Services".to_string(),
        "web" => "Web & Browsers".to_string(),
        "generic" => "General Folders".to_string(),
        "archive-backup" => "Archive & Backup".to_string(),
        "brands" => "Brands".to_string(),
        "entertainment" => "Entertainment".to_string(),
        "activities" => "Activities".to_string(),
        "finance" => "Finance".to_string(),
        "personalization" => "Personalization".to_string(),
        "marketplaces" => "Marketplaces".to_string(),
        other => humanize_label(other),
    }
}

fn sanitize_slug(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_end_matches('-');
    if trimmed.is_empty() {
        "general".to_string()
    } else {
        trimmed.to_string()
    }
}

fn is_safe_http_url(url: &str) -> bool {
    let trimmed = url.trim();
    trimmed.starts_with("https://") || trimmed.starts_with("http://")
}

fn build_folder11_catalog(payload: Folder11IndexPayload) -> (Vec<CollectionItem>, Vec<IconItem>) {
    let mut grouped: BTreeMap<String, Vec<IconItem>> = BTreeMap::new();
    let mut author_counts: HashMap<String, HashMap<String, (usize, CollectionAuthor)>> =
        HashMap::new();

    for entry in payload.icons {
        if entry.is_history {
            continue;
        }
        let author_name = entry
            .author
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("icon11-community")
            .to_string();
        // Serve dalps Minecraft icons directly from dalps/minecraft11 to avoid duplicates.
        if author_name.eq_ignore_ascii_case("dalps") {
            continue;
        }
        if !is_safe_http_url(&entry.url_icon) {
            continue;
        }

        let top_cat = entry
            .category
            .as_deref()
            .and_then(|c| c.split('.').next())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(sanitize_slug)
            .unwrap_or_else(|| "general".to_string());
        let col_id = format!("folder11-{top_cat}");
        let col_title = format_category_title(&top_cat);

        let author_url = entry
            .author_link
            .as_deref()
            .map(str::trim)
            .filter(|u| is_safe_http_url(u))
            .map(str::to_string);
        let author = CollectionAuthor {
            name: author_name.clone(),
            url: author_url,
        };

        let counts = author_counts.entry(col_id.clone()).or_default();
        let key = author_name.to_ascii_lowercase();
        let slot = counts.entry(key).or_insert_with(|| (0, author.clone()));
        slot.0 += 1;

        let item_id = format!("f11_{:x}", simple_hash(&entry.url_icon));
        let mut tags = entry.tags.unwrap_or_default();
        if !tags.iter().any(|t| t.eq_ignore_ascii_case(&author_name)) {
            tags.push(author_name.clone());
        }

        grouped.entry(col_id.clone()).or_default().push(IconItem {
            id: item_id,
            name: humanize_label(&entry.name),
            collection_id: col_id,
            library: Some(col_title),
            tags: Some(tags),
            assets: vec![IconAsset {
                size: 256,
                url: entry.url_icon.clone(),
            }],
            preview_url: Some(entry.url_icon),
            author: Some(author),
            source_name: Some("icon11-community/Folder11".to_string()),
            license_note: Some("Personal use only (permission pending)".to_string()),
        });
    }

    let mut collections = Vec::new();
    let mut items = Vec::new();
    let mut col_pairs: Vec<(String, Vec<IconItem>)> = grouped.into_iter().collect();
    col_pairs.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| a.0.cmp(&b.0)));

    for (col_id, mut group_items) in col_pairs {
        group_items.sort_by_key(|a| a.name.to_lowercase());
        let top_cat = col_id.strip_prefix("folder11-").unwrap_or(&col_id);
        let title = format_category_title(top_cat);
        let mut contribs: Vec<(usize, CollectionAuthor)> = author_counts
            .remove(&col_id)
            .map(|m| m.into_values().collect())
            .unwrap_or_default();
        contribs.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.1.name.to_lowercase().cmp(&b.1.name.to_lowercase()))
        });
        let contributor_list: Vec<CollectionAuthor> =
            contribs.into_iter().map(|(_, a)| a).collect();
        let primary_author = contributor_list.first().cloned().or_else(|| {
            Some(CollectionAuthor {
                name: "icon11-community".to_string(),
                url: Some(FOLDER11_REPO_URL.to_string()),
            })
        });

        collections.push(CollectionItem {
            id: col_id,
            title,
            author: primary_author,
            contributors: Some(contributor_list),
            source_name: Some("icon11-community/Folder11".to_string()),
            source_url: Some(FOLDER11_REPO_URL.to_string()),
            license_note: Some("Personal use only (permission pending)".to_string()),
            icon_count: Some(group_items.len() as u32),
        });
        items.extend(group_items);
    }

    (collections, items)
}

fn build_sameerasw_catalog(
    payload: GitHubTreePayload,
    raw_base: &str,
) -> (Vec<CollectionItem>, Vec<IconItem>) {
    let base = raw_base.trim_end_matches('/');
    let mut folder_icos: BTreeMap<String, String> = BTreeMap::new();
    let mut folder_pngs: BTreeMap<String, String> = BTreeMap::new();
    let mut drive_icos: BTreeMap<String, String> = BTreeMap::new();
    let mut drive_pngs: BTreeMap<String, String> = BTreeMap::new();

    for entry in payload.tree {
        if entry.entry_type != "blob" {
            continue;
        }
        let path = entry.path.replace('\\', "/");
        if path.starts_with("ICO/Archive/") || path.starts_with("PNGs/Archive/") {
            continue;
        }
        if let Some(rest) = path.strip_prefix("ICO/drive_icons/") {
            if let Some(stem) = rest.strip_suffix(".ico") {
                drive_icos.insert(stem.to_ascii_lowercase(), path);
            }
        } else if let Some(rest) = path.strip_prefix("PNGs/drive_icons/") {
            if let Some(stem) = rest.strip_suffix(".png") {
                drive_pngs.insert(stem.to_ascii_lowercase(), path);
            }
        } else if let Some(rest) = path.strip_prefix("ICO/") {
            if !rest.contains('/')
                && let Some(stem) = rest.strip_suffix(".ico")
            {
                folder_icos.insert(stem.to_ascii_lowercase(), path);
            }
        } else if let Some(rest) = path.strip_prefix("PNGs/")
            && !rest.contains('/')
            && let Some(stem) = rest.strip_suffix(".png")
        {
            folder_pngs.insert(stem.to_ascii_lowercase(), path);
        }
    }

    let author = CollectionAuthor {
        name: "sameerasw".to_string(),
        url: Some(SAMEERASW_PROFILE_URL.to_string()),
    };
    let website_credit = CollectionAuthor {
        name: "sameerasw.com".to_string(),
        url: Some(SAMEERASW_WEBSITE_URL.to_string()),
    };

    let build_group = |col_id: &str,
                       title: &str,
                       icos: BTreeMap<String, String>,
                       mut pngs: BTreeMap<String, String>|
     -> (Option<CollectionItem>, Vec<IconItem>) {
        let mut group_items = Vec::new();
        for (stem_key, ico_path) in icos {
            let png_path = pngs.remove(&stem_key);
            let stem_raw = ico_path
                .rsplit('/')
                .next()
                .and_then(|f| f.strip_suffix(".ico"))
                .unwrap_or(&stem_key);
            let ico_url = format!("{base}/{}", encode_url_path(&ico_path));
            let preview_url = png_path
                .map(|p| format!("{base}/{}", encode_url_path(&p)))
                .unwrap_or_else(|| ico_url.clone());
            group_items.push(IconItem {
                id: format!("sw_{:x}", simple_hash(&ico_url)),
                name: humanize_label(stem_raw),
                collection_id: col_id.to_string(),
                library: Some(title.to_string()),
                tags: Some(vec!["sameerasw".to_string(), title.to_lowercase()]),
                assets: vec![IconAsset {
                    size: 256,
                    url: ico_url,
                }],
                preview_url: Some(preview_url),
                author: Some(author.clone()),
                source_name: Some("sameerasw/folder-icons".to_string()),
                license_note: Some("CC0-1.0 (sameerasw & contributors)".to_string()),
            });
        }
        for (stem_key, png_path) in pngs {
            let stem_raw = png_path
                .rsplit('/')
                .next()
                .and_then(|f| f.strip_suffix(".png"))
                .unwrap_or(&stem_key);
            let png_url = format!("{base}/{}", encode_url_path(&png_path));
            group_items.push(IconItem {
                id: format!("sw_{:x}", simple_hash(&png_url)),
                name: humanize_label(stem_raw),
                collection_id: col_id.to_string(),
                library: Some(title.to_string()),
                tags: Some(vec!["sameerasw".to_string(), title.to_lowercase()]),
                assets: vec![IconAsset {
                    size: 256,
                    url: png_url.clone(),
                }],
                preview_url: Some(png_url),
                author: Some(author.clone()),
                source_name: Some("sameerasw/folder-icons".to_string()),
                license_note: Some("CC0-1.0 (sameerasw & contributors)".to_string()),
            });
        }
        group_items.sort_by_key(|a| a.name.to_lowercase());
        if group_items.is_empty() {
            return (None, group_items);
        }
        let col = CollectionItem {
            id: col_id.to_string(),
            title: title.to_string(),
            author: Some(author.clone()),
            contributors: Some(vec![author.clone(), website_credit.clone()]),
            source_name: Some("sameerasw/folder-icons".to_string()),
            source_url: Some(SAMEERASW_REPO_URL.to_string()),
            license_note: Some("CC0-1.0 (sameerasw & contributors)".to_string()),
            icon_count: Some(group_items.len() as u32),
        };
        (Some(col), group_items)
    };

    let mut collections = Vec::new();
    let mut items = Vec::new();

    let (folders_col, folders_items) = build_group(
        "sameerasw-folders",
        "Windows 11 Folders",
        folder_icos,
        folder_pngs,
    );
    if let Some(c) = folders_col {
        collections.push(c);
        items.extend(folders_items);
    }

    let (drives_col, drives_items) =
        build_group("sameerasw-drives", "Drive Icons", drive_icos, drive_pngs);
    if let Some(c) = drives_col {
        collections.push(c);
        items.extend(drives_items);
    }

    (collections, items)
}

fn build_dalps_catalog(
    payload: GitHubTreePayload,
    raw_base: &str,
) -> (Vec<CollectionItem>, Vec<IconItem>) {
    let base = raw_base.trim_end_matches('/');
    let author = CollectionAuthor {
        name: "dalps".to_string(),
        url: Some(DALPS_PROFILE_URL.to_string()),
    };
    let mut items = Vec::new();
    for entry in payload.tree {
        if entry.entry_type != "blob" {
            continue;
        }
        let path = entry.path.replace('\\', "/");
        if let Some(rest) = path.strip_prefix("ico/")
            && !rest.contains('/')
            && let Some(stem) = rest.strip_suffix(".ico")
        {
            let ico_url = format!("{base}/{}", encode_url_path(&path));
            items.push(IconItem {
                id: format!("dalps_{:x}", simple_hash(&ico_url)),
                name: humanize_label(stem),
                collection_id: "dalps-minecraft11".to_string(),
                library: Some("Minecraft".to_string()),
                tags: Some(vec!["minecraft".to_string(), "dalps".to_string()]),
                assets: vec![IconAsset {
                    size: 256,
                    url: ico_url.clone(),
                }],
                preview_url: Some(ico_url),
                author: Some(author.clone()),
                source_name: Some("dalps/minecraft11".to_string()),
                license_note: Some("CC0-1.0 (Mojang textures disclaimer)".to_string()),
            });
        }
    }
    items.sort_by_key(|a| a.name.to_lowercase());
    if items.is_empty() {
        return (Vec::new(), items);
    }
    let col = CollectionItem {
        id: "dalps-minecraft11".to_string(),
        title: "Minecraft".to_string(),
        author: Some(author.clone()),
        contributors: Some(vec![author]),
        source_name: Some("dalps/minecraft11".to_string()),
        source_url: Some(DALPS_REPO_URL.to_string()),
        license_note: Some("CC0-1.0 (Mojang textures disclaimer)".to_string()),
        icon_count: Some(items.len() as u32),
    };
    (vec![col], items)
}

fn load_upstream_snapshot(
    cache_dir: &Path,
    sources: &UpstreamSources,
    policy: &DownloadPolicy,
) -> Result<(Vec<CollectionItem>, Vec<IconItem>), String> {
    fs::create_dir_all(cache_dir).map_err(|e| format!("Failed creating cache dir: {e}"))?;

    let mut collections = Vec::new();
    let mut items = Vec::new();
    let mut errors = Vec::new();

    match fetch_json_cached::<Folder11IndexPayload>(
        &cache_dir.join("upstream_folder11.json"),
        &sources.folder11_index_url,
        policy,
        true,
    ) {
        Ok(payload) => {
            let (cols, group_items) = build_folder11_catalog(payload);
            collections.extend(cols);
            items.extend(group_items);
        }
        Err(err) => errors.push(format!("Folder11: {err}")),
    }

    match fetch_json_cached::<GitHubTreePayload>(
        &cache_dir.join("upstream_sameerasw_tree.json"),
        &sources.sameerasw_tree_url,
        policy,
        true,
    ) {
        Ok(payload) => {
            let (cols, group_items) = build_sameerasw_catalog(payload, &sources.sameerasw_raw_base);
            collections.extend(cols);
            items.extend(group_items);
        }
        Err(err) => errors.push(format!("sameerasw: {err}")),
    }

    match fetch_json_cached::<GitHubTreePayload>(
        &cache_dir.join("upstream_dalps_tree.json"),
        &sources.dalps_tree_url,
        policy,
        true,
    ) {
        Ok(payload) => {
            let (cols, group_items) = build_dalps_catalog(payload, &sources.dalps_raw_base);
            collections.extend(cols);
            items.extend(group_items);
        }
        Err(err) => errors.push(format!("dalps: {err}")),
    }

    if collections.is_empty() && items.is_empty() {
        return Err(if errors.is_empty() {
            "No upstream icon collections available right now.".to_string()
        } else {
            format!(
                "Could not reach upstream GitHub icon repositories ({})",
                errors.join("; ")
            )
        });
    }

    Ok((collections, items))
}

pub fn fetch_upstream_collections(
    cache_dir: &Path,
    sources: &UpstreamSources,
    policy: &DownloadPolicy,
) -> Result<CollectionsResponse, String> {
    let (collections, _) = load_upstream_snapshot(cache_dir, sources, policy)?;
    Ok(CollectionsResponse {
        total: collections.len() as u32,
        collections,
    })
}

pub fn fetch_upstream_icons(
    cache_dir: &Path,
    sources: &UpstreamSources,
    policy: &DownloadPolicy,
    offset: u32,
    limit: u32,
    query: Option<&str>,
    collection_id: Option<&str>,
) -> Result<CatalogResponse, String> {
    let (collections, all_items) = load_upstream_snapshot(cache_dir, sources, policy)?;
    let col_filter = collection_id
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all");
    let q = query.unwrap_or("").trim().to_lowercase();
    let tokens: Vec<&str> = q.split_whitespace().filter(|t| !t.is_empty()).collect();

    let mut filtered: Vec<IconItem> = all_items
        .into_iter()
        .filter(|item| {
            if let Some(cid) = col_filter
                && item.collection_id != cid
            {
                return false;
            }
            if tokens.is_empty() {
                return true;
            }
            let name = item.name.to_lowercase();
            let lib = item.library.as_deref().unwrap_or("").to_lowercase();
            let col = item.collection_id.to_lowercase();
            let author = item
                .author
                .as_ref()
                .map(|a| a.name.to_lowercase())
                .unwrap_or_default();
            let tags_match = |tok: &str| {
                item.tags
                    .as_ref()
                    .map(|ts| ts.iter().any(|t| t.to_lowercase().contains(tok)))
                    .unwrap_or(false)
            };
            tokens.iter().all(|tok| {
                name.contains(tok)
                    || lib.contains(tok)
                    || col.contains(tok)
                    || author.contains(tok)
                    || tags_match(tok)
            })
        })
        .collect();

    if !tokens.is_empty() {
        let primary = tokens[0];
        filtered.sort_by(|a, b| {
            let a_starts = a.name.to_lowercase().starts_with(primary);
            let b_starts = b.name.to_lowercase().starts_with(primary);
            b_starts
                .cmp(&a_starts)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
    }

    let total = filtered.len() as u32;
    let start = (offset as usize).min(filtered.len());
    let capped_limit = limit.clamp(1, 5000) as usize;
    let end = start.saturating_add(capped_limit).min(filtered.len());
    let page = filtered.drain(start..end).collect();

    Ok(CatalogResponse {
        offset,
        limit: capped_limit as u32,
        total,
        collections: Some(collections),
        items: page,
    })
}

#[cfg(feature = "tauri-shell")]
#[tauri::command(async)]
pub async fn fetch_collections(
    state: tauri::State<'_, crate::commands::undo::UndoManagerState>,
) -> Result<CollectionsResponse, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        ensure_online_providers_enabled(&svc.store)?;
        let cache_dir = svc.store.paths.cache_dir();
        fs::create_dir_all(&cache_dir).map_err(|e| format!("Failed to create cache dir: {e}"))?;
        let policy = DownloadPolicy::upstream_github_catalog();
        let sources = UpstreamSources::production();
        fetch_upstream_collections(&cache_dir, &sources, &policy)
    })
    .await
    .map_err(|e| format!("Collections task error: {e}"))?
}

#[cfg(feature = "tauri-shell")]
#[tauri::command(async)]
pub async fn fetch_icons(
    offset: u32,
    limit: u32,
    query: Option<String>,
    collection_id: Option<String>,
    state: tauri::State<'_, crate::commands::undo::UndoManagerState>,
) -> Result<CatalogResponse, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        ensure_online_providers_enabled(&svc.store)?;
        let cache_dir = svc.store.paths.cache_dir();
        fs::create_dir_all(&cache_dir).map_err(|e| format!("Failed to create cache dir: {e}"))?;
        let policy = DownloadPolicy::upstream_github_catalog();
        let sources = UpstreamSources::production();
        fetch_upstream_icons(
            &cache_dir,
            &sources,
            &policy,
            offset,
            limit,
            query.as_deref(),
            collection_id.as_deref(),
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

pub fn download_remote_ico_bytes(
    url: &str,
    policy: &DownloadPolicy,
) -> Result<(Vec<u8>, RgbaImage, u32, u32, bool), String> {
    let bytes = download_remote_bytes(url, policy)?;
    let is_ico_magic = bytes.len() >= 4 && bytes[0..4] == [0x00, 0x00, 0x01, 0x00];
    if is_ico_magic {
        let (variant_count, max_dim, rgba) = validate_ico_container(&bytes)?;
        return Ok((bytes, rgba, variant_count, max_dim, true));
    }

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
    let rgba = image::load_from_memory(&bytes)
        .map_err(|e| format!("Failed to decode remote image: {e}"))?
        .to_rgba8();
    let ico_bytes = convert_downloaded_rgba_to_ico_bytes(rgba.clone())?;
    Ok((ico_bytes, rgba, 4, 256, false))
}

pub fn download_and_convert_icon_with_dir(
    icons_dir: &Path,
    url: &str,
    policy: &DownloadPolicy,
) -> Result<String, String> {
    validate_remote_url(url, policy)?;
    fs::create_dir_all(icons_dir).map_err(|e| format!("Failed creating gallery icons dir: {e}"))?;
    let out_path = icons_dir.join(format!("lib_{:x}.ico", simple_hash(url)));
    if out_path.exists() {
        return Ok(out_path.to_string_lossy().to_string());
    }
    let (ico_bytes, _, _, _, _) = download_remote_ico_bytes(url, policy)?;
    fs::write(&out_path, ico_bytes).map_err(|e| format!("Failed writing converted ICO: {e}"))?;
    Ok(out_path.to_string_lossy().to_string())
}

#[cfg(feature = "tauri-shell")]
#[tauri::command(async)]
pub async fn download_and_convert_icon(
    url: String,
    state: tauri::State<'_, crate::commands::undo::UndoManagerState>,
) -> Result<String, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        ensure_online_providers_enabled(&svc.store)?;
        let icons_dir = svc.store.paths.gallery_icons_cache_dir();
        let policy = DownloadPolicy::upstream_github_catalog();
        download_and_convert_icon_with_dir(&icons_dir, &url, &policy)
    })
    .await
    .map_err(|e| format!("Download task error: {e}"))?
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

#[cfg(feature = "tauri-shell")]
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

#[derive(Debug, Default, Clone)]
pub struct OfflinePackCancelState(pub Arc<AtomicBool>);

impl OfflinePackCancelState {
    pub fn reset(&self) -> Arc<AtomicBool> {
        self.0.store(false, Ordering::Relaxed);
        self.0.clone()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OfflineDownloadedIcon {
    pub id: String,
    pub name: String,
    pub file_name: String,
    pub file_path: String,
    #[serde(default)]
    pub preview_data_url: Option<String>,
    #[serde(default)]
    pub author: Option<CollectionAuthor>,
    #[serde(default)]
    pub source_name: Option<String>,
    #[serde(default)]
    pub license_note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OfflineDownloadedCollection {
    pub collection_id: String,
    pub title: String,
    pub folder_path: String,
    #[serde(default)]
    pub source_name: Option<String>,
    #[serde(default)]
    pub source_url: Option<String>,
    #[serde(default)]
    pub license_note: Option<String>,
    #[serde(default)]
    pub contributors: Vec<CollectionAuthor>,
    pub downloaded_at: i64,
    pub icon_count: usize,
    pub icons: Vec<OfflineDownloadedIcon>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OfflinePackProgressPayload {
    pub collection_id: String,
    pub title: String,
    pub processed: usize,
    pub total: usize,
    pub current_icon: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OfflinePackDownloadReport {
    pub collection_id: String,
    pub title: String,
    pub folder_path: String,
    pub library_collection_id: Option<String>,
    pub downloaded_count: usize,
    pub skipped_existing_count: usize,
    pub failed_count: usize,
    pub cancelled: bool,
    pub warnings: Vec<String>,
}

pub fn sanitize_pack_folder_name(raw: &str) -> String {
    let mut cleaned = String::new();
    for ch in raw.trim().chars() {
        if matches!(ch, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || ch.is_control() {
            cleaned.push('-');
        } else {
            cleaned.push(ch);
        }
    }
    let trimmed = cleaned.trim_matches(['.', ' ', '-']).to_string();
    if trimmed.is_empty() {
        "icon-pack".to_string()
    } else {
        trimmed.chars().take(80).collect()
    }
}

fn read_registered_offline_pack_dirs(store: &crate::storage::db::StorageStore) -> Vec<PathBuf> {
    let Ok(Some(raw)) = store.get_meta("offline_pack_dirs") else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<String>>(&raw)
        .unwrap_or_default()
        .into_iter()
        .map(PathBuf::from)
        .collect()
}

fn save_registered_offline_pack_dirs(
    store: &crate::storage::db::StorageStore,
    dirs: &[PathBuf],
) -> Result<(), String> {
    let strings: Vec<String> = dirs
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    let json = serde_json::to_string(&strings)
        .map_err(|e| format!("Failed serializing offline_pack_dirs: {e}"))?;
    store.set_meta("offline_pack_dirs", &json)
}

fn register_offline_pack_dir(
    store: &crate::storage::db::StorageStore,
    dir: &Path,
) -> Result<(), String> {
    let mut dirs = read_registered_offline_pack_dirs(store);
    let key = dir.to_string_lossy().to_ascii_lowercase();
    if !dirs
        .iter()
        .any(|d| d.to_string_lossy().to_ascii_lowercase() == key)
    {
        dirs.push(dir.to_path_buf());
        save_registered_offline_pack_dirs(store, &dirs)?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn download_gallery_collection_offline_with_store<P>(
    store: &crate::storage::db::StorageStore,
    collection_id: &str,
    destination_root: Option<&Path>,
    register_in_library: bool,
    sources: &UpstreamSources,
    policy: &DownloadPolicy,
    cancel: &AtomicBool,
    mut on_progress: P,
) -> Result<OfflinePackDownloadReport, String>
where
    P: FnMut(usize, usize, &str),
{
    ensure_online_providers_enabled(store)?;
    let (collections, all_items) =
        load_upstream_snapshot(&store.paths.cache_dir(), sources, policy)?;
    let col_meta = collections
        .into_iter()
        .find(|c| c.id == collection_id)
        .ok_or_else(|| format!("Collection '{collection_id}' was not found"))?;
    let col_items: Vec<IconItem> = all_items
        .into_iter()
        .filter(|i| i.collection_id == collection_id)
        .collect();
    if col_items.is_empty() {
        return Err(format!(
            "Collection '{collection_id}' has no downloadable icons"
        ));
    }

    let root = destination_root
        .map(Path::to_path_buf)
        .unwrap_or_else(|| store.paths.offline_packs_dir());
    let category_dir = root.join(sanitize_pack_folder_name(&col_meta.title));
    fs::create_dir_all(&category_dir).map_err(|e| {
        format!(
            "Failed creating offline pack folder {}: {e}",
            category_dir.display()
        )
    })?;

    let library_collection_id = if register_in_library {
        let existing_cols = store.list_collections()?;
        if let Some(existing) = existing_cols
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(&col_meta.title))
        {
            Some(existing.id.clone())
        } else {
            let desc = col_meta
                .source_name
                .as_ref()
                .map(|s| format!("Offline pack from {s}"))
                .or_else(|| Some("Downloaded offline collection".to_string()));
            Some(
                store
                    .create_collection(&col_meta.title, desc.as_deref())?
                    .id,
            )
        }
    } else {
        None
    };

    if register_in_library {
        let _ = store.ensure_provider_registered(
            "upstream-github-gallery",
            "Upstream GitHub Icon Gallery",
            "online",
            true,
            false,
            "Mixed (CC0-1.0 / Upstream Terms; Permission Pending)",
            Some("https://github.com/icon11-community/Folder11"),
        );
    }

    let total = col_items.len();
    let mut used_filenames: HashSet<String> = HashSet::new();
    let mut offline_icons: Vec<OfflineDownloadedIcon> = Vec::new();
    let mut downloaded_count = 0usize;
    let mut skipped_existing_count = 0usize;
    let mut failed_count = 0usize;
    let mut cancelled = false;
    let mut warnings: Vec<String> = Vec::new();

    for (idx, item) in col_items.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        on_progress(idx + 1, total, &item.name);

        let Some(asset) = item
            .assets
            .iter()
            .find(|a| a.size == 256)
            .or_else(|| item.assets.first())
        else {
            failed_count += 1;
            continue;
        };

        let base_stem = sanitize_pack_folder_name(&item.name);
        let mut candidate_name = format!("{base_stem}.ico");
        let mut suffix = 2usize;
        while !used_filenames.insert(candidate_name.to_ascii_lowercase()) {
            candidate_name = format!("{base_stem}_{suffix}.ico");
            suffix += 1;
        }
        let target_path = category_dir.join(&candidate_name);

        let (ico_bytes, preview_data_url, preserved_original_ico, variant_count, max_dimension) =
            if target_path.is_file()
                && let Ok(existing_bytes) = fs::read(&target_path)
                && let Ok((vc, max_dim, rgba)) = validate_ico_container(&existing_bytes)
            {
                skipped_existing_count += 1;
                let preview = crate::commands::color_icons::encode_png_data_url(&rgba).ok();
                (existing_bytes, preview, true, vc, max_dim)
            } else {
                match download_remote_ico_bytes(&asset.url, policy) {
                    Ok((bytes, rgba, vc, max_dim, preserved)) => {
                        if let Err(err) = fs::write(&target_path, &bytes) {
                            failed_count += 1;
                            warnings
                                .push(format!("Failed writing {}: {err}", target_path.display()));
                            continue;
                        }
                        downloaded_count += 1;
                        let preview = crate::commands::color_icons::encode_png_data_url(&rgba).ok();
                        (bytes, preview, preserved, vc, max_dim)
                    }
                    Err(err) => {
                        failed_count += 1;
                        warnings.push(format!("Failed downloading {}: {err}", item.name));
                        continue;
                    }
                }
            };

        if let Some(ref lib_col_id) = library_collection_id {
            let author_name = item
                .author
                .as_ref()
                .map(|a| a.name.as_str())
                .or_else(|| col_meta.author.as_ref().map(|a| a.name.as_str()));
            let source_name = item
                .source_name
                .as_deref()
                .or(col_meta.source_name.as_deref());
            let attribution = match (author_name, source_name) {
                (Some(a), Some(s)) => Some(format!("By {a} ({s})")),
                (Some(a), None) => Some(format!("By {a}")),
                (None, Some(s)) => Some(s.to_string()),
                (None, None) => Some("Community Gallery".to_string()),
            };
            let _ = store.save_icon_to_library(crate::storage::library::SaveIconInput {
                display_name: item.name.clone(),
                ico_bytes,
                legacy_preserved_path: None,
                source_type: "online".to_string(),
                provider_id: "upstream-github-gallery".to_string(),
                source_sha256: None,
                original_filename: Some(candidate_name.clone()),
                attribution,
                preview_data_url: preview_data_url.clone(),
                variant_count,
                max_dimension,
                preserved_original_ico,
                source_format: if preserved_original_ico { "ico" } else { "png" }.to_string(),
                collection_id: Some(lib_col_id.clone()),
                skip_if_duplicate: true,
                design_json: None,
            });
        }

        offline_icons.push(OfflineDownloadedIcon {
            id: item.id.clone(),
            name: item.name.clone(),
            file_name: candidate_name,
            file_path: target_path.to_string_lossy().into_owned(),
            preview_data_url,
            author: item.author.clone(),
            source_name: item.source_name.clone(),
            license_note: item.license_note.clone(),
        });
    }

    let contributors = col_meta
        .contributors
        .clone()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| col_meta.author.iter().cloned().collect());
    let manifest = OfflineDownloadedCollection {
        collection_id: col_meta.id.clone(),
        title: col_meta.title.clone(),
        folder_path: category_dir.to_string_lossy().into_owned(),
        source_name: col_meta.source_name.clone(),
        source_url: col_meta.source_url.clone(),
        license_note: col_meta.license_note.clone(),
        contributors,
        downloaded_at: crate::storage::db::now_unix_secs(),
        icon_count: offline_icons.len(),
        icons: offline_icons,
    };
    let manifest_json = serde_json::to_string_pretty(&manifest)
        .map_err(|e| format!("Failed serializing offline pack manifest: {e}"))?;
    fs::write(category_dir.join("manifest.json"), manifest_json)
        .map_err(|e| format!("Failed writing offline pack manifest: {e}"))?;
    register_offline_pack_dir(store, &category_dir)?;

    Ok(OfflinePackDownloadReport {
        collection_id: col_meta.id,
        title: col_meta.title,
        folder_path: category_dir.to_string_lossy().into_owned(),
        library_collection_id,
        downloaded_count,
        skipped_existing_count,
        failed_count,
        cancelled,
        warnings,
    })
}

pub fn list_offline_downloaded_collections_with_store(
    store: &crate::storage::db::StorageStore,
) -> Result<Vec<OfflineDownloadedCollection>, String> {
    let mut candidate_dirs: Vec<PathBuf> = Vec::new();
    let default_root = store.paths.offline_packs_dir();
    if default_root.is_dir()
        && let Ok(entries) = fs::read_dir(&default_root)
    {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                candidate_dirs.push(p);
            }
        }
    }
    for custom_dir in read_registered_offline_pack_dirs(store) {
        if custom_dir.is_dir() {
            candidate_dirs.push(custom_dir);
        }
    }

    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut out: Vec<OfflineDownloadedCollection> = Vec::new();
    for dir in candidate_dirs {
        let manifest_path = dir.join("manifest.json");
        if !manifest_path.is_file() {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&manifest_path) else {
            continue;
        };
        let Ok(mut col) = serde_json::from_str::<OfflineDownloadedCollection>(&raw) else {
            continue;
        };
        if !seen_ids.insert(col.collection_id.clone()) {
            continue;
        }
        col.folder_path = dir.to_string_lossy().into_owned();
        for icon in &mut col.icons {
            if !Path::new(&icon.file_path).is_file() {
                let relocated = dir.join(&icon.file_name);
                if relocated.is_file() {
                    icon.file_path = relocated.to_string_lossy().into_owned();
                }
            }
        }
        col.icons.retain(|i| Path::new(&i.file_path).is_file());
        col.icon_count = col.icons.len();
        out.push(col);
    }
    out.sort_by_key(|a| a.title.to_lowercase());
    Ok(out)
}

pub fn delete_offline_downloaded_collection_with_store(
    store: &crate::storage::db::StorageStore,
    collection_id: &str,
) -> Result<(), String> {
    let cols = list_offline_downloaded_collections_with_store(store)?;
    if let Some(target) = cols.into_iter().find(|c| c.collection_id == collection_id) {
        let dir = PathBuf::from(&target.folder_path);
        let manifest = dir.join("manifest.json");
        if manifest.is_file() {
            let _ = fs::remove_dir_all(&dir);
        }
        let filtered: Vec<PathBuf> = read_registered_offline_pack_dirs(store)
            .into_iter()
            .filter(|d| {
                !d.to_string_lossy()
                    .eq_ignore_ascii_case(&target.folder_path)
            })
            .collect();
        save_registered_offline_pack_dirs(store, &filtered)?;
    }
    Ok(())
}

#[cfg(feature = "tauri-shell")]
#[tauri::command(async)]
pub async fn download_gallery_collection_offline(
    collection_id: String,
    destination_dir: Option<String>,
    register_in_library: Option<bool>,
    app: AppHandle,
    state: State<'_, crate::commands::undo::UndoManagerState>,
    cancel_state: State<'_, OfflinePackCancelState>,
) -> Result<OfflinePackDownloadReport, String> {
    let svc = state.inner().clone();
    let cancel = cancel_state.reset();
    let dest_opt = destination_dir
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let register = register_in_library.unwrap_or(true);
    let col_id_for_emit = collection_id.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let policy = DownloadPolicy::upstream_github_catalog();
        let sources = UpstreamSources::production();
        let mut last_emit = std::time::Instant::now() - Duration::from_secs(1);
        download_gallery_collection_offline_with_store(
            &svc.store,
            &collection_id,
            dest_opt.as_deref(),
            register,
            &sources,
            &policy,
            &cancel,
            |processed, total, icon_name| {
                if processed == 1 || processed == total || last_emit.elapsed().as_millis() >= 60 {
                    last_emit = std::time::Instant::now();
                    let _ = app.emit(
                        "offline-pack-progress",
                        OfflinePackProgressPayload {
                            collection_id: col_id_for_emit.clone(),
                            title: String::new(),
                            processed,
                            total,
                            current_icon: icon_name.to_string(),
                        },
                    );
                }
            },
        )
    })
    .await
    .map_err(|e| format!("Offline pack download task error: {e}"))?
}

#[cfg(feature = "tauri-shell")]
#[tauri::command]
pub fn cancel_offline_pack_download(cancel_state: State<'_, OfflinePackCancelState>) {
    cancel_state.cancel();
}

#[cfg(feature = "tauri-shell")]
#[tauri::command(async)]
pub async fn list_offline_downloaded_collections(
    state: State<'_, crate::commands::undo::UndoManagerState>,
) -> Result<Vec<OfflineDownloadedCollection>, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        list_offline_downloaded_collections_with_store(&svc.store)
    })
    .await
    .map_err(|e| format!("List offline packs task error: {e}"))?
}

#[cfg(feature = "tauri-shell")]
#[tauri::command(async)]
pub async fn delete_offline_downloaded_collection(
    collection_id: String,
    state: State<'_, crate::commands::undo::UndoManagerState>,
) -> Result<(), String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        delete_offline_downloaded_collection_with_store(&svc.store, &collection_id)
    })
    .await
    .map_err(|e| format!("Delete offline pack task error: {e}"))?
}

#[cfg(feature = "tauri-shell")]
#[tauri::command(async)]
pub async fn open_offline_pack_folder(
    collection_id: String,
    app: AppHandle,
    state: State<'_, crate::commands::undo::UndoManagerState>,
) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let svc = state.inner().clone();
    let folder_path = tauri::async_runtime::spawn_blocking(move || {
        let cols = list_offline_downloaded_collections_with_store(&svc.store)?;
        cols.into_iter()
            .find(|c| c.collection_id == collection_id)
            .map(|c| c.folder_path)
            .ok_or_else(|| "Offline pack folder was not found.".to_string())
    })
    .await
    .map_err(|e| format!("Open offline pack folder task error: {e}"))??;

    app.opener()
        .open_path(folder_path, None::<&str>)
        .map_err(|e| format!("Failed opening offline pack folder: {e}"))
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
                preview_url: None,
                author: None,
                source_name: None,
                license_note: None,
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
        // Validate strict policy rejects FolderIco endpoints cleanly
        let strict = DownloadPolicy::production_strict();
        let err = validate_remote_url("https://api.folderico.com/v1/icons/windows/win11", &strict)
            .err()
            .unwrap();
        assert!(err.contains("disabled"));
    }

    #[test]
    fn test_upstream_github_catalog_fetches_credits_dedupes_and_rejects_folderico() {
        let tmp = tempfile::tempdir().unwrap();
        let cache_dir = tmp.path().join("cache");
        let icons_dir = tmp.path().join("icons");

        let upstream_policy = DownloadPolicy::upstream_github_catalog();
        assert!(
            validate_remote_url(
                "https://api.folderico.com/v1/icons/windows/win11",
                &upstream_policy
            )
            .is_err(),
            "upstream policy must reject api.folderico.com"
        );
        assert!(
            validate_remote_url(
                "https://raw.githubusercontent.com/icon11-community/Folder-Ico/main/Folder11.json",
                &upstream_policy
            )
            .is_ok(),
            "upstream policy must allow raw.githubusercontent.com"
        );

        let mut png_bytes = Vec::new();
        {
            let img = RgbaImage::from_pixel(64, 64, Rgba([20, 140, 240, 255]));
            img.write_to(&mut Cursor::new(&mut png_bytes), image::ImageFormat::Png)
                .unwrap();
        }
        let ico_bytes =
            encode_multi_res_ico(&RgbaImage::from_pixel(256, 256, Rgba([40, 180, 90, 255])))
                .unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = stop.clone();

        let folder11_json = serde_json::json!({
            "icons": [
                {
                    "name": "3d_coat",
                    "author": "JangOetama",
                    "author_link": "https://github.com/JangOetama",
                    "url_icon": format!("http://127.0.0.1:{port}/f11/3d_coat.ico"),
                    "is_history": false,
                    "category": "design.3d",
                    "tags": ["3d", "design"]
                },
                {
                    "name": "blender_alt",
                    "author": "iop666",
                    "author_link": "https://github.com/iop666",
                    "url_icon": format!("http://127.0.0.1:{port}/f11/blender_alt.ico"),
                    "is_history": false,
                    "category": "design",
                    "tags": ["blender"]
                },
                {
                    "name": "case_dup_a",
                    "author": "729dhs",
                    "author_link": "https://github.com/icon11-community",
                    "url_icon": format!("http://127.0.0.1:{port}/f11/case_dup_a.ico"),
                    "is_history": false,
                    "category": "design",
                    "tags": []
                },
                {
                    "name": "case_dup_b",
                    "author": "729DHS",
                    "author_link": "https://github.com/icon11-community",
                    "url_icon": format!("http://127.0.0.1:{port}/f11/case_dup_b.ico"),
                    "is_history": false,
                    "category": "design",
                    "tags": []
                },
                {
                    "name": "old_dup",
                    "author": "Kossay-Zemzem",
                    "author_link": "https://github.com/Kossay-Zemzem",
                    "url_icon": format!("http://127.0.0.1:{port}/f11/old_dup.ico"),
                    "is_history": true,
                    "category": "design",
                    "tags": []
                },
                {
                    "name": "minecraft_bee",
                    "author": "dalps",
                    "author_link": "https://github.com/dalps",
                    "url_icon": format!("http://127.0.0.1:{port}/f11/minecraft_bee.ico"),
                    "is_history": false,
                    "category": "gaming.minecraft",
                    "tags": ["minecraft"]
                }
            ]
        })
        .to_string();

        let sameerasw_tree = serde_json::json!({
            "tree": [
                { "path": "ICO/8).ico", "type": "blob", "size": 1000 },
                { "path": "PNGs/8).png", "type": "blob", "size": 500 },
                { "path": "ICO/drive_icons/drive-arch.ico", "type": "blob", "size": 1000 },
                { "path": "PNGs/drive_icons/drive-arch.png", "type": "blob", "size": 500 },
                { "path": "ICO/Archive/old-icon.ico", "type": "blob", "size": 1000 }
            ]
        })
        .to_string();

        let dalps_tree = serde_json::json!({
            "tree": [
                { "path": "ico/bee.ico", "type": "blob", "size": 1000 },
                { "path": "ico/sulfur-cube.ico", "type": "blob", "size": 1000 }
            ]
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
                if req.contains("/Folder11.json") {
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        folder11_json.len(),
                        folder11_json
                    );
                    let _ = stream.write_all(resp.as_bytes());
                } else if req.contains("/sameerasw-tree") {
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        sameerasw_tree.len(),
                        sameerasw_tree
                    );
                    let _ = stream.write_all(resp.as_bytes());
                } else if req.contains("/dalps-tree") {
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        dalps_tree.len(),
                        dalps_tree
                    );
                    let _ = stream.write_all(resp.as_bytes());
                } else if req.contains(".ico") {
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: image/x-icon\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        ico_bytes.len()
                    );
                    let _ = stream.write_all(hdr.as_bytes());
                    let _ = stream.write_all(&ico_bytes);
                } else if req.contains(".png") {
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
        let sources = UpstreamSources {
            folder11_index_url: format!("http://127.0.0.1:{port}/Folder11.json"),
            sameerasw_tree_url: format!("http://127.0.0.1:{port}/sameerasw-tree"),
            sameerasw_raw_base: format!("http://127.0.0.1:{port}/sameerasw"),
            dalps_tree_url: format!("http://127.0.0.1:{port}/dalps-tree"),
            dalps_raw_base: format!("http://127.0.0.1:{port}/dalps"),
        };

        let cols = fetch_upstream_collections(&cache_dir, &sources, &policy).unwrap();
        assert_eq!(cols.total, 4);
        let design = cols
            .collections
            .iter()
            .find(|c| c.id == "folder11-design")
            .unwrap();
        assert_eq!(design.icon_count, Some(4));
        assert_eq!(design.contributors.as_ref().unwrap().len(), 3);
        assert_eq!(
            design.source_url.as_deref(),
            Some("https://github.com/icon11-community/Folder11")
        );
        let sw_folders = cols
            .collections
            .iter()
            .find(|c| c.id == "sameerasw-folders")
            .unwrap();
        assert_eq!(
            sw_folders.license_note.as_deref(),
            Some("CC0-1.0 (sameerasw & contributors)")
        );
        assert!(
            sw_folders
                .contributors
                .as_ref()
                .unwrap()
                .iter()
                .any(|c| c.url.as_deref() == Some("https://www.sameerasw.com/icons/categories")),
            "sameerasw credits should link to sameerasw.com"
        );

        let cat = fetch_upstream_icons(&cache_dir, &sources, &policy, 0, 100, None, None).unwrap();
        assert_eq!(cat.total, 8);
        assert!(
            cat.items.iter().any(|i| {
                i.assets[0].url.contains("8%29.ico")
                    && i.preview_url.as_deref().unwrap_or("").contains("8%29.png")
            }),
            "special characters in sameerasw paths must be percent-encoded"
        );
        assert!(
            cat.items
                .iter()
                .all(|i| !i.name.to_lowercase().contains("old")),
            "history and Archive icons must be excluded"
        );

        let minecraft_items = fetch_upstream_icons(
            &cache_dir,
            &sources,
            &policy,
            0,
            100,
            Some("sulfur"),
            Some("dalps-minecraft11"),
        )
        .unwrap();
        assert_eq!(minecraft_items.total, 1);
        assert_eq!(
            minecraft_items.items[0]
                .author
                .as_ref()
                .map(|a| a.name.as_str()),
            Some("dalps")
        );

        let ico_path = download_and_convert_icon_with_dir(
            &icons_dir,
            &minecraft_items.items[0].assets[0].url,
            &policy,
        )
        .unwrap();
        assert!(std::path::Path::new(&ico_path).is_file());

        stop.store(true, Ordering::Relaxed);
        let _ = std::net::TcpStream::connect(("127.0.0.1", port));
        let _ = srv.join();
    }

    #[test]
    fn test_download_gallery_collection_offline_categorizes_folder_and_lists_offline() {
        use crate::storage::db::StorageStore;
        use crate::storage::paths::AppPaths;

        let tmp = tempfile::tempdir().unwrap();
        let store = StorageStore::open(AppPaths::with_roots(
            tmp.path().join("data"),
            tmp.path().join("legacy"),
        ))
        .unwrap();
        let mut settings = store.get_library_settings().unwrap();
        settings.disable_all_online_providers = false;
        store.save_library_settings(&settings).unwrap();

        let ico_bytes =
            encode_multi_res_ico(&RgbaImage::from_pixel(256, 256, Rgba([40, 120, 220, 255])))
                .unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = stop.clone();

        let folder11_json = serde_json::json!({
            "icons": [
                {
                    "name": "3d_coat",
                    "author": "JangOetama",
                    "author_link": "https://github.com/JangOetama",
                    "url_icon": format!("http://127.0.0.1:{port}/f11/3d_coat.ico"),
                    "is_history": false,
                    "category": "design.3d",
                    "tags": ["3d"]
                },
                {
                    "name": "blender_alt",
                    "author": "iop666",
                    "author_link": "https://github.com/iop666",
                    "url_icon": format!("http://127.0.0.1:{port}/f11/blender_alt.ico"),
                    "is_history": false,
                    "category": "design",
                    "tags": ["blender"]
                }
            ]
        })
        .to_string();

        let empty_tree = serde_json::json!({ "tree": [] }).to_string();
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
                if req.contains("/Folder11.json") {
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        folder11_json.len(),
                        folder11_json
                    );
                    let _ = stream.write_all(resp.as_bytes());
                } else if req.contains("-tree") {
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        empty_tree.len(),
                        empty_tree
                    );
                    let _ = stream.write_all(resp.as_bytes());
                } else if req.contains(".ico") {
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: image/x-icon\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        ico_bytes.len()
                    );
                    let _ = stream.write_all(hdr.as_bytes());
                    let _ = stream.write_all(&ico_bytes);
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
        let sources = UpstreamSources {
            folder11_index_url: format!("http://127.0.0.1:{port}/Folder11.json"),
            sameerasw_tree_url: format!("http://127.0.0.1:{port}/sameerasw-tree"),
            sameerasw_raw_base: format!("http://127.0.0.1:{port}/sameerasw"),
            dalps_tree_url: format!("http://127.0.0.1:{port}/dalps-tree"),
            dalps_raw_base: format!("http://127.0.0.1:{port}/dalps"),
        };

        let report = download_gallery_collection_offline_with_store(
            &store,
            "folder11-design",
            None,
            true,
            &sources,
            &policy,
            &AtomicBool::new(false),
            |_, _, _| {},
        )
        .unwrap();

        stop.store(true, Ordering::Relaxed);
        let _ = std::net::TcpStream::connect(("127.0.0.1", port));
        let _ = srv.join();

        assert_eq!(report.downloaded_count, 2);
        assert!(Path::new(&report.folder_path).is_dir());
        assert!(
            Path::new(&report.folder_path)
                .join("manifest.json")
                .is_file()
        );
        assert!(report.library_collection_id.is_some());

        // Turn Offline Lock back ON and verify offline downloaded collections remain readable
        settings.disable_all_online_providers = true;
        store.save_library_settings(&settings).unwrap();

        let offline_cols = list_offline_downloaded_collections_with_store(&store).unwrap();
        assert_eq!(offline_cols.len(), 1);
        assert_eq!(offline_cols[0].collection_id, "folder11-design");
        assert_eq!(offline_cols[0].icons.len(), 2);
        assert!(Path::new(&offline_cols[0].icons[0].file_path).is_file());
    }
}
