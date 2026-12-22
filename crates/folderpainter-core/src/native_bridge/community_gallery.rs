//! Native Community Gallery: a reviewed subset of an actual upstream source.
//! Remote bytes can only come from this pinned, compiled manifest. No data,
//! profile setting or legacy manifest can introduce a host, provider or asset
//! path. Index queries stay local; the UI may prefetch verified artwork for
//! visible, approved-source tiles. Personal testing has separate admission.

#[cfg(feature = "personal-community-testing")]
pub mod personal;

use super::NativeBridge;
use crate::commands::{
    color_icons::encode_png_data_url,
    icon_convert::validate_ico_container,
    icon_library::{DownloadPolicy, download_remote_bytes_with_agent, new_remote_agent},
};
use crate::shell::attributes::is_reparse_point_or_symlink;
use crate::storage::{
    db::StorageStore,
    library::{LibraryIconView, LibraryQuery, LibrarySettings, SaveIconInput, sha256_hex},
};
use image::RgbaImage;
use rusqlite::OptionalExtension;
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{OnceLock, atomic::Ordering},
    time::Duration,
};

pub const SAMEERA_PROVIDER_ID: &str = "community:sameerasw";
pub const SAMEERA_REVISION: &str = "55ad55d68d6ed8bd6de053cb34063e725dd05c9b";
pub const SAMEERA_SOURCE: &str = "https://github.com/sameerasw/folder-icons";
pub const SAMEERA_LICENSE: &str = "https://github.com/sameerasw/folder-icons/blob/55ad55d68d6ed8bd6de053cb34063e725dd05c9b/LICENSE";
pub const SAMEERA_CREDIT: &str =
    "Sameera and contributors · CC0-1.0 (upstream publication; only rights the publisher holds)";
pub const SAMEERA_UPSTREAM_COUNT: usize = 557;
pub const PAGE_SIZE: usize = 12;
pub const MAX_PAGE_SIZE: usize = 128;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ThumbnailFailure {
    /// A network request failed; pause rather than pinging every tile offline.
    Transport,
    /// Invalid or no-longer-eligible artwork; selection exposes the full error.
    Unavailable,
}
const CONSENT_KEY: &str = "native_community_sameerasw_opt_in_v1";
const RAW_HOST: &str = "raw.githubusercontent.com";
const MAX_ASSET_BYTES: u64 = 512 * 1024;
const MANIFEST: &str = include_str!("community_gallery/sameerasw-reviewed.tsv");

/// Admission is a source-specific code/manifest review, never a preference
/// that can turn arbitrary repository trees or URL strings into providers.
#[derive(Debug)]
struct ApprovedSource {
    id: &'static str,
    title: &'static str,
    namespace: &'static str,
    repository: &'static str,
    repository_url: &'static str,
    raw_host: &'static str,
    revision: &'static str,
    manifest: &'static str,
    license_url: &'static str,
    license_note: &'static str,
    credit: &'static str,
    consent_key: &'static str,
    observed_candidates: usize,
}

static SAMEERA: ApprovedSource = ApprovedSource {
    id: SAMEERA_PROVIDER_ID,
    title: "Sameera’s Folder Icons",
    namespace: "sameerasw",
    repository: "sameerasw/folder-icons",
    repository_url: SAMEERA_SOURCE,
    raw_host: RAW_HOST,
    revision: SAMEERA_REVISION,
    manifest: MANIFEST,
    license_url: SAMEERA_LICENSE,
    license_note: "CC0-1.0, upstream grant limited to rights held",
    credit: SAMEERA_CREDIT,
    consent_key: CONSENT_KEY,
    observed_candidates: SAMEERA_UPSTREAM_COUNT,
};

const APPROVED_SOURCES: &[&ApprovedSource] = &[&SAMEERA];

