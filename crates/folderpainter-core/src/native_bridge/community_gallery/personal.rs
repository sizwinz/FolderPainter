//! Explicit personal test mode for two legacy community catalogs.
//! A pinned index/tree is metadata, not artwork clearance. Artwork requires
//! a deliberate selection or explicit source- and viewport-scoped consent.

mod cache;

use super::{ThumbnailFailure, check_local_directory, tile_thumbnail};
use crate::{
    commands::{
        color_icons::encode_png_data_url,
        icon_convert::{PreparedIco, normalize_and_validate_ico},
        icon_library::{
            DownloadPolicy, format_category_title, humanize_label, validate_remote_url,
        },
        packs::{PERSONAL_COMMUNITY_SOURCE, personal_no_export_key},
    },
    native_bridge::NativeBridge,
    shell::attributes::is_reparse_point_or_symlink,
    storage::{
        design::compute_file_sha256,
        library::{LibraryIconView, LibraryQuery, SaveIconInput, sha256_hex},
        paths::AppPaths,
    },
};
use image::RgbaImage;
use ring::digest::{Context, SHA1_FOR_LEGACY_USE_ONLY};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    time::Duration,
};

const RAW: &str = "raw.githubusercontent.com";
const API: &str = "api.github.com";
const MAX_METADATA: u64 = 4 * 1024 * 1024;
const MAX_ICO: u64 = 1024 * 1024;
const MAX_ENTRIES: usize = 5_000;
const VISIBLE_CONSENT: &str = ":visible-preview-v1";
const NEARBY_CONSENT: &str = ":next-row-preview-v2";

/// Eligibility comes from the live grid, not an item index or a search result.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PreviewRegion {
    Visible,
    FollowingRow,
}

const FOLDER11_INDEX_SIZE: u64 = 1_308_613;
const FOLDER11_INDEX_BLOB: &str = "aa142bd0b55060bef31cb3f984bcabc59011f0d6";

/// Access in the isolated lab is controlled per source and pinned revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PersonalAccess {
    pub opted_in: bool,
    pub automatic_previews: bool,
    pub nearby_previews: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub enum Provider {
    Folder11,
    Minecraft11,
}

impl Provider {
    pub const ALL: [Self; 2] = [Self::Folder11, Self::Minecraft11];

    pub fn label(self) -> &'static str {
        match self {
            Self::Folder11 => "Folder11",
            Self::Minecraft11 => "Minecraft11",
        }
    }

    pub fn notice(self) -> &'static str {
        match self {
            Self::Folder11 => {
                "Fetched directly from GitHub (not bundled). Upstream states personal use; redistribution permission is not established."
            }
            Self::Minecraft11 => {
                "Fetched directly from GitHub (not bundled). Upstream CC0 notice does not clear Mojang underlying artwork; no redistribution permission is implied."
            }
        }
    }

    pub fn source_url(self) -> &'static str {
        match self {
            Self::Folder11 => "https://github.com/icon11-community/Folder11",
            Self::Minecraft11 => "https://github.com/dalps/minecraft11",
        }
    }

    pub fn revision(self) -> &'static str {
        match self {
            Self::Folder11 => "cfcf32794c8273dcebb8ecfe331257e5c64ff25e",
            Self::Minecraft11 => "f3bc647c7e78d55902d2638539691d8c6ea54874",
        }
    }

    fn repo(self) -> &'static str {
        match self {
            Self::Folder11 => "icon11-community/Folder-Ico",
            Self::Minecraft11 => "dalps/minecraft11",
        }
    }

    fn tree_id(self) -> &'static str {
        match self {
            Self::Folder11 => "77e5da48241bfd43fa600d9b82bfbf5869c44a5a",
            Self::Minecraft11 => "db77f2818a7eb1430736bf78662a4c4ddd0c89ba",
        }
    }

    fn consent_key(self) -> &'static str {
        match self {
            Self::Folder11 => "personal_community_folder11_v1",
            Self::Minecraft11 => "personal_community_minecraft11_v1",
        }
    }

    fn provider_id(self) -> &'static str {
        match self {
            Self::Folder11 => "community-personal:folder11",
            Self::Minecraft11 => "community-personal:minecraft11",
        }
    }

    fn tree_url(self) -> String {
        format!(
            "https://{API}/repos/{}/git/trees/{}?recursive=1",
            self.repo(),
            self.tree_id()
        )
    }

    fn raw_url(self, path: &str) -> Result<String, String> {
        url_with_path(RAW, &[self.repo(), self.revision(), path])
    }
}

/// Neither raw asset URLs nor expected hash/size are writable by callers.
#[derive(Clone, Debug)]
pub struct PersonalItem {
    provider: Provider,
    path: String,
    name: String,
    category: String,
    author: String,
    tags: Vec<String>,
    size: u64,
    git_blob: String,
}

impl PersonalItem {
    pub fn provider(&self) -> Provider {
        self.provider
    }
    pub fn id(&self) -> &str {
        &self.path
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn category(&self) -> &str {
        &self.category
    }
    pub fn author(&self) -> &str {
        &self.author
    }
    pub fn tags(&self) -> &[String] {
        &self.tags
    }
    pub fn byte_size(&self) -> u64 {
        self.size
    }

    pub fn exact_source_url(&self) -> String {
        // Every namespace and relative path in this token was validated.
        url_with_path(
            "github.com",
            &[
                self.provider.repo(),
                "blob",
                self.provider.revision(),
                &self.path,
            ],
        )
        .expect("the pinned personal gallery URL has a known GitHub base")
    }
}

#[derive(Clone, Debug)]
pub struct PersonalCatalog {
    pub provider: Provider,
    pub items: Vec<PersonalItem>,
}

pub struct PersonalPreview {
    item: PersonalItem,
    lab_root: PathBuf,
    ico: Vec<u8>,
    rgba: RgbaImage,
    variant_count: u32,
    max_dimension: u32,
}

impl std::fmt::Debug for PersonalPreview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PersonalPreview")
            .field("provider", &self.item.provider)
            .field("item", &self.item.path)
            .finish_non_exhaustive()
    }
}

impl PersonalPreview {
    pub fn item(&self) -> &PersonalItem {
        &self.item
    }
    pub fn pixels(&self) -> &RgbaImage {
        &self.rgba
    }
}

#[derive(Deserialize)]
struct Tree {
    sha: String,
    truncated: bool,
    tree: Vec<TreeEntry>,
}

#[derive(Deserialize)]
struct TreeEntry {
    path: String,
    #[serde(rename = "type")]
    kind: String,
    mode: String,
    size: Option<u64>,
    sha: String,
}