pub const HELD_SOURCES: [(&str, &str); 2] = [
    (
        "Folder11",
        "Publisher permission and per-asset source review are pending.",
    ),
    (
        "Minecraft11",
        "The upstream disclaimer does not clear underlying Mojang artwork.",
    ),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Access {
    pub offline_lock: bool,
    pub hidden: bool,
    pub opted_in: bool,
}

impl Default for Access {
    fn default() -> Self {
        Self {
            offline_lock: true,
            hidden: false,
            opted_in: false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum GlobalSetting {
    OfflineLock(bool),
    HideOnline(bool),
}

impl Access {
    pub fn can_fetch(self) -> bool {
        !self.offline_lock && !self.hidden && self.opted_in
    }
    fn blocked_reason(self) -> &'static str {
        if self.offline_lock {
            "Offline Lock is on. Downloaded community icons still work."
        } else if self.hidden {
            "Online provider collections are hidden in Settings."
        } else {
            "Enable the reviewed Sameera source before downloading from GitHub."
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    Everyday,
    Development,
    Work,
    Food,
    Travel,
    Finance,
}

impl Group {
    pub const ALL: [Self; 6] = [
        Self::Everyday,
        Self::Development,
        Self::Work,
        Self::Food,
        Self::Travel,
        Self::Finance,
    ];
    pub fn id(self) -> &'static str {
        match self {
            Self::Everyday => "everyday",
            Self::Work => "work",
            Self::Food => "food",
            Self::Travel => "travel",
            Self::Development => "development",
            Self::Finance => "finance",
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::Everyday => "Everyday",
            Self::Work => "Work & Study",
            Self::Food => "Food & Shopping",
            Self::Travel => "Travel & Sports",
            Self::Development => "Development",
            Self::Finance => "Finance",
        }
    }
    fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|group| group.id() == id)
    }
}

#[derive(Clone, Copy, Debug)]
struct Entry {
    id: &'static str,
    name: &'static str,
    path: &'static str,
    sha: &'static str,
    bytes: u64,
    group: Group,
    source: &'static ApprovedSource,
}

#[derive(Clone, Debug)]
pub struct Artwork {
    pub id: &'static str,
    pub name: &'static str,
    pub group: Group,
    pub source_url: String,
    pub download_bytes: u64,
    pub preview: Option<RgbaImage>,
    pub cache_note: Option<String>,
}

#[derive(Clone, Debug)]
pub struct GroupInfo {
    pub group: Group,
    pub icons: usize,
    pub download_bytes: u64,
}

#[derive(Clone, Debug)]
pub struct CatalogPage {
    pub access: Access,
    pub total: usize,
    pub reviewed_total: usize,
    pub offset: usize,
    pub groups: Vec<GroupInfo>,
    pub items: Vec<Artwork>,
}

#[derive(Clone, Debug, Default)]
pub struct DownloadReport {
    pub downloaded: usize,
    pub already_downloaded: usize,
    pub failures: Vec<String>,
    pub cancelled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OfflinePngStats {
    pub path: PathBuf,
    pub files: usize,
    pub bytes: u64,
}

/// Sanitize a single directory or filename segment for Windows/POSIX safety.
pub fn sanitize_segment(raw: &str) -> String {
    let mut cleaned = String::with_capacity(raw.len());
    let mut last_space = false;
    for ch in raw.chars() {
        let invalid = ch.is_control()
            || matches!(
                ch,
                '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' | '.'
            );
        if invalid || ch.is_whitespace() {
            if !last_space && !cleaned.is_empty() {
                cleaned.push(' ');
                last_space = true;
            }
        } else {
            cleaned.push(ch);
            last_space = false;
        }
    }
    let trimmed = cleaned.trim().trim_matches('_').trim();
    let truncated: String = trimmed.chars().take(64).collect();
    let stem = truncated.trim();
    if stem.is_empty() {
        return "icon".to_string();
    }
    let upper = stem.to_ascii_uppercase();
    let reserved = matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    );
    if reserved {
        format!("_{stem}")
    } else {
        stem.to_string()
    }
}

fn offline_png_path(store: &StorageStore, asset: Entry) -> Result<PathBuf, String> {
    let dir = store
        .effective_offline_png_dir()
        .join(sanitize_segment(asset.source.namespace))
        .join(sanitize_segment(asset.group.title()));
    check_local_directory(&dir)?;
    Ok(dir.join(format!("{}.png", sanitize_segment(asset.name))))
}

fn write_asset_png(
    store: &StorageStore,
    asset: Entry,
    ico_bytes: &[u8],
) -> Result<PathBuf, String> {
    let path = offline_png_path(store, asset)?;
    let parent = path
        .parent()
        .ok_or_else(|| "Offline PNG folder is unavailable.".to_string())?;
    let (_, _, pixels) = validate_ico_container(ico_bytes)?;
    let mut encoded = Vec::new();
    image::DynamicImage::ImageRgba8(pixels)
        .write_to(&mut io::Cursor::new(&mut encoded), image::ImageFormat::Png)
        .map_err(|e| format!("Couldn't encode PNG: {e}"))?;
    fs::create_dir_all(parent).map_err(|e| format!("Couldn't create offline PNG folder: {e}"))?;
    check_local_directory(parent)?;
    if let Ok(meta) = fs::symlink_metadata(&path)
        && (!meta.is_file() || is_reparse_point_or_symlink(&path))
    {
        return Err("Offline PNG destination is a link or non-file.".into());
    }
    let mut temp = tempfile::NamedTempFile::new_in(parent)
        .map_err(|e| format!("Couldn't stage offline PNG: {e}"))?;
    temp.write_all(&encoded)
        .and_then(|()| temp.as_file().sync_all())
        .map_err(|e| format!("Couldn't write offline PNG: {e}"))?;
    temp.persist(&path)
        .map_err(|e| format!("Couldn't save offline PNG: {}", e.error))?;
    Ok(path)
}

fn walk_png_stats(dir: &Path, depth: u8, files: &mut usize, bytes: &mut u64) -> Result<(), String> {
    if depth == 0 {
        return Ok(());
    }
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("Couldn't inspect offline PNG folder: {e}")),
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if is_reparse_point_or_symlink(&path) {
            continue;
        }
        if meta.is_dir() {
            walk_png_stats(&path, depth - 1, files, bytes)?;
        } else if meta.is_file()
            && path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
        {
            *files = files.saturating_add(1);
            *bytes = bytes.saturating_add(meta.len());
        }
    }
    Ok(())
}

fn valid_slug(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 70
        && value
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

fn curated_manifest(source: &'static ApprovedSource) -> Result<Vec<Entry>, String> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    let mut paths = HashSet::new();
    for (idx, line) in source.manifest.lines().enumerate() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let err = || {
            format!(
                "Invalid reviewed Community Gallery manifest row {}",
                idx + 1
            )
        };
        let mut parts = line.split('\t');
        let id = parts.next().ok_or_else(err)?;
        let name = parts.next().ok_or_else(err)?;
        let group = parts.next().and_then(Group::from_id).ok_or_else(err)?;
        let path = parts.next().ok_or_else(err)?;
        let bytes: u64 = parts.next().and_then(|n| n.parse().ok()).ok_or_else(err)?;
        let sha = parts.next().ok_or_else(err)?;
        let prefix = "ICO/";
        if parts.next().is_some()
            || !valid_slug(id)
            || name.is_empty()
            || name.len() > 100
            || name.chars().any(char::is_control)
            || bytes == 0
            || bytes > MAX_ASSET_BYTES
            || sha.len() != 64
            || !sha
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
            || path != format!("{prefix}{id}.ico")
            || !seen.insert(id)
            || !paths.insert(path)
        {
            return Err(err());
        }
        found.push(Entry {
            id,
            name,
            path,
            sha,
            bytes,
            group,
            source,
        });
    }
    if found.is_empty() || found.len() > source.observed_candidates {
        return Err("The reviewed Community Gallery index is unavailable.".into());
    }
    found.sort_unstable_by_key(|entry| (entry.name.to_ascii_lowercase(), entry.id));
    Ok(found)
}

fn catalog() -> Result<&'static [Entry], String> {
    static INDEX: OnceLock<Result<Vec<Entry>, String>> = OnceLock::new();
    INDEX
        .get_or_init(|| {
            let mut entries = Vec::new();
            for source in APPROVED_SOURCES {
                entries.extend(curated_manifest(source)?);
            }
            Ok(entries)
        })
        .as_deref()
        .map_err(Clone::clone)
}

fn entry(id: &str) -> Result<Entry, String> {
    catalog()?
        .iter()
        .copied()
        .find(|entry| entry.source.id == SAMEERA.id && entry.id == id)
        .ok_or_else(|| "That icon is not in the reviewed Community Gallery.".into())
}

pub fn reviewed_icon_id(id: &str) -> Result<&'static str, String> {
    entry(id).map(|asset| asset.id)
}

fn asset_url(asset: Entry) -> String {
    format!(
        "https://{}/{}/{}/{}",
        asset.source.raw_host, asset.source.repository, asset.source.revision, asset.path
    )
}

fn source_url(asset: Entry) -> String {
    format!(
        "{}/blob/{}/{}",
        asset.source.repository_url, asset.source.revision, asset.path
    )
}

fn access(store: &StorageStore, source: &ApprovedSource) -> Result<Access, String> {
    let settings = store.get_library_settings()?;
    Ok(Access {
        offline_lock: settings.disable_all_online_providers,
        hidden: settings.hide_online_collections,
        opted_in: store.get_meta(source.consent_key)?.as_deref() == Some("1"),
    })
}

fn cache_root(store: &StorageStore, source: &ApprovedSource) -> Result<PathBuf, String> {
    let root = store
        .paths
        .cache_dir()
        .join("native-community")
        .join(source.namespace)
        .join(source.revision);
    check_local_directory(&root)?;
    Ok(root)
}

fn check_local_directory(root: &Path) -> Result<(), String> {
    if !root.is_absolute() {
        return Err("The Community Gallery needs a local, absolute storage path.".into());
    }
    #[cfg(windows)]
    if !matches!(root.components().next(), Some(std::path::Component::Prefix(prefix))
        if matches!(prefix.kind(), std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_)))
    {
        return Err("Community Gallery storage cannot be on a UNC or device path.".into());
    }
    for path in root.ancestors().filter(|p| !p.as_os_str().is_empty()) {
        match fs::symlink_metadata(path) {
            Ok(m) if !m.is_dir() || is_reparse_point_or_symlink(path) => {
                return Err(
                    "Community Gallery storage paths cannot use links or junctions.".into(),
                );
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => {
                return Err(format!(
                    "Couldn’t check the Community Gallery storage directory: {e}"
                ));
            }
        }
    }
    Ok(())
}

fn ensure_managed_library_destination(store: &StorageStore, asset: Entry) -> Result<(), String> {
    let directory = store.paths.library_assets_dir();
    check_local_directory(&directory)?;
    let destination = directory.join(format!("{}.ico", &asset.sha[..24]));
    let existing: Option<(String, bool)> = store
        .connect()?
        .query_row(
            "SELECT file_path, is_legacy_preserved FROM icon_assets WHERE sha256 = ?1",
            [asset.sha],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(|e| format!("Couldn’t verify the saved icon location: {e}"))?;
    if existing.is_some_and(|(path, legacy)| legacy || Path::new(&path) != destination) {
        return Err("This artwork matches an icon already linked to an external or legacy file. That reference was left unchanged.".into());
    }
    if matches!(read_cache(&destination, asset)?, Cached::Damaged) {
        return Err(
            "A matching My Icons asset has changed. Its existing file was left unchanged.".into(),
        );
    }
    Ok(())
}

fn cache_file(root: &Path, asset: Entry) -> PathBuf {
    root.join(format!("{}.ico", asset.sha))
}

#[derive(Debug)]
enum Cached {
    Missing,
    Damaged,
    Valid(Vec<u8>),
}

fn verified_bytes(asset: Entry, bytes: &[u8]) -> bool {
    bytes.len() as u64 == asset.bytes && sha256_hex(bytes) == asset.sha
}

fn read_cache(path: &Path, asset: Entry) -> Result<Cached, String> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Cached::Missing),
        Err(e) => return Err(format!("Couldn’t read the Community Gallery cache: {e}")),
    };
    if !meta.is_file() || is_reparse_point_or_symlink(path) {
        return Err("A cached community icon points to a link or non-file.".into());
    }
    if meta.len() != asset.bytes {
        return Ok(Cached::Damaged);
    }
    let mut bytes = Vec::with_capacity(asset.bytes as usize);
    fs::File::open(path)
        .and_then(|f| f.take(asset.bytes + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("Couldn’t read this cached community icon: {e}"))?;
    Ok(if verified_bytes(asset, &bytes) {
        Cached::Valid(bytes)
    } else {
        Cached::Damaged
    })
}

fn ensure_cached(
    store: &StorageStore,
    asset: Entry,
    allow_network: bool,
    fetch: impl FnOnce(&str, &DownloadPolicy) -> Result<Vec<u8>, String>,
) -> Result<(Vec<u8>, bool), String> {
    ensure_cached_with(store, asset, allow_network, false, fetch)
}

fn ensure_cached_with(
    store: &StorageStore,
    asset: Entry,
    allow_network: bool,
    automatic_reviewed: bool,
    fetch: impl FnOnce(&str, &DownloadPolicy) -> Result<Vec<u8>, String>,
) -> Result<(Vec<u8>, bool), String> {
    ensure_cached_while(
        store,
        asset,
        allow_network,
        automatic_reviewed,
        || true,
        fetch,
    )
}

fn ensure_cached_while(
    store: &StorageStore,
    asset: Entry,
    allow_network: bool,
    automatic_reviewed: bool,
    active: impl Fn() -> bool,
    fetch: impl FnOnce(&str, &DownloadPolicy) -> Result<Vec<u8>, String>,
) -> Result<(Vec<u8>, bool), String> {
    let check_active = || {
        if active() {
            Ok(())
        } else {
            Err("Tile is outside the active preview window.".to_string())
        }
    };
    check_active()?;
    // Selection, category save and visible previews can request the same item.
    // Serialize only matching cache stripes, not unrelated app/Explorer writes.
    // Across processes the atomic temp-file publish still verifies exact bytes.
    static CACHE_LOCKS: [std::sync::Mutex<()>; 32] = [const { std::sync::Mutex::new(()) }; 32];
    let _cache_guard = if automatic_reviewed {
        let bucket = asset.sha.as_bytes()[0] as usize % CACHE_LOCKS.len();
        Some(
            CACHE_LOCKS[bucket]
                .lock()
                .map_err(|_| "The community cache is unavailable.")?,
        )
    } else {
        None
    };
    check_active()?;
    let eligible = |state: Access| {
        if automatic_reviewed && asset.source.id == SAMEERA.id {
            !state.hidden
        } else {
            state.can_fetch()
        }
    };
    let root = cache_root(store, asset.source)?;
    let cached = read_cache(&cache_file(&root, asset), asset)?;
    if let Cached::Valid(bytes) = cached {
        return Ok((bytes, false));
    }
    let state = access(store, asset.source)?;
    if !allow_network || !eligible(state) {
        return Err(if matches!(cached, Cached::Damaged) {
            "The cached icon no longer matches its reviewed source. Download a fresh copy to repair it."
        } else if !allow_network {
            "Download this icon for offline use before saving it here."
        } else {
            if automatic_reviewed { "Online collections are hidden." } else { state.blocked_reason() }
        }.into());
    }
    let policy = DownloadPolicy {
        require_https: true,
        block_private_ips: true,
        allowed_hosts: vec![asset.source.raw_host.into()],
        max_redirects: 0,
        max_bytes: asset.bytes + 1,
        timeout: Duration::from_secs(8),
    };
    check_active()?;
    let bytes = fetch(&asset_url(asset), &policy)
        .map_err(|err| format!("Couldn’t download from GitHub: {err}"))?;
    check_active()?;
    if !verified_bytes(asset, &bytes) {
        return Err(
            "GitHub returned an icon that doesn’t match the reviewed version. Nothing was saved."
                .into(),
        );
    }
    validate_ico_container(&bytes)?;
    // Recheck after the network request, including settings changed by
    // another instance. A disabled source must not finish a pending cache write.
    let state = access(store, asset.source)?;
    if !eligible(state) {
        return Err(if automatic_reviewed {
            "Online collections are hidden."
        } else {
            state.blocked_reason()
        }
        .into());
    }
    fs::create_dir_all(&root)
        .map_err(|e| format!("Couldn’t create the Community Gallery cache: {e}"))?;
    let root = cache_root(store, asset.source)?;
    let destination = cache_file(&root, asset);
    if let Cached::Valid(existing) = read_cache(&destination, asset)? {
        return Ok((existing, false));
    }
    let mut temporary = tempfile::NamedTempFile::new_in(&root)
        .map_err(|e| format!("Couldn’t stage this community icon: {e}"))?;
    temporary
        .write_all(&bytes)
        .and_then(|()| temporary.as_file().sync_all())
        .map_err(|e| format!("Couldn’t write this community icon: {e}"))?;
    check_active()?;
    temporary
        .persist(&destination)
        .map_err(|e| format!("Couldn’t finish saving this community icon: {}", e.error))?;
    if !matches!(read_cache(&destination, asset)?, Cached::Valid(_)) {
        return Err("The downloaded icon didn’t verify in the offline cache.".into());
    }
    Ok((bytes, true))
}