#[derive(Deserialize)]
struct Folder11 {
    icons: Vec<Folder11Icon>,
}

#[derive(Deserialize)]
struct Folder11Icon {
    name: String,
    url_icon: String,
    #[serde(default)]
    is_history: bool,
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    tags: Option<Vec<String>>,
}

fn hex40(value: &str) -> bool {
    value.len() == 40
        && value
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn valid_ico_path(path: &str) -> bool {
    path.strip_prefix("ico/").is_some_and(|name| {
        name.len() <= 180
            && name
                .strip_suffix(".ico")
                .is_some_and(|stem| !stem.trim().is_empty() && !stem.starts_with('.'))
            && !name.ends_with(['.', ' '])
            && name
                .chars()
                .all(|c| !c.is_control() && !matches!(c, '/' | '\\' | '?' | '#' | '%' | ':' | '\0'))
    })
}

fn decode_percent_path(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let digit = |j: usize| char::from(*bytes.get(j)?).to_digit(16).map(|n| n as u8);
            out.push((digit(i + 1)? << 4) | digit(i + 2)?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn url_with_path(host: &str, segments: &[&str]) -> Result<String, String> {
    let mut url = url::Url::parse(&format!("https://{host}/")).map_err(|e| e.to_string())?;
    {
        let mut parts = url
            .path_segments_mut()
            .map_err(|()| "Invalid GitHub URL base".to_string())?;
        parts.pop_if_empty();
        for segment in segments.iter().flat_map(|part| part.split('/')) {
            parts.push(segment);
        }
    }
    Ok(url.into())
}

fn asset_tree(provider: Provider, raw: &[u8]) -> Result<HashMap<String, (u64, String)>, String> {
    if raw.len() as u64 > MAX_METADATA {
        return Err("The pinned GitHub tree exceeds the catalog limit.".into());
    }
    let tree: Tree =
        serde_json::from_slice(raw).map_err(|e| format!("Unreadable GitHub tree: {e}"))?;
    if tree.sha != provider.tree_id() || tree.truncated || tree.tree.len() > MAX_ENTRIES {
        return Err("The GitHub tree is incomplete or not the pinned source.".into());
    }
    let mut out = HashMap::new();
    for entry in tree.tree {
        if entry.kind != "blob"
            || !matches!(entry.mode.as_str(), "100644" | "100755")
            || !valid_ico_path(&entry.path)
            || !hex40(&entry.sha)
        {
            continue;
        }
        let Some(size) = entry.size.filter(|n| *n > 0 && *n <= MAX_ICO) else {
            continue;
        };
        if out.insert(entry.path, (size, entry.sha)).is_some() {
            return Err("The pinned tree has duplicate icon paths.".into());
        }
    }
    Ok(out)
}

fn clean_label(raw: &str, fallback: &str) -> String {
    let bounded = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(160)
        .collect::<String>();
    if bounded.trim().is_empty() {
        fallback.to_owned()
    } else {
        bounded
    }
}

fn folder11_category(input: Option<&str>) -> String {
    let Some(category) = input.and_then(|category| category.split('.').next()) else {
        return "General Folders".into();
    };
    let cleaned = category
        .to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    if cleaned.is_empty() {
        "General Folders".into()
    } else {
        clean_label(&format_category_title(&cleaned), "General Folders")
    }
}

fn folder11_items(
    icons: Folder11,
    tree: &HashMap<String, (u64, String)>,
) -> Result<Vec<PersonalItem>, String> {
    if icons.icons.len() > MAX_ENTRIES {
        return Err("The Folder11 index exceeds the catalog limit.".into());
    }
    let prefix = "https://raw.githubusercontent.com/icon11-community/Folder-Ico/main/";
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for row in icons.icons {
        let author = clean_label(
            row.author.as_deref().unwrap_or_default(),
            "icon11-community",
        );
        if row.is_history || author.eq_ignore_ascii_case("dalps") {
            continue;
        }
        // Extract a candidate path, never reuse the mutable upstream URL.
        let Some(path) = row
            .url_icon
            .strip_prefix(prefix)
            .and_then(decode_percent_path)
            .filter(|path| valid_ico_path(path))
        else {
            continue;
        };
        let Some((size, blob)) = tree.get(&path) else {
            continue;
        };
        if !seen.insert(path.clone()) {
            continue;
        }
        result.push(PersonalItem {
            name: clean_label(&humanize_label(&row.name), "Folder icon"),
            category: folder11_category(row.category.as_deref()),
            tags: row
                .tags
                .unwrap_or_default()
                .iter()
                .take(24)
                .map(|tag| clean_label(tag, ""))
                .filter(|tag| !tag.is_empty())
                .collect(),
            author,
            provider: Provider::Folder11,
            path,
            size: *size,
            git_blob: blob.clone(),
        });
    }
    Ok(result)
}

fn git_blob_sha(bytes: &[u8]) -> String {
    // SHA-1 here is the Git blob identifier in the pinned GitHub tree. It is
    // not the app's signature mechanism or the saved library's SHA-256.
    let mut hash = Context::new(&SHA1_FOR_LEGACY_USE_ONLY);
    hash.update(format!("blob {}\0", bytes.len()).as_bytes());
    hash.update(bytes);
    hash.finish()
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn direct_github(url: &str, host: &'static str, max: u64) -> Result<Vec<u8>, String> {
    let policy = DownloadPolicy {
        require_https: true,
        block_private_ips: true,
        allowed_hosts: vec![host.into()],
        max_redirects: 0,
        max_bytes: max,
        timeout: Duration::from_secs(10),
    };
    let url = validate_remote_url(url, &policy)?;
    static AGENT: std::sync::LazyLock<ureq::Agent> = std::sync::LazyLock::new(|| {
        ureq::Agent::new_with_config(
            ureq::config::Config::builder()
                .timeout_global(Some(Duration::from_secs(10)))
                .timeout_connect(Some(Duration::from_secs(3)))
                .proxy(None)
                .max_redirects(0)
                .max_redirects_will_error(true)
                .http_status_as_error(true)
                .build(),
        )
    });
    let mut response = AGENT
        .get(url.as_str())
        .header("User-Agent", "FolderPainter personal community test")
        .call()
        .map_err(|e| format!("Direct GitHub request failed: {e}"))?;
    if response.status().as_u16() != 200 {
        return Err(format!("GitHub returned HTTP {}", response.status()));
    }
    let bytes = response
        .body_mut()
        .with_config()
        .limit(max + 1)
        .read_to_vec()
        .map_err(|e| format!("Couldn’t read the bounded GitHub response: {e}"))?;
    if bytes.len() as u64 > max {
        return Err("GitHub response exceeds the approved size limit.".into());
    }
    Ok(bytes)
}

fn metadata_catalog(
    provider: Provider,
    fetch: impl Fn(&str, &'static str, u64) -> Result<Vec<u8>, String>,
) -> Result<PersonalCatalog, String> {
    metadata_catalog_at(provider, (FOLDER11_INDEX_SIZE, FOLDER11_INDEX_BLOB), fetch)
}

fn metadata_catalog_at(
    provider: Provider,
    folder11_index_pin: (u64, &str),
    fetch: impl Fn(&str, &'static str, u64) -> Result<Vec<u8>, String>,
) -> Result<PersonalCatalog, String> {
    let tree = asset_tree(provider, &fetch(&provider.tree_url(), API, MAX_METADATA)?)?;
    let mut items = match provider {
        Provider::Folder11 => {
            let (size, git_blob) = folder11_index_pin;
            let raw = fetch(&provider.raw_url("Folder11.json")?, RAW, size)?;
            if raw.len() as u64 != size || git_blob_sha(&raw) != git_blob {
                return Err("Folder11 metadata doesn’t match its pinned index.".into());
            }
            folder11_items(
                serde_json::from_slice(&raw)
                    .map_err(|e| format!("Unreadable Folder11 metadata: {e}"))?,
                &tree,
            )?
        }
        Provider::Minecraft11 => tree
            .into_iter()
            .map(|(path, (size, git_blob))| {
                let name = humanize_label(path.trim_start_matches("ico/").trim_end_matches(".ico"));
                PersonalItem {
                    provider,
                    path,
                    name,
                    category: "Minecraft".into(),
                    author: "Federico Dal Pio Luogo (dalps)".into(),
                    tags: vec!["minecraft".into(), "dalps".into()],
                    size,
                    git_blob,
                }
            })
            .collect(),
    };
    items.sort_by_cached_key(|item| {
        (
            item.category.to_lowercase(),
            item.name.to_lowercase(),
            item.path.clone(),
        )
    });
    if items.is_empty() {
        return Err("The pinned Community catalog has no compatible file entries.".into());
    }
    Ok(PersonalCatalog { provider, items })
}

pub(in crate::native_bridge) fn isolated_preview_paths(
    mut paths: AppPaths,
) -> Result<AppPaths, String> {
    let root = paths.data_root.join("personal-community-lab");
    check_local_directory(&root)?;
    paths.data_root = root.clone();
    paths.legacy_root = root.join("legacy");
    paths.portable_ini_path = paths.portable_ini_path.map(|_| root.join("portable.ini"));
    Ok(paths)
}

type PersonalArtwork = (Vec<u8>, (u32, u32, RgbaImage));

fn normalize_personal_ico(item: &PersonalItem, ico: &[u8]) -> Result<PreparedIco, String> {
    if ico.len() as u64 != item.size || git_blob_sha(ico) != item.git_blob {
        return Err(
            "The selected icon doesn't match the pinned Git blob. Nothing was saved.".into(),
        );
    }
    let prepared = normalize_and_validate_ico(ico)?;
    let (width, height) = prepared.preview.dimensions();
    if width == 0 || height == 0 || width > 256 || height > 256 || prepared.max_dimension > 256 {
        return Err("This upstream ICO exceeds the personal-preview image limit.".into());
    }
    Ok(prepared)
}

#[cfg(test)]
fn check_ico(item: &PersonalItem, ico: &[u8]) -> Result<(u32, u32, RgbaImage), String> {
    normalize_personal_ico(item, ico).map(|p| (p.variant_count, p.max_dimension, p.preview))
}

impl NativeBridge {
    fn check_personal_lab(&self) -> Result<(), String> {
        if !self.personal_community_lab {
            return Err("Personal community sources are only available in the separate test preview profile.".into());
        }
        check_local_directory(&self.store().paths.data_root)
    }

    pub fn personal_community_access(&self, provider: Provider) -> Result<PersonalAccess, String> {
        self.check_personal_lab()?;
        let consent = self.store().get_meta(provider.consent_key())?;
        let nearby_previews = consent
            .as_deref()
            .and_then(|value| value.strip_suffix(NEARBY_CONSENT))
            == Some(provider.revision());
        let automatic_previews = nearby_previews
            || consent
                .as_deref()
                .and_then(|value| value.strip_suffix(VISIBLE_CONSENT))
                == Some(provider.revision());
        Ok(PersonalAccess {
            opted_in: automatic_previews || consent.as_deref() == Some(provider.revision()),
            automatic_previews,
            nearby_previews,
        })
    }

    pub fn set_personal_community_enabled(
        &self,
        provider: Provider,
        enabled: bool,
    ) -> Result<PersonalAccess, String> {
        self.set_personal_community_mode(provider, enabled, false)
    }

    /// The old revision-only consent remains manual. The automatic mode is a
    /// separate affirmative choice, persisted atomically with source consent.
    pub fn set_personal_community_mode(
        &self,
        provider: Provider,
        enabled: bool,
        automatic_previews: bool,
    ) -> Result<PersonalAccess, String> {
        let _guard = self.lock()?;
        self.check_personal_lab()?;
        let value = match (enabled, automatic_previews) {
            (true, true) => format!("{}{}", provider.revision(), NEARBY_CONSENT),
            (true, false) => provider.revision().into(),
            (false, _) => String::new(),
        };
        self.store().set_meta(provider.consent_key(), &value)?;
        self.personal_community_access(provider)
    }

    fn require_personal_source(&self, provider: Provider) -> Result<PersonalAccess, String> {
        let access = self.personal_community_access(provider)?;
        if !access.opted_in {
            return Err(format!(
                "Review the personal-use notice and enable {} first.",
                provider.label()
            ));
        }
        Ok(access)
    }

    fn require_personal_network(&self, provider: Provider) -> Result<(), String> {
        self.require_personal_source(provider)?;
        if self.store().get_library_settings()?.hide_online_collections {
            return Err(
                "Online collections are hidden. Available cached icons can still be used.".into(),
            );
        }
        Ok(())
    }

    pub fn load_personal_catalog(&self, provider: Provider) -> Result<PersonalCatalog, String> {
        self.load_personal_catalog_with(provider, direct_github)
    }

    fn load_personal_catalog_with(
        &self,
        provider: Provider,
        fetch: impl Fn(&str, &'static str, u64) -> Result<Vec<u8>, String>,
    ) -> Result<PersonalCatalog, String> {
        self.require_personal_source(provider)?;
        if let Some(catalog) = cache::read_catalog(self.store(), provider) {
            self.require_personal_source(provider)?;
            return Ok(catalog);
        }
        // Only pinned metadata here. Recheck settings before each request in
        // case the personal source is revoked by another instance.
        let catalog = metadata_catalog(provider, |url, host, max| {
            self.require_personal_network(provider)?;
            fetch(url, host, max)
        })?;
        self.require_personal_network(provider)?;
        cache::write_catalog(self.store(), &catalog, || {
            self.require_personal_network(provider)
        })
        .ok();
        Ok(catalog)
    }

    pub fn prepare_personal_icon(&self, item: &PersonalItem) -> Result<PersonalPreview, String> {
        self.prepare_personal_icon_with(item, direct_github)
    }

    fn prepare_personal_icon_with(
        &self,
        item: &PersonalItem,
        fetch: impl FnOnce(&str, &'static str, u64) -> Result<Vec<u8>, String>,
    ) -> Result<PersonalPreview, String> {
        let (ico, (variant_count, max_dimension, rgba)) =
            self.read_personal_artwork(item, false, || Some(PreviewRegion::Visible), fetch)?;
        Ok(PersonalPreview {
            item: item.clone(),
            lab_root: self.store().paths.data_root.clone(),
            ico,
            rgba,
            variant_count,
            max_dimension,
        })
    }

    /// Never stages an icon or writes to My Icons. A worker's permitted
    /// region changes as the viewport moves; recheck it at every boundary.
    pub fn personal_thumbnail(
        &self,
        item: &PersonalItem,
        region: impl Fn() -> Option<PreviewRegion>,
    ) -> Result<RgbaImage, ThumbnailFailure> {
        self.scoped_thumbnail_with(item, region, direct_github)
    }

    #[cfg(test)]
    fn personal_thumbnail_with(
        &self,
        item: &PersonalItem,
        visible: impl Fn() -> bool,
        fetch: impl FnOnce(&str, &'static str, u64) -> Result<Vec<u8>, String>,
    ) -> Result<RgbaImage, ThumbnailFailure> {
        self.scoped_thumbnail_with(item, || visible().then_some(PreviewRegion::Visible), fetch)
    }

    fn scoped_thumbnail_with(
        &self,
        item: &PersonalItem,
        region: impl Fn() -> Option<PreviewRegion>,
        fetch: impl FnOnce(&str, &'static str, u64) -> Result<Vec<u8>, String>,
    ) -> Result<RgbaImage, ThumbnailFailure> {
        let mut transport_failed = false;
        self.read_personal_artwork(item, true, region, |url, host, max| {
            fetch(url, host, max).inspect_err(|_| transport_failed = true)
        })
        .map(|(_, (_, _, image))| tile_thumbnail(image))
        .map_err(|_| {
            if transport_failed {
                ThumbnailFailure::Transport
            } else {
                ThumbnailFailure::Unavailable
            }
        })
    }

    fn read_personal_artwork(
        &self,
        item: &PersonalItem,
        automatic: bool,
        region: impl Fn() -> Option<PreviewRegion>,
        fetch: impl FnOnce(&str, &'static str, u64) -> Result<Vec<u8>, String>,
    ) -> Result<PersonalArtwork, String> {
        // Serialize at most matching cache stripes and never hold the app's
        // write lock while waiting on HTTP, so navigation and revoke stay live.
        static STRIPES: [std::sync::Mutex<()>; 64] = [const { std::sync::Mutex::new(()) }; 64];
        let slot = cache::slot(item)?;
        let _cache_guard = STRIPES[slot % STRIPES.len()]
            .lock()
            .map_err(|_| "The personal preview cache is unavailable.")?;
        let permission = || {
            let position = region().ok_or("This tile is outside the preview window.")?;
            let access = self.require_personal_source(item.provider)?;
            if position == PreviewRegion::FollowingRow && !access.nearby_previews {
                return Err("Nearby previews are not enabled for this source.".into());
            }
            Ok::<_, String>(access)
        };
        permission()?;
        if let Some(ico) = cache::read_icon(self.store(), item) {
            let prepared = normalize_personal_ico(item, &ico)?;
            permission()?;
            return Ok((
                prepared.replacement.unwrap_or(ico),
                (
                    prepared.variant_count,
                    prepared.max_dimension,
                    prepared.preview,
                ),
            ));
        }
        let network_allowed = || {
            if automatic && !permission()?.automatic_previews {
                return Err("Enable automatic previews for this personal source first.".into());
            }
            self.require_personal_network(item.provider)?;
            permission()?;
            Ok::<_, String>(())
        };
        network_allowed()?;
        let ico = fetch(&item.provider.raw_url(&item.path)?, RAW, item.size)?;
        let prepared = normalize_personal_ico(item, &ico)?;
        network_allowed()?;
        // Cache the raw pinned bytes so Git blob verification succeeds offline.
        cache::write_icon(self.store(), item, &ico, network_allowed).ok();
        network_allowed()?;
        Ok((
            prepared.replacement.unwrap_or(ico),
            (
                prepared.variant_count,
                prepared.max_dimension,
                prepared.preview,
            ),
        ))
    }

    /// Apply exactly one already-verified, user-selected preview. No download
    /// or library row is created. The standard reviewed batch owns all writes
    /// to destination folders and supplies the normal Undo/Redo history.
    pub fn apply_personal_icon(
        &self,
        folder: &Path,
        preview: &PersonalPreview,
        recursive: bool,
        portable: bool,
    ) -> Result<crate::commands::undo::BatchOperationResult, String> {
        let Some(roots) = self
            .reviewed_scope
            .as_ref()
            .and_then(|r| r.roots.as_deref())
        else {
            return Err("Review the selected folders before applying personal artwork.".into());
        };
        for root in roots {
            check_local_directory(root).map_err(
                |_| "Choose a local folder without linked ancestors for personal artwork.",
            )?;
        }
        self.mutate(folder, recursive, portable, || {
            self.require_same_personal_preview(preview)?;
            let item = preview.item();
            let store = self.store();
            let sha = sha256_hex(&preview.ico);
            // Persist both provenance and the export restriction BEFORE making
            // the bytes available on disk; identical aliases are still blocked.
            let credit = serde_json::json!({
                "provider":item.provider.provider_id(), "revision":item.provider.revision(),
                "source":item.exact_source_url(), "author":item.author(),
                "notice":item.provider.notice(), "sha256":sha, "gitBlob":item.git_blob
            });
            store.set_meta(&personal_no_export_key(&sha), "1")?;
            store.set_meta(
                &format!(
                    "personal_applied_credit_v1:{}:{sha}",
                    item.provider.provider_id()
                ),
                &credit.to_string(),
            )?;
            // Not scanned as legacy/library artwork. Keep durable bytes here:
            // non-portable Explorer assignments and Redo outlive the UI.
            let directory = store.paths.data_root.join("personal-applied");
            check_local_directory(&directory)?;
            let icon = crate::native_bridge::persist_ico(&directory, &preview.ico)?;
            Ok(Some(crate::native_bridge::ApplyIcon {
                path: crate::native_bridge::path_text(&icon)?.to_owned(),
                document: None,
                library_id: None,
            }))
        })
    }

    fn require_same_personal_preview(&self, preview: &PersonalPreview) -> Result<(), String> {
        let access = self.personal_community_access(preview.item.provider)?;
        if !access.opted_in || preview.lab_root != self.store().paths.data_root {
            return Err(
                "Enable this source in the same personal test profile before using this preview."
                    .into(),
            );
        }
        Ok(())
    }

    /// Save exactly the previewed bytes locally. No retry/download, cache
    /// collection, pack import/export or folder operation is implicit.
    pub fn save_personal_icon(&self, preview: &PersonalPreview) -> Result<LibraryIconView, String> {
        let _guard = self.lock()?;
        self.require_same_personal_preview(preview)?;
        let source = preview.item.provider;
        let store = self.store();
        let sha = sha256_hex(&preview.ico);
        let asset_dir = store.paths.library_assets_dir();
        check_local_directory(&asset_dir)?;
        let expected = asset_dir.join(format!("{}.ico", &sha[..24]));
        let existing: Option<(String, bool)> = store
            .connect()?
            .query_row(
                "SELECT file_path, is_legacy_preserved FROM icon_assets WHERE sha256 = ?1",
                [&sha],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|e| format!("Couldn’t verify the saved personal icon: {e}"))?;
        if existing.is_some_and(|(path, legacy)| legacy || Path::new(&path) != expected) {
            return Err(
                "A legacy or external asset already uses these bytes. It was left unchanged."
                    .into(),
            );
        }
        if is_reparse_point_or_symlink(&expected)
            || (expected.exists()
                && (!expected.is_file() || compute_file_sha256(&expected)? != sha))
        {
            return Err(
                "An existing personal library file has changed. It was left unchanged.".into(),
            );
        }

        // Persistent asset marker also blocks byte-identical aliases within
        // this library, even if a user later removes the personal icon row.
        store.set_meta(&personal_no_export_key(&sha), "1")?;
        let attribution = format!(
            "{} · {} · {} · {}",
            preview.item.author(),
            source.label(),
            preview.item.exact_source_url(),
            source.notice()
        );
        if let Some(icon) = store
            .query_library_icons(&LibraryQuery {
                provider_id: Some(source.provider_id().into()),
                ..Default::default()
            })?
            .into_iter()
            .find(|icon| {
                icon.sha256 == sha
                    && icon.file_exists
                    && icon.attribution.as_deref() == Some(attribution.as_str())
            })
        {
            return Ok(icon);
        }
        store.ensure_provider_registered(
            source.provider_id(),
            source.label(),
            "personal_test",
            true,
            false,
            source.notice(),
            Some(preview.item.author()),
        )?;
        let saved = store.save_icon_to_library(SaveIconInput {
            display_name: preview.item.name.clone(),
            ico_bytes: preview.ico.clone(),
            source_type: PERSONAL_COMMUNITY_SOURCE.into(),
            provider_id: source.provider_id().into(),
            source_sha256: Some(sha),
            original_filename: preview.item.path.rsplit('/').next().map(str::to_owned),
            attribution: Some(attribution),
            preview_data_url: Some(encode_png_data_url(&preview.rgba)?),
            variant_count: preview.variant_count,
            max_dimension: preview.max_dimension,
            preserved_original_ico: true,
            source_format: "ico".into(),
            skip_if_duplicate: false,
            ..Default::default()
        })?;
        Ok(saved.icon)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        commands::{
            color_icons::encode_multi_res_ico, packs::inspect_export_with_store,
            undo::PORTABLE_ICON_FILENAME,
        },
        storage::library::SaveIconInput,
    };
    use image::Rgba;
    use serde_json::json;
    use std::cell::Cell;

    fn fixture() -> (tempfile::TempDir, NativeBridge) {
        let scratch = tempfile::tempdir().unwrap();
        let paths = AppPaths::with_roots(
            scratch.path().join("ordinary-preview"),
            scratch.path().join("old"),
        );
        let isolated = isolated_preview_paths(paths).unwrap();
        assert!(isolated.data_root.ends_with("personal-community-lab"));
        let mut bridge = NativeBridge::open_with_paths(isolated).unwrap();
        bridge.personal_community_lab = true;
        (scratch, bridge)
    }

    fn unlock(bridge: &NativeBridge, provider: Provider) {
        bridge
            .set_personal_community_enabled(provider, true)
            .unwrap();
    }

    fn normal_ico(color: u8) -> Vec<u8> {
        encode_multi_res_ico(&RgbaImage::from_pixel(256, 256, Rgba([color, 9, 17, 128]))).unwrap()
    }

    fn make_tree(provider: Provider, path: &str, bytes: &[u8]) -> Vec<u8> {
        serde_json::to_vec(&json!({
            "sha":provider.tree_id(),"truncated":false,"tree":[
                {"path":path,"type":"blob","mode":"100644","size":bytes.len(),"sha":git_blob_sha(bytes)},
                {"path":"ico/nested/excluded.ico","type":"blob","mode":"100644","size":45,"sha":"3333333333333333333333333333333333333333"},
                {"path":"ico/preview.png","type":"blob","mode":"100644","size":45,"sha":"4444444444444444444444444444444444444444"}
            ]
        })).unwrap()
    }

    #[test]
    fn pinned_catalog_preloads_no_artwork_and_reopens_without_network() {
        let (_dir, bridge) = fixture();
        let provider = Provider::Minecraft11;
        unlock(&bridge, provider);
        let ico = normal_ico(19);
        let metadata = make_tree(provider, "ico/Cached-A.ico", &ico);
        let catalog = bridge
            .load_personal_catalog_with(provider, |url, host, limit| {
                assert_eq!(url, provider.tree_url());
                assert_eq!(host, API);
                assert_eq!(limit, MAX_METADATA);
                Ok(metadata.clone())
            })
            .unwrap();
        assert_eq!(catalog.items.len(), 1);
        assert!(
            !bridge
                .personal_community_access(provider)
                .unwrap()
                .automatic_previews
        );
        let mut reopened = NativeBridge::open_with_paths(bridge.store().paths.clone()).unwrap();
        reopened.personal_community_lab = true;
        let cached = reopened
            .load_personal_catalog_with(provider, |_, _, _| panic!("read local cache first"))
            .unwrap();
        assert_eq!(cached.items[0].id(), catalog.items[0].id());
        assert!(cache::read_icon(reopened.store(), &cached.items[0]).is_none());
        reopened
            .set_personal_community_enabled(provider, false)
            .unwrap();
        assert!(
            reopened
                .load_personal_catalog_with(provider, |_, _, _| panic!("revoked source"))
                .is_err()
        );
    }

    #[test]
    fn personal_auto_previews_require_new_consent_visibility_and_exact_bytes() {
        let (_dir, bridge) = fixture();
        let provider = Provider::Folder11;
        let ico = normal_ico(118);
        let item = PersonalItem {
            provider,
            path: "ico/Fixture.ico".into(),
            name: "Fixture".into(),
            author: "Fixture artist".into(),
            category: "Test".into(),
            tags: vec![],
            size: ico.len() as u64,
            git_blob: git_blob_sha(&ico),
        };
        unlock(&bridge, provider);
        assert_eq!(
            bridge.personal_thumbnail_with(&item, || true, |_, _, _| panic!("old consent")),
            Err(ThumbnailFailure::Unavailable)
        );
        bridge
            .set_personal_community_mode(provider, true, true)
            .unwrap();
        assert_eq!(
            bridge.personal_thumbnail_with(&item, || false, |_, _, _| panic!("off screen")),
            Err(ThumbnailFailure::Unavailable)
        );
        let visible = Cell::new(true);
        assert_eq!(
            bridge.personal_thumbnail_with(
                &item,
                || visible.get(),
                |_, _, _| {
                    visible.set(false);
                    Ok(ico.clone())
                }
            ),
            Err(ThumbnailFailure::Unavailable)
        );
        assert!(cache::read_icon(bridge.store(), &item).is_none());
        let result = bridge
            .personal_thumbnail_with(
                &item,
                || true,
                |url, host, max| {
                    assert_eq!(url, provider.raw_url(item.id()).unwrap());
                    assert_eq!(host, RAW);
                    assert_eq!(max, item.size);
                    Ok(ico.clone())
                },
            )
            .unwrap();
        assert_eq!(*result.get_pixel(0, 0), Rgba([118, 9, 17, 128]));
        assert!(result.width() <= 144);
        assert!(bridge.library(&LibraryQuery::default()).unwrap().is_empty());
        bridge
            .set_personal_community_mode(provider, true, false)
            .unwrap();
        assert!(
            bridge
                .personal_thumbnail_with(&item, || true, |_, _, _| panic!("cache only"))
                .is_ok()
        );
        let preview = bridge
            .prepare_personal_icon_with(&item, |_, _, _| panic!("offline selection"))
            .unwrap();
        assert_eq!(preview.ico, ico);
        let alias = bridge
            .store()
            .save_icon_to_library(SaveIconInput {
                display_name: "Imported cached bytes".into(),
                ico_bytes: ico,
                source_type: "imported_ico".into(),
                provider_id: "local-library".into(),
                ..Default::default()
            })
            .unwrap()
            .icon;
        assert!(inspect_export_with_store(bridge.store(), None, &[alias.id], false).is_err());
        bridge
            .set_personal_community_mode(provider, false, false)
            .unwrap();
        assert_eq!(
            bridge.personal_thumbnail_with(&item, || true, |_, _, _| panic!("revoked source")),
            Err(ThumbnailFailure::Unavailable)
        );
    }

    #[test]
    fn visible_v1_permission_is_never_promoted_and_nearby_revocation_discards_artwork() {
        let (_dir, b) = fixture();
        let provider = Provider::Minecraft11;
        let ico = normal_ico(41);
        let item = PersonalItem {
            provider,
            path: "ico/Prefetch.ico".into(),
            name: "Test".into(),
            category: "Test".into(),
            author: "Example".into(),
            tags: vec![],
            size: ico.len() as u64,
            git_blob: git_blob_sha(&ico),
        };
        let set_legacy = || {
            b.store()
                .set_meta(
                    provider.consent_key(),
                    &format!("{}{VISIBLE_CONSENT}", provider.revision()),
                )
                .unwrap()
        };
        set_legacy();
        let legacy = b.personal_community_access(provider).unwrap();
        assert!(legacy.automatic_previews && !legacy.nearby_previews);
        assert_eq!(
            b.scoped_thumbnail_with(
                &item,
                || Some(PreviewRegion::FollowingRow),
                |_, _, _| panic!("no legacy lookahead")
            ),
            Err(ThumbnailFailure::Unavailable)
        );
        let updated = b.set_personal_community_mode(provider, true, true).unwrap();
        assert!(updated.automatic_previews && updated.nearby_previews);
        assert_eq!(
            b.scoped_thumbnail_with(
                &item,
                || Some(PreviewRegion::FollowingRow),
                |_, _, _| {
                    set_legacy();
                    Ok(ico.clone())
                }
            ),
            Err(ThumbnailFailure::Unavailable)
        );
        assert!(cache::read_icon(b.store(), &item).is_none());
        assert!(
            b.scoped_thumbnail_with(
                &item,
                || Some(PreviewRegion::Visible),
                |_, _, _| Ok(ico.clone())
            )
            .is_ok()
        );
    }

    #[test]
    fn pinned_folder11_index_joins_exact_case_paths_and_preserves_original_categories() {
        let ico = normal_ico(32);
        let tree = make_tree(Provider::Folder11, "ico/A + Folder.ico", &ico);
        let pins = asset_tree(Provider::Folder11, &tree).unwrap();
        let origin = "https://raw.githubusercontent.com/icon11-community/Folder-Ico/main/ico/";
        let legacy = json!({"icons":[
            {"name":"Fixture_Development","author":"A Fixture Artist","url_icon":format!("{origin}A%20+%20Folder.ico"),
                "category":"development.editor","is_history":false},
            {"name":"wrong-case","url_icon":format!("{origin}a%20+%20Folder.ico"),"category":"hardware"},
            {"name":"historic","url_icon":format!("{origin}A%20+%20Folder.ico"),"is_history":true},
            {"name":"minecraft-duplicate","author":"DaLpS","url_icon":format!("{origin}A%20+%20Folder.ico")},
            {"name":"unknown path","url_icon":format!("{origin}Not_In_Pinned_Tree.ico")}
        ]});
        let mut all = folder11_items(serde_json::from_value(legacy).unwrap(), &pins).unwrap();
        assert_eq!(all.len(), 1);
        let item = all.remove(0);
        assert_eq!(item.id(), "ico/A + Folder.ico");
        assert_eq!(item.name(), "Fixture Development");
        assert_eq!(item.category(), "Development");
        assert_eq!(item.author(), "A Fixture Artist");
        assert_eq!(item.byte_size(), ico.len() as u64);
        assert_eq!(item.git_blob, git_blob_sha(&ico));
        let pinned = Provider::Folder11.raw_url(item.id()).unwrap();
        assert!(
            pinned.contains("/cfcf32794c8273dcebb8ecfe331257e5c64ff25e/ico/A%20+%20Folder.ico")
        );
    }

    #[test]
    fn catalog_fetch_needs_the_private_preview_and_exact_source_consent() {
        let (dir, bridge) = fixture();
        let stable = NativeBridge::open_with_paths(AppPaths::with_roots(
            dir.path().join("stable"),
            dir.path().join("stable-legacy"),
        ))
        .unwrap();
        let unused = |_: &str, _: &'static str, _: u64| -> Result<Vec<u8>, String> {
            panic!("held or unconsented provider must not fetch anything")
        };
        assert!(
            stable
                .load_personal_catalog_with(Provider::Folder11, unused)
                .is_err()
        );
        assert!(
            bridge
                .load_personal_catalog_with(Provider::Folder11, unused)
                .is_err()
        );
        unlock(&bridge, Provider::Folder11);
        assert!(bridge.require_personal_network(Provider::Folder11).is_ok());
        assert!(
            bridge
                .load_personal_catalog_with(Provider::Minecraft11, unused)
                .is_err()
        );
        assert!(!bridge.community_access().unwrap().opted_in);
        bridge
            .set_personal_community_enabled(Provider::Folder11, false)
            .unwrap();
        assert!(
            bridge
                .load_personal_catalog_with(Provider::Folder11, unused)
                .is_err()
        );
    }

    #[test]
    fn one_explicit_pinned_icon_survives_offline_and_cannot_be_exported() {
        let (dir, bridge) = fixture();
        unlock(&bridge, Provider::Minecraft11);
        let ico = normal_ico(60);
        let metadata = make_tree(Provider::Minecraft11, "ico/Test-Icon.ico", &ico);
        let calls = Cell::new(0);
        let catalog = bridge
            .load_personal_catalog_with(Provider::Minecraft11, |url, host, max| {
                assert_eq!(host, API);
                assert_eq!(max, MAX_METADATA);
                assert_eq!(url, Provider::Minecraft11.tree_url());
                calls.set(calls.get() + 1);
                Ok(metadata.clone())
            })
            .unwrap();
        assert_eq!(calls.get(), 1);
        assert_eq!(catalog.items.len(), 1);
        let item = &catalog.items[0];
        assert_eq!(item.category(), "Minecraft");
        assert_eq!(item.id(), "ico/Test-Icon.ico");
        assert!(
            bridge
                .store()
                .query_library_icons(&LibraryQuery::default())
                .unwrap()
                .is_empty()
        );
        let bad = normal_ico(81);
        assert!(
            bridge
                .prepare_personal_icon_with(item, |_, _, _| Ok(bad))
                .is_err()
        );
        let preview = bridge
            .prepare_personal_icon_with(item, |url, host, max| {
                calls.set(calls.get() + 1);
                assert_eq!(url, Provider::Minecraft11.raw_url(item.id()).unwrap());
                assert_eq!(host, RAW);
                assert_eq!(max, ico.len() as u64);
                Ok(ico.clone())
            })
            .unwrap();
        assert_eq!(calls.get(), 2);
        assert_eq!(*preview.pixels().get_pixel(0, 0), Rgba([60, 9, 17, 128]));
        assert!(
            bridge
                .store()
                .query_library_icons(&LibraryQuery::default())
                .unwrap()
                .is_empty()
        );

        bridge
            .set_community_global_setting(super::super::GlobalSetting::OfflineLock(true))
            .unwrap();
        let icon = bridge.save_personal_icon(&preview).unwrap();
        assert_eq!(icon.source_type, PERSONAL_COMMUNITY_SOURCE);
        assert!(icon.attribution.unwrap().contains(&item.exact_source_url()));
        assert_eq!(bridge.save_personal_icon(&preview).unwrap().id, icon.id);
        let direct_denial =
            inspect_export_with_store(bridge.store(), None, &[icon.id.clone()], false).unwrap_err();
        assert!(direct_denial.contains("cannot be exported"));
        let alias = bridge
            .store()
            .save_icon_to_library(SaveIconInput {
                display_name: "Local alias".into(),
                ico_bytes: ico.clone(),
                source_type: "imported_ico".into(),
                provider_id: "local-library".into(),
                ..Default::default()
            })
            .unwrap()
            .icon;
        let alias_denial =
            inspect_export_with_store(bridge.store(), None, &[alias.id], false).unwrap_err();
        assert!(alias_denial.contains("cannot be exported"));
        bridge
            .set_personal_community_enabled(Provider::Minecraft11, false)
            .unwrap();
        assert!(bridge.save_personal_icon(&preview).is_err());
        let target = dir.path().join("disposable folder");
        std::fs::create_dir(&target).unwrap();
        let result = bridge
            .apply_library(&target, &icon.id, false, true)
            .unwrap();
        assert_eq!(result.succeeded, 1);
        assert_eq!(
            std::fs::read(target.join(PORTABLE_ICON_FILENAME)).unwrap(),
            ico
        );
        assert_eq!(
            bridge.undo(Some(&result.operation_id)).unwrap().status,
            "completed"
        );
        assert!(!target.join(PORTABLE_ICON_FILENAME).exists());
    }

    #[test]
    fn direct_apply_requires_review_and_consent_and_undo_redo_dont_create_saved_icons() {
        for (provider, color) in [(Provider::Folder11, 71), (Provider::Minecraft11, 84)] {
            let (dir, bridge) = fixture();
            let portable = provider == Provider::Minecraft11;
            let target = dir.path().join("local-test-folder");
            std::fs::create_dir(&target).unwrap();
            let roots = [target.clone()];
            let (_, _, fingerprint) = NativeBridge::scope_snapshot_many(&roots, false).unwrap();
            let checked = bridge.for_targets(&roots, &fingerprint);
            unlock(&bridge, provider);
            let ico = normal_ico(color);
            let item = PersonalItem {
                provider,
                path: "ico/test.ico".into(),
                name: "Fixture".into(),
                author: "Fixture Artist".into(),
                category: "Fixture".into(),
                tags: vec![],
                size: ico.len() as u64,
                git_blob: git_blob_sha(&ico),
            };
            let preview = bridge
                .prepare_personal_icon_with(&item, |_, _, _| Ok(ico.clone()))
                .unwrap();
            assert!(
                bridge
                    .apply_personal_icon(&target, &preview, false, portable)
                    .is_err()
            );
            let (_other_dir, other) = fixture();
            unlock(&other, provider);
            assert!(
                other
                    .for_targets(&roots, &fingerprint)
                    .apply_personal_icon(&target, &preview, false, portable)
                    .is_err()
            );
            bridge
                .set_personal_community_enabled(provider, false)
                .unwrap();
            assert!(
                checked
                    .apply_personal_icon(&target, &preview, false, portable)
                    .is_err()
            );
            assert!(!target.join(PORTABLE_ICON_FILENAME).exists());
            unlock(&bridge, provider);
            let result = checked
                .apply_personal_icon(&target, &preview, false, portable)
                .unwrap();
            assert_eq!(result.succeeded, 1);
            let assert_assigned = || {
                let resource = crate::shell::desktop_ini::read_icon_resource(&target)
                    .unwrap()
                    .unwrap();
                let applied = if portable {
                    target.join(PORTABLE_ICON_FILENAME)
                } else {
                    let path = PathBuf::from(&resource);
                    assert!(
                        path.starts_with(bridge.store().paths.data_root.join("personal-applied"))
                    );
                    assert!(!target.join(PORTABLE_ICON_FILENAME).exists());
                    path
                };
                assert_eq!(std::fs::read(applied).unwrap(), ico);
            };
            assert_assigned();
            assert!(bridge.library(&LibraryQuery::default()).unwrap().is_empty());
            let sha = sha256_hex(&ico);
            let credit = bridge
                .store()
                .get_meta(&format!(
                    "personal_applied_credit_v1:{}:{sha}",
                    provider.provider_id()
                ))
                .unwrap()
                .unwrap();
            assert!(credit.contains(&item.author) && credit.contains(&item.exact_source_url()));
            assert_eq!(
                bridge.undo(Some(&result.operation_id)).unwrap().status,
                "completed"
            );
            assert!(!target.join(PORTABLE_ICON_FILENAME).exists());
            assert!(
                crate::shell::desktop_ini::read_icon_resource(&target)
                    .unwrap()
                    .is_none()
            );
            assert_eq!(bridge.redo().unwrap().status, "completed");
            assert_assigned();
            assert!(bridge.library(&LibraryQuery::default()).unwrap().is_empty());
            let alias = bridge
                .store()
                .save_icon_to_library(SaveIconInput {
                    display_name: "Manual alias".into(),
                    ico_bytes: ico,
                    source_type: "imported_ico".into(),
                    provider_id: "local-library".into(),
                    ..Default::default()
                })
                .unwrap()
                .icon;
            assert!(
                inspect_export_with_store(
                    bridge.store(),
                    None,
                    std::slice::from_ref(&alias.id),
                    false
                )
                .unwrap_err()
                .contains("cannot be exported")
            );
        }
    }

    #[test]
    fn folder11_metadata_uses_both_pins_and_never_requests_an_icon() {
        let provider = Provider::Folder11;
        let ico = normal_ico(32);
        let tree = make_tree(provider, "ico/Static-Fixture.ico", &ico);
        let index = serde_json::to_vec(&json!({"icons":[{
            "url_icon":"https://raw.githubusercontent.com/icon11-community/Folder-Ico/main/ico/Static-Fixture.ico",
            "name":"Static_Fixture","tags":["sample query"],"author":"Fixture Author"
        }]})).unwrap();
        let blob = git_blob_sha(&index);
        let calls = Cell::new(0);
        let transport = |url: &str, host: &'static str, max| {
            calls.set(calls.get() + 1);
            if host == API {
                assert_eq!(url, provider.tree_url());
                assert_eq!(max, MAX_METADATA);
                Ok(tree.clone())
            } else {
                assert_eq!(host, RAW);
                assert_eq!(url, provider.raw_url("Folder11.json").unwrap());
                assert_eq!(max, index.len() as u64);
                Ok(index.clone())
            }
        };
        let catalog =
            metadata_catalog_at(provider, (index.len() as u64, &blob), transport).unwrap();
        assert_eq!(catalog.items[0].tags(), ["sample query"]);
        assert_eq!(catalog.items[0].author(), "Fixture Author");
        assert_eq!(calls.get(), 2);
        assert!(
            metadata_catalog_at(
                provider,
                (
                    index.len() as u64,
                    "0000000000000000000000000000000000000000"
                ),
                transport
            )
            .is_err()
        );
    }

    #[test]
    fn requires_the_immutable_complete_tree_for_each_provider() {
        let data = make_tree(Provider::Minecraft11, "ico/synthetic.ico", &normal_ico(15));
        assert!(asset_tree(Provider::Folder11, &data).is_err());
        let mut truncated: serde_json::Value = serde_json::from_slice(&data).unwrap();
        truncated["truncated"] = json!(true);
        assert!(
            asset_tree(
                Provider::Minecraft11,
                &serde_json::to_vec(&truncated).unwrap()
            )
            .is_err()
        );
        assert_eq!(
            git_blob_sha(b"hello\n"),
            "ce013625030ba8dba906f756967f9e9ca394464a"
        );
    }

    #[test]
    fn check_ico_accepts_pinned_non_rgba_png_frame() {
        use image::ImageEncoder;
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(
                &[12u8, 34, 56, 78, 90, 12, 34, 56, 78, 90, 12, 34],
                2,
                2,
                image::ExtendedColorType::Rgb8,
            )
            .unwrap();
        let mut ico = vec![0, 0, 1, 0, 1, 0, 2, 2, 0, 0, 1, 0, 24, 0];
        ico.extend_from_slice(&(png.len() as u32).to_le_bytes());
        ico.extend_from_slice(&22u32.to_le_bytes());
        ico.extend_from_slice(&png);
        let item = PersonalItem {
            provider: Provider::Folder11,
            path: "ico/NonRgba.ico".into(),
            name: "NonRgba".into(),
            author: "Fixture".into(),
            category: "Test".into(),
            tags: vec![],
            size: ico.len() as u64,
            git_blob: git_blob_sha(&ico),
        };
        let (variant_count, max_dimension, image) = check_ico(&item, &ico).unwrap();
        assert_eq!((variant_count, max_dimension), (1, 2));
        assert_eq!(image.dimensions(), (2, 2));
    }
}