// Reuse keep-alive connections for the fixed reviewed-artwork policy. Other
// download paths retain their own proxy, timeout and redirect settings.
fn reviewed_github_bytes(url: &str, policy: &DownloadPolicy) -> Result<Vec<u8>, String> {
    static AGENT: std::sync::LazyLock<ureq::Agent> =
        std::sync::LazyLock::new(|| new_remote_agent(Duration::from_secs(8)));
    download_remote_bytes_with_agent(url, policy, &AGENT)
}

fn tile_thumbnail(image: RgbaImage) -> RgbaImage {
    const SIDE: u32 = 144;
    if image.width() > SIDE || image.height() > SIDE {
        image::DynamicImage::ImageRgba8(image)
            .thumbnail(SIDE, SIDE)
            .into_rgba8()
    } else {
        image
    }
}

/// Only this allowlisted source is addressed. Setting consent does not turn
/// off Offline Lock, modify other provider preferences, or call GitHub.
impl NativeBridge {
    /// Only compiled, reviewed Sameera IDs are admissible. Cache first;
    /// never pick/apply an icon, write a library entry, or use the write lock.
    pub fn community_thumbnail(&self, id: &str) -> Result<RgbaImage, ThumbnailFailure> {
        self.community_thumbnail_while(id, || true)
    }

    pub fn community_thumbnail_while(
        &self,
        id: &str,
        active: impl Fn() -> bool,
    ) -> Result<RgbaImage, ThumbnailFailure> {
        let asset = entry(id).map_err(|_| ThumbnailFailure::Unavailable)?;
        self.community_thumbnail_while_with(asset, active, reviewed_github_bytes)
    }

    #[cfg(test)]
    fn community_thumbnail_with(
        &self,
        asset: Entry,
        fetch: impl FnOnce(&str, &DownloadPolicy) -> Result<Vec<u8>, String>,
    ) -> Result<RgbaImage, ThumbnailFailure> {
        self.community_thumbnail_while_with(asset, || true, fetch)
    }

    fn community_thumbnail_while_with(
        &self,
        asset: Entry,
        active: impl Fn() -> bool,
        fetch: impl FnOnce(&str, &DownloadPolicy) -> Result<Vec<u8>, String>,
    ) -> Result<RgbaImage, ThumbnailFailure> {
        let mut failed_transport = false;
        let (bytes, _) =
            ensure_cached_while(self.store(), asset, true, true, active, |url, policy| {
                fetch(url, policy).inspect_err(|_| failed_transport = true)
            })
            .map_err(|_| {
                if failed_transport {
                    ThumbnailFailure::Transport
                } else {
                    ThumbnailFailure::Unavailable
                }
            })?;
        validate_ico_container(&bytes)
            .map(|(_, _, pixels)| tile_thumbnail(pixels))
            .map_err(|_| ThumbnailFailure::Unavailable)
    }

    /// Preview a single reviewed asset, using its verified copy first. This
    /// normal Gallery route never accepts a URL or a pending provider.
    pub fn select_community_artwork(
        &self,
        id: &str,
    ) -> Result<super::gallery::GalleryItem, String> {
        let _guard = self.lock()?;
        let asset = entry(id)?;
        ensure_cached_with(self.store(), asset, true, true, reviewed_github_bytes)
            .map_err(|e| format!("{e} Cached icons are still available offline."))?;
        self.cached_community_artwork(id)
            .map(|(item, _, _, _)| item)
    }

    pub(super) fn cached_community_artwork(
        &self,
        id: &str,
    ) -> Result<(super::gallery::GalleryItem, Vec<u8>, u32, u32), String> {
        let asset = entry(id)?;
        let (bytes, _) = ensure_cached(self.store(), asset, false, |_, _| unreachable!())?;
        let (count, dimension, pixels) = validate_ico_container(&bytes)?;
        let item = super::gallery::GalleryItem {
            source_id: asset.source.id.into(),
            id: asset.id.into(),
            name: asset.name.into(),
            collection_name: asset.source.title.into(),
            author: asset.source.credit.into(),
            license: asset.source.license_note.into(),
            attribution: format!(
                "{} · {} · {}",
                asset.source.credit,
                source_url(asset),
                asset.source.license_url
            ),
            preview_data_url: encode_png_data_url(&pixels)?,
            sha256: asset.sha.into(),
            editable: false,
        };
        Ok((item, bytes, count, dimension))
    }

    pub fn community_access(&self) -> Result<Access, String> {
        access(self.store(), &SAMEERA)
    }

    pub fn set_community_source_enabled(&self, enabled: bool) -> Result<Access, String> {
        let _guard = self.lock()?;
        self.store()
            .set_meta(SAMEERA.consent_key, if enabled { "1" } else { "0" })?;
        access(self.store(), &SAMEERA)
    }

    /// Only the corresponding explicit UI action updates this global knob.
    /// Provider consent is stored separately and is never implied by the lock.
    pub fn set_community_global_setting(
        &self,
        setting: GlobalSetting,
    ) -> Result<LibrarySettings, String> {
        let _guard = self.lock()?;
        let mut settings = self.store().get_library_settings()?;
        match setting {
            GlobalSetting::OfflineLock(value) => settings.disable_all_online_providers = value,
            GlobalSetting::HideOnline(value) => settings.hide_online_collections = value,
        }
        self.store().save_library_settings(&settings)?;
        self.store().get_library_settings()
    }

    pub fn community_gallery_page(
        &self,
        group: Option<Group>,
        query: &str,
        offset: usize,
        offline_only: bool,
    ) -> Result<CatalogPage, String> {
        self.community_gallery_page_sized(group, query, offset, offline_only, PAGE_SIZE)
    }

    pub fn community_gallery_page_sized(
        &self,
        group: Option<Group>,
        query: &str,
        offset: usize,
        offline_only: bool,
        page_size: usize,
    ) -> Result<CatalogPage, String> {
        let page_size = page_size.clamp(1, MAX_PAGE_SIZE);
        let catalog = catalog()?
            .iter()
            .filter(|entry| entry.source.id == SAMEERA.id);
        let root = cache_root(self.store(), &SAMEERA)?;
        let tokens = query
            .split_whitespace()
            .take(16)
            .map(str::to_lowercase)
            .collect::<Vec<_>>();
        let mut groups = HashMap::<Group, (usize, u64)>::new();
        let mut total = 0;
        let mut items = Vec::new();
        let mut reviewed_total = 0;
        for &asset in catalog {
            reviewed_total += 1;
            let summary = groups.entry(asset.group).or_default();
            summary.0 += 1;
            summary.1 += asset.bytes;
            if group.is_some_and(|g| g != asset.group) {
                continue;
            }
            let terms = format!(
                "{} {} {} sameera",
                asset.name,
                asset.id,
                asset.group.title()
            )
            .to_lowercase();
            if !tokens.iter().all(|token| terms.contains(token)) {
                continue;
            }
            let mut available = None;
            let mut cache_note = None;
            if offline_only || (total >= offset && items.len() < page_size) {
                match read_cache(&cache_file(&root, asset), asset) {
                    Ok(Cached::Valid(bytes)) => match validate_ico_container(&bytes) {
                        Ok((_, _, preview)) => available = Some(tile_thumbnail(preview)),
                        Err(err) => cache_note = Some(err),
                    },
                    Ok(Cached::Missing) => {}
                    Ok(Cached::Damaged) => {
                        cache_note = Some("Download again to repair this cached icon.".into())
                    }
                    Err(error) => cache_note = Some(error),
                }
            }
            if offline_only && available.is_none() {
                continue;
            }
            total += 1;
            if total <= offset || items.len() >= page_size {
                continue;
            }
            items.push(Artwork {
                id: asset.id,
                name: asset.name,
                group: asset.group,
                source_url: source_url(asset),
                download_bytes: asset.bytes,
                preview: available,
                cache_note,
            });
        }
        let groups = Group::ALL
            .into_iter()
            .filter_map(|group| {
                groups
                    .remove(&group)
                    .map(|(icons, download_bytes)| GroupInfo {
                        group,
                        icons,
                        download_bytes,
                    })
            })
            .collect();
        Ok(CatalogPage {
            access: access(self.store(), &SAMEERA)?,
            total,
            reviewed_total,
            offset,
            groups,
            items,
        })
    }

    /// Download only the explicitly chosen card(s) (a page at most).
    pub fn download_community_previews(&self, ids: &[&str]) -> Result<DownloadReport, String> {
        if ids.is_empty() || ids.len() > PAGE_SIZE {
            return Err("Select up to one page of community icons to download.".into());
        }
        let assets = ids
            .iter()
            .copied()
            .collect::<HashSet<_>>()
            .into_iter()
            .map(entry)
            .collect::<Result<Vec<_>, _>>()?;
        self.download_community_assets(&assets, false, reviewed_github_bytes)
    }

    /// Save a reviewed community category for offline browsing. No library
    /// entry or folder assignment is created by the background download.
    pub fn download_community_group(&self, group: Group) -> Result<DownloadReport, String> {
        let assets = catalog()?
            .iter()
            .copied()
            .filter(|e| e.source.id == SAMEERA.id && e.group == group)
            .collect::<Vec<_>>();
        self.download_community_assets(&assets, false, reviewed_github_bytes)
    }

    /// An explicit category save; opening or searching never calls this.
    pub fn cache_community_group(&self, group: Group) -> Result<DownloadReport, String> {
        self.cache_community_group_with_progress(group, |_, _| {})
    }

    pub fn cache_community_group_with_progress(
        &self,
        group: Group,
        on_progress: impl Fn(usize, usize),
    ) -> Result<DownloadReport, String> {
        let assets = catalog()?
            .iter()
            .copied()
            .filter(|e| e.source.id == SAMEERA.id && e.group == group)
            .collect::<Vec<_>>();
        self.download_community_assets_with_progress(
            &assets,
            true,
            reviewed_github_bytes,
            on_progress,
        )
    }

    fn download_community_assets(
        &self,
        assets: &[Entry],
        automatic_reviewed: bool,
        fetch: impl Fn(&str, &DownloadPolicy) -> Result<Vec<u8>, String>,
    ) -> Result<DownloadReport, String> {
        self.download_community_assets_with_progress(assets, automatic_reviewed, fetch, |_, _| {})
    }

    fn download_community_assets_with_progress(
        &self,
        assets: &[Entry],
        automatic_reviewed: bool,
        fetch: impl Fn(&str, &DownloadPolicy) -> Result<Vec<u8>, String>,
        on_progress: impl Fn(usize, usize),
    ) -> Result<DownloadReport, String> {
        let _guard = self.lock()?;
        let Some(source) = assets.first().map(|entry| entry.source) else {
            return Err("There are no reviewed icons in this selection.".into());
        };
        if assets.iter().any(|entry| entry.source.id != source.id) {
            return Err("Download one reviewed source at a time.".into());
        }
        let state = access(self.store(), source)?;
        if automatic_reviewed && state.hidden {
            return Err("Online collections are hidden.".into());
        }
        if !automatic_reviewed && !state.can_fetch() {
            return Err(state.blocked_reason().into());
        }
        let sync_library = self
            .store()
            .get_library_settings()
            .ok()
            .is_some_and(|s| s.add_downloads_to_library);
        let cancel = self.cancellation.reset();
        let mut report = DownloadReport::default();
        let total = assets.len();
        for (idx, &asset) in assets.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                report.cancelled = true;
                break;
            }
            on_progress(idx + 1, total);
            match ensure_cached_with(self.store(), asset, true, automatic_reviewed, &fetch) {
                Ok((bytes, true)) => {
                    report.downloaded += 1;
                    if let Err(err) = write_asset_png(self.store(), asset, &bytes) {
                        report.failures.push(format!("{} (PNG): {err}", asset.name));
                    }
                    if sync_library && let Err(err) = self.save_cached_community_icon(asset) {
                        report
                            .failures
                            .push(format!("{} (My Icons): {err}", asset.name));
                    }
                }
                Ok((bytes, false)) => {
                    report.already_downloaded += 1;
                    if let Err(err) = write_asset_png(self.store(), asset, &bytes) {
                        report.failures.push(format!("{} (PNG): {err}", asset.name));
                    }
                    if sync_library && let Err(err) = self.save_cached_community_icon(asset) {
                        report
                            .failures
                            .push(format!("{} (My Icons): {err}", asset.name));
                    }
                }
                Err(error) => report.failures.push(format!("{}: {error}", asset.name)),
            }
        }
        Ok(report)
    }

    pub fn save_community_icon(&self, id: &str) -> Result<LibraryIconView, String> {
        let _guard = self.lock()?;
        self.save_cached_community_icon(entry(id)?)
    }

    pub fn save_community_png(&self, id: &str) -> Result<PathBuf, String> {
        let _guard = self.lock()?;
        let asset = entry(id)?;
        let (bytes, _) = ensure_cached_with(self.store(), asset, true, true, reviewed_github_bytes)
            .map_err(|e| format!("{e} Cached icons can still be saved offline."))?;
        let path = write_asset_png(self.store(), asset, &bytes)?;
        if self
            .store()
            .get_library_settings()
            .ok()
            .is_some_and(|s| s.add_downloads_to_library)
        {
            self.save_cached_community_icon(asset)?;
        }
        Ok(path)
    }

    pub fn offline_png_stats(&self) -> Result<OfflinePngStats, String> {
        let path = self.store().effective_offline_png_dir();
        check_local_directory(&path)?;
        let mut files = 0usize;
        let mut bytes = 0u64;
        walk_png_stats(&path, 4, &mut files, &mut bytes)?;
        Ok(OfflinePngStats { path, files, bytes })
    }

    pub fn ensure_offline_png_dir(&self) -> Result<PathBuf, String> {
        let path = self.store().effective_offline_png_dir();
        check_local_directory(&path)?;
        fs::create_dir_all(&path)
            .map_err(|e| format!("Couldn't create offline PNG folder: {e}"))?;
        check_local_directory(&path)?;
        Ok(path)
    }

    fn save_cached_community_icon(&self, asset: Entry) -> Result<LibraryIconView, String> {
        // Save never fetches. A vetted cached copy remains usable with all
        // online switches off, and My Icons keeps its own durable copy.
        let (bytes, _) = ensure_cached(self.store(), asset, false, |_, _| unreachable!())?;
        // The general library can deduplicate against preserved external
        // assets. This path promises an independent managed offline copy:
        // never silently reuse or rewrite someone’s older external file.
        ensure_managed_library_destination(self.store(), asset)?;
        if let Some(existing) = self
            .store()
            .query_library_icons(&LibraryQuery {
                provider_id: Some(asset.source.id.into()),
                ..Default::default()
            })?
            .into_iter()
            .find(|icon| icon.sha256 == asset.sha && icon.file_exists)
        {
            return Ok(existing);
        }
        let (variant_count, max_dimension, preview) = validate_ico_container(&bytes)?;
        self.store().ensure_provider_registered(
            asset.source.id,
            asset.source.title,
            "community_gallery",
            true,
            true,
            asset.source.license_note,
            Some(asset.source.credit),
        )?;
        let result = self.store().save_icon_to_library(SaveIconInput {
            display_name: asset.name.into(),
            ico_bytes: bytes,
            source_type: "online".into(),
            provider_id: asset.source.id.into(),
            attribution: Some(format!(
                "{} · {} · License: {}",
                asset.source.credit,
                source_url(asset),
                asset.source.license_url
            )),
            original_filename: asset.path.rsplit('/').next().map(str::to_owned),
            source_sha256: Some(asset.sha.into()),
            preview_data_url: Some(encode_png_data_url(&preview)?),
            max_dimension,
            variant_count,
            source_format: "ico".into(),
            preserved_original_ico: true,
            // A generic imported icon can share the asset without losing its
            // own identity or suppressing this source’s attribution.
            skip_if_duplicate: false,
            ..Default::default()
        })?;
        Ok(result.icon)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        commands::{color_icons::encode_multi_res_ico, undo::PORTABLE_ICON_FILENAME},
        storage::paths::AppPaths,
    };
    use image::Rgba;
    use std::cell::Cell;

    fn fixture() -> (tempfile::TempDir, NativeBridge) {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::with_roots(dir.path().join("app"), dir.path().join("legacy"));
        (dir, NativeBridge::open_with_paths(paths).unwrap())
    }

    fn synthetic(value: u8, id: &'static str, path: &'static str) -> (Entry, Vec<u8>) {
        let pixels = RgbaImage::from_pixel(256, 256, Rgba([value, 83, 29, 127]));
        let bytes = encode_multi_res_ico(&pixels).unwrap();
        let sha = Box::leak(sha256_hex(&bytes).into_boxed_str());
        (
            Entry {
                id,
                name: "Fixture Artwork",
                path,
                source: &SAMEERA,
                bytes: bytes.len() as u64,
                sha,
                group: Group::Everyday,
            },
            bytes,
        )
    }

    fn opt_in(bridge: &NativeBridge) {
        bridge.set_community_source_enabled(true).unwrap();
        bridge
            .set_community_global_setting(GlobalSetting::OfflineLock(false))
            .unwrap();
    }

    #[test]
    fn approved_catalog_lists_only_reviewed_art_and_search_is_local() {
        let (_dir, bridge) = fixture();
        let page = bridge.community_gallery_page(None, "", 0, false).unwrap();
        assert!(page.access.offline_lock && !page.access.opted_in);
        assert!(page.items.iter().all(|item| item.preview.is_none()));
        assert_eq!(
            (page.reviewed_total, page.total, page.items.len()),
            (70, 70, PAGE_SIZE)
        );
        assert_eq!(page.groups.len(), 6);
        assert!(!cache_root(bridge.store(), &SAMEERA).unwrap().exists());
        assert!(entry("nintendo").is_err());
        assert!(entry("numpad-macros").is_err());
        assert!(entry("drive-setup").is_err());
        let second = bridge
            .community_gallery_page(None, "", PAGE_SIZE, false)
            .unwrap();
        assert_ne!(page.items[0].id, second.items[0].id);
        let result = bridge
            .community_gallery_page(Some(Group::Travel), "travel bicycle", 0, false)
            .unwrap();
        assert_eq!(result.total, 1);
        assert_eq!(result.items[0].id, "transport-bicycle");
        let downloaded = bridge.community_gallery_page(None, "", 0, true).unwrap();
        assert_eq!(downloaded.total, 0);
        assert!(downloaded.items.is_empty());
        assert_eq!(
            asset_url(entry("transport-bicycle").unwrap()),
            format!(
                "https://raw.githubusercontent.com/sameerasw/folder-icons/{SAMEERA_REVISION}/ICO/transport-bicycle.ico"
            )
        );
    }

    #[test]
    fn no_request_without_both_opt_in_and_offline_lock_permission() {
        let (_dir, bridge) = fixture();
        let (asset, bytes) = synthetic(15, "fixture-a", "ICO/fixture-a.ico");
        let tries = Cell::new(0);
        let fetch = |url: &str, policy: &DownloadPolicy| {
            tries.set(tries.get() + 1);
            assert_eq!(url, asset_url(asset));
            assert_eq!(policy.allowed_hosts, [RAW_HOST]);
            assert!(policy.require_https && policy.block_private_ips);
            assert_eq!(policy.max_redirects, 0);
            assert_eq!(policy.max_bytes, asset.bytes + 1);
            Ok(bytes.clone())
        };
        let err = ensure_cached(bridge.store(), asset, true, fetch).unwrap_err();
        assert!(err.contains("Offline Lock"));
        bridge
            .set_community_global_setting(GlobalSetting::OfflineLock(false))
            .unwrap();
        assert!(ensure_cached(bridge.store(), asset, true, fetch).is_err());
        bridge
            .set_community_global_setting(GlobalSetting::OfflineLock(true))
            .unwrap();
        bridge.set_community_source_enabled(true).unwrap();
        assert!(ensure_cached(bridge.store(), asset, true, fetch).is_err());
        bridge
            .set_community_global_setting(GlobalSetting::OfflineLock(false))
            .unwrap();
        bridge
            .set_community_global_setting(GlobalSetting::HideOnline(true))
            .unwrap();
        assert!(ensure_cached(bridge.store(), asset, true, fetch).is_err());
        assert_eq!(tries.get(), 0);
        bridge
            .set_community_global_setting(GlobalSetting::HideOnline(false))
            .unwrap();
        assert!(ensure_cached(bridge.store(), asset, true, fetch).unwrap().1);
        assert_eq!(tries.get(), 1);
        bridge.set_community_source_enabled(false).unwrap();
        bridge
            .set_community_global_setting(GlobalSetting::OfflineLock(true))
            .unwrap();
        assert_eq!(
            ensure_cached(bridge.store(), asset, false, fetch).unwrap(),
            (bytes, false)
        );
        assert_eq!(tries.get(), 1);
    }

    #[test]
    fn pins_size_and_hash_before_writing_and_repairs_only_on_request() {
        let (_dir, bridge) = fixture();
        opt_in(&bridge);
        let (asset, expected) = synthetic(14, "fixture-a", "ICO/fixture-a.ico");
        let (_, different) = synthetic(25, "fixture-b", "ICO/fixture-b.ico");
        let dest = cache_file(&cache_root(bridge.store(), &SAMEERA).unwrap(), asset);
        let wrong = ensure_cached(bridge.store(), asset, true, |_, _| Ok(different.clone()));
        assert!(wrong.unwrap_err().contains("doesn’t match"));
        assert!(!dest.exists());
        ensure_cached(bridge.store(), asset, true, |_, _| Ok(expected.clone())).unwrap();
        fs::write(&dest, &different).unwrap();
        assert!(ensure_cached(bridge.store(), asset, false, |_, _| unreachable!()).is_err());
        assert_eq!(fs::read(&dest).unwrap(), different);
        assert!(
            ensure_cached(bridge.store(), asset, true, |_, _| Ok(expected.clone()))
                .unwrap()
                .1
        );
        assert_eq!(fs::read(&dest).unwrap(), expected);
    }

    #[test]
    fn responsive_page_sizing_never_downloads_and_clamps_limits() {
        let (_dir, bridge) = fixture();
        let page = bridge
            .community_gallery_page_sized(None, "", 0, false, 42)
            .unwrap();
        assert_eq!(page.items.len(), 42);
        assert!(page.items.iter().all(|a| a.preview.is_none()));
        assert_eq!(
            bridge
                .community_gallery_page_sized(None, "", 0, false, 0)
                .unwrap()
                .items
                .len(),
            1
        );
        assert!(
            bridge
                .community_gallery_page_sized(None, "", 0, false, usize::MAX)
                .unwrap()
                .items
                .len()
                <= MAX_PAGE_SIZE
        );
    }

    #[test]
    fn simultaneous_preview_requests_for_one_asset_share_the_cache_fill() {
        use std::sync::{Barrier, atomic::AtomicUsize};
        let (_dir, bridge) = fixture();
        let (asset, bytes) = synthetic(18, "fixture-shared", "ICO/fixture-shared.ico");
        let fetches = AtomicUsize::new(0);
        let start = Barrier::new(2);
        std::thread::scope(|scope| {
            let load = || {
                start.wait();
                bridge
                    .community_thumbnail_with(asset, |_, _| {
                        fetches.fetch_add(1, Ordering::Relaxed);
                        Ok(bytes.clone())
                    })
                    .unwrap()
            };
            let a = scope.spawn(load);
            let b = scope.spawn(load);
            assert_eq!(a.join().unwrap(), b.join().unwrap());
        });
        assert_eq!(fetches.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn left_sameera_view_cannot_start_requests_or_publish_late_response() {
        let (_dir, bridge) = fixture();
        let (asset, bytes) = synthetic(37, "fixture-cancel", "ICO/fixture-cancel.ico");
        let active = Cell::new(false);
        assert_eq!(
            bridge.community_thumbnail_while_with(
                asset,
                || active.get(),
                |_, _| panic!("already outside viewport")
            ),
            Err(ThumbnailFailure::Unavailable)
        );
        active.set(true);
        assert_eq!(
            bridge.community_thumbnail_while_with(
                asset,
                || active.get(),
                |_, _| {
                    active.set(false);
                    Ok(bytes)
                }
            ),
            Err(ThumbnailFailure::Unavailable)
        );
        let path = cache_file(&cache_root(bridge.store(), asset.source).unwrap(), asset);
        assert!(!path.exists());
    }

    #[test]
    fn visible_thumbnail_is_approved_only_cache_first_and_never_adds_to_library() {
        let (_dir, bridge) = fixture();
        let (asset, bytes) = synthetic(20, "fixture-thumb", "ICO/fixture-thumb.ico");
        let invalid = bridge.community_thumbnail("folder11:example");
        assert_eq!(invalid.unwrap_err(), ThumbnailFailure::Unavailable);
        let before = bridge.library(&LibraryQuery::default()).unwrap().len();
        assert_eq!(
            bridge
                .community_thumbnail_with(asset, |_, _| Err("network offline".into()))
                .unwrap_err(),
            ThumbnailFailure::Transport
        );
        let img = bridge
            .community_thumbnail_with(asset, |url, policy| {
                assert_eq!(url, asset_url(asset));
                assert_eq!(policy.max_redirects, 0);
                Ok(bytes.clone())
            })
            .unwrap();
        assert!(img.width() <= 144 && img.height() <= 144);
        bridge
            .set_community_global_setting(GlobalSetting::HideOnline(true))
            .unwrap();
        assert_eq!(
            bridge
                .community_thumbnail_with(asset, |_, _| panic!("cached thumbnail connected"))
                .unwrap(),
            img
        );
        let (missing, _) = synthetic(40, "hidden", "ICO/hidden.ico");
        assert_eq!(
            bridge
                .community_thumbnail_with(missing, |_, _| panic!("hidden source connected"))
                .unwrap_err(),
            ThumbnailFailure::Unavailable
        );
        assert_eq!(
            before,
            bridge.library(&LibraryQuery::default()).unwrap().len()
        );
    }

    #[test]
    fn reviewed_selection_uses_cache_first_without_requiring_offline_unlock() {
        let (_dir, bridge) = fixture();
        let (asset, bytes) = synthetic(30, "fixture-auto", "ICO/fixture-auto.ico");
        let state = bridge.community_access().unwrap();
        assert!(state.offline_lock && !state.opted_in);
        assert!(
            ensure_cached_with(bridge.store(), asset, true, true, |url, policy| {
                assert_eq!(url, asset_url(asset));
                assert_eq!(policy.max_redirects, 0);
                Ok(bytes.clone())
            })
            .unwrap()
            .1
        );
        bridge
            .set_community_global_setting(GlobalSetting::HideOnline(true))
            .unwrap();
        assert_eq!(
            ensure_cached_with(bridge.store(), asset, true, true, |_, _| panic!(
                "Cached icon must not connect"
            ))
            .unwrap(),
            (bytes, false)
        );
        let (missing, _) = synthetic(20, "fixture-missing", "ICO/fixture-missing.ico");
        assert!(
            ensure_cached_with(bridge.store(), missing, true, true, |_, _| panic!(
                "Hidden online source must not connect"
            ))
            .is_err()
        );
    }

    #[test]
    fn download_cancel_preserves_verified_progress_without_fetching_next() {
        let (_dir, bridge) = fixture();
        opt_in(&bridge);
        let (first, a) = synthetic(20, "fixture-a", "ICO/fixture-a.ico");
        let (second, _) = synthetic(30, "fixture-b", "ICO/fixture-b.ico");
        let report = bridge
            .download_community_assets(&[first, second], false, |url, _| {
                assert_eq!(url, asset_url(first));
                bridge.cancel();
                Ok(a.clone())
            })
            .unwrap();
        assert_eq!(report.downloaded, 1);
        assert!(report.cancelled);
        assert!(report.failures.is_empty());
        let root = cache_root(bridge.store(), &SAMEERA).unwrap();
        assert_eq!(fs::read(cache_file(&root, first)).unwrap(), a);
        assert!(!cache_file(&root, second).exists());
    }

    #[test]
    fn offline_save_keeps_exact_provenance_and_applies_after_cache_removal() {
        let (dir, bridge) = fixture();
        opt_in(&bridge);
        let (asset, bytes) = synthetic(22, "fixture-a", "ICO/fixture-a.ico");
        ensure_cached(bridge.store(), asset, true, |_, _| Ok(bytes.clone())).unwrap();
        bridge.set_community_source_enabled(false).unwrap();
        bridge
            .set_community_global_setting(GlobalSetting::OfflineLock(true))
            .unwrap();
        let saved = bridge.save_cached_community_icon(asset).unwrap();
        assert_eq!(saved.provider_id, SAMEERA_PROVIDER_ID);
        let attribution = saved.attribution.unwrap();
        assert!(attribution.contains(&source_url(asset)) && attribution.contains(SAMEERA_LICENSE));
        assert!(saved.preserved_original_ico && saved.design_json.is_none());
        assert_eq!(
            bridge.save_cached_community_icon(asset).unwrap().id,
            saved.id
        );
        let root = cache_root(bridge.store(), &SAMEERA).unwrap();
        fs::remove_file(cache_file(&root, asset)).unwrap();
        let target = dir.path().join("disposable folder");
        fs::create_dir(&target).unwrap();
        let applied = bridge
            .apply_library(&target, &saved.id, false, true)
            .unwrap();
        assert_eq!(applied.succeeded, 1);
        assert_eq!(
            fs::read(target.join(PORTABLE_ICON_FILENAME)).unwrap(),
            bytes
        );
        assert_eq!(
            bridge.undo(Some(&applied.operation_id)).unwrap().status,
            "completed"
        );
        assert!(!target.join(PORTABLE_ICON_FILENAME).exists());
    }

    #[test]
    fn refuses_to_reuse_an_equal_legacy_asset_as_a_managed_copy() {
        let (dir, bridge) = fixture();
        opt_in(&bridge);
        let (asset, bytes) = synthetic(22, "fixture-a", "ICO/fixture-a.ico");
        let external = dir.path().join("original.ico");
        fs::write(&external, &bytes).unwrap();
        let original = bridge
            .store()
            .save_icon_to_library(SaveIconInput {
                display_name: "Original".into(),
                provider_id: "local-library".into(),
                source_type: "legacy_imported".into(),
                legacy_preserved_path: Some(external.clone()),
                ico_bytes: bytes.clone(),
                ..Default::default()
            })
            .unwrap()
            .icon;
        assert!(original.is_legacy_preserved);
        ensure_cached(bridge.store(), asset, true, |_, _| Ok(bytes.clone())).unwrap();
        assert!(
            bridge
                .save_cached_community_icon(asset)
                .unwrap_err()
                .contains("external or legacy")
        );
        assert_eq!(fs::read(external).unwrap(), bytes);
    }

    #[cfg(unix)]
    #[test]
    fn cache_rejects_symlinked_icon_even_if_the_bytes_match() {
        let (dir, bridge) = fixture();
        opt_in(&bridge);
        let (asset, bytes) = synthetic(22, "fixture-a", "ICO/fixture-a.ico");
        let original = dir.path().join("outside-cache.ico");
        fs::write(&original, &bytes).unwrap();
        let root = cache_root(bridge.store(), &SAMEERA).unwrap();
        fs::create_dir_all(&root).unwrap();
        std::os::unix::fs::symlink(&original, cache_file(&root, asset)).unwrap();
        let bad = ensure_cached(bridge.store(), asset, true, |_, _| {
            panic!("no network fallback")
        });
        assert!(bad.unwrap_err().contains("link"));
        assert_eq!(fs::read(original).unwrap(), bytes);
    }

    #[test]
    fn offline_png_export_sanitizes_names_and_reports_stats() {
        let (_dir, bridge) = fixture();
        let (mut asset, bytes) = synthetic(22, "con", "ICO/con.ico");
        asset.name = "CON: ../Test?".into();
        let path = write_asset_png(bridge.store(), asset, &bytes).unwrap();
        assert!(path.starts_with(bridge.store().paths.offline_png_dir()));
        assert_eq!(path.extension().and_then(|e| e.to_str()), Some("png"));
        let filename = path.file_stem().and_then(|n| n.to_str()).unwrap();
        assert!(!filename.contains([':', '/', '\\', '?']));
        assert!(!filename.contains(".."));
        let stats = bridge.offline_png_stats().unwrap();
        assert_eq!(stats.files, 1);
        assert!(stats.bytes > 0);
        assert_eq!(sanitize_segment("CON"), "_CON");
        assert_eq!(sanitize_segment("Work & Study"), "Work & Study");
    }

    #[test]
    fn custom_offline_png_dir_and_library_sync_on_download() {
        let (dir, bridge) = fixture();
        opt_in(&bridge);
        let custom = dir.path().join("custom_pngs");
        let mut settings = bridge.store().get_library_settings().unwrap();
        settings.offline_png_dir = Some(custom.to_string_lossy().into_owned());
        settings.add_downloads_to_library = true;
        bridge.store().save_library_settings(&settings).unwrap();

        let (asset, bytes) = synthetic(33, "fixture-sync", "ICO/fixture-sync.ico");
        let report = bridge
            .download_community_assets(&[asset], true, |_, _| Ok(bytes.clone()))
            .unwrap();
        assert_eq!(report.downloaded, 1);
        let stats = bridge.offline_png_stats().unwrap();
        assert_eq!(stats.path, custom);
        assert_eq!(stats.files, 1);
    }
}
