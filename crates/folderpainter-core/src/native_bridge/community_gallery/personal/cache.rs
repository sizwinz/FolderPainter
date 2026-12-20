//! Bounded, revision-specific storage inside the isolated personal profile.
use super::{
    MAX_ENTRIES, MAX_ICO, MAX_METADATA, PersonalCatalog, PersonalItem, Provider,
    check_local_directory, git_blob_sha, hex40, is_reparse_point_or_symlink,
    personal_no_export_key, sha256_hex, valid_ico_path,
};
use crate::storage::db::StorageStore;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
};

// Content-addressed by pinned Git blob SHA so large catalogs (1,720+ icons)
// do not thrash a tiny direct-mapped slot table.
const STRIPE_COUNT: usize = 64;
const MAX_CACHED_BLOBS: usize = 2_048;
const LEGACY_SLOT_COUNT: usize = 128;
const LEGACY_SLOT_BYTES: u64 = 512 * 1024;
const MAX_BLOB_BYTES: u64 = 128 * 1024 * 1024;
const TRIM_INTERVAL: usize = 16;

// Track each cache directory independently. A first write also repairs an
// oversized cache left by an older version or an interrupted session.
static CACHE_WRITES: LazyLock<Mutex<HashMap<PathBuf, usize>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn trim_due(writes: &mut usize) -> bool {
    let due = *writes == 0;
    *writes = (*writes + 1) % TRIM_INTERVAL;
    due
}

// Deserialization must NOT be exposed for the public PersonalItem token;
// only the pinned network parser and the verified private cache construct it.
#[derive(Deserialize, Serialize)]
struct StoredCatalog {
    provider: Provider,
    items: Vec<StoredItem>,
}

#[derive(Deserialize, Serialize)]
struct StoredItem {
    path: String,
    name: String,
    category: String,
    author: String,
    tags: Vec<String>,
    size: u64,
    git_blob: String,
}

impl From<&PersonalItem> for StoredItem {
    fn from(item: &PersonalItem) -> Self {
        Self {
            path: item.path.clone(),
            name: item.name.clone(),
            category: item.category.clone(),
            author: item.author.clone(),
            tags: item.tags.clone(),
            size: item.size,
            git_blob: item.git_blob.clone(),
        }
    }
}

impl StoredCatalog {
    fn into_validated(self, provider: Provider) -> Option<PersonalCatalog> {
        if self.provider != provider || self.items.is_empty() || self.items.len() > MAX_ENTRIES {
            return None;
        }
        let mut items = Vec::with_capacity(self.items.len());
        for stored in self.items {
            let item = PersonalItem {
                provider,
                path: stored.path,
                name: stored.name,
                category: stored.category,
                author: stored.author,
                tags: stored.tags,
                size: stored.size,
                git_blob: stored.git_blob,
            };
            slot(&item).ok()?;
            items.push(item);
        }
        Some(PersonalCatalog { provider, items })
    }
}

fn root(store: &StorageStore, provider: Provider) -> Result<PathBuf, String> {
    let namespace = match provider {
        Provider::Folder11 => "folder11",
        Provider::Minecraft11 => "minecraft11",
    };
    let root = store
        .paths
        .cache_dir()
        .join("personal-community")
        .join(namespace)
        .join(provider.revision());
    check_local_directory(&root)?;
    Ok(root)
}

fn read_file(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > limit || is_reparse_point_or_symlink(path) {
        return None;
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    fs::File::open(path)
        .ok()?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= limit).then_some(bytes)
}

fn publish(
    path: &Path,
    bytes: &[u8],
    permitted: impl Fn() -> Result<(), String>,
) -> Result<(), String> {
    let parent = path.parent().ok_or("Missing cache directory")?;
    fs::create_dir_all(parent).map_err(|e| format!("Creating the personal cache: {e}"))?;
    check_local_directory(parent)?;
    if let Ok(existing) = fs::symlink_metadata(path)
        && (!existing.is_file() || is_reparse_point_or_symlink(path))
    {
        return Err("The personal cache destination is not a plain local file.".into());
    }
    let mut staging = tempfile::NamedTempFile::new_in(parent)
        .map_err(|e| format!("Staging personal cache: {e}"))?;
    staging
        .write_all(bytes)
        .and_then(|_| staging.as_file().sync_all())
        .map_err(|e| format!("Writing personal cache: {e}"))?;
    permitted()?;
    staging
        .persist(path)
        .map_err(|e| format!("Publishing personal cache: {}", e.error))?;
    Ok(())
}

fn catalog_key(provider: Provider) -> String {
    format!(
        "personal_catalog_cache_digest_v1:{}:{}",
        provider.provider_id(),
        provider.revision()
    )
}

pub(super) fn read_catalog(store: &StorageStore, provider: Provider) -> Option<PersonalCatalog> {
    let path = root(store, provider).ok()?.join("pinned-catalog.json");
    let bytes = read_file(&path, MAX_METADATA)?;
    // The digest comes from the profile DB only after the same app validated
    // the exact HTTPS metadata. A changed loose cache file isn't authoritative.
    let digest = store.get_meta(&catalog_key(provider)).ok()??;
    if sha256_hex(&bytes) != digest {
        return None;
    }
    let catalog: StoredCatalog = serde_json::from_slice(&bytes).ok()?;
    catalog.into_validated(provider)
}

pub(super) fn write_catalog(
    store: &StorageStore,
    catalog: &PersonalCatalog,
    permitted: impl Fn() -> Result<(), String>,
) -> Result<(), String> {
    let cached = StoredCatalog {
        provider: catalog.provider,
        items: catalog.items.iter().map(StoredItem::from).collect(),
    };
    let bytes =
        serde_json::to_vec(&cached).map_err(|e| format!("Encoding personal catalog: {e}"))?;
    if bytes.len() as u64 > MAX_METADATA {
        return Err("The catalog exceeds the private cache limit.".into());
    }
    let path = root(store, catalog.provider)?.join("pinned-catalog.json");
    publish(&path, &bytes, permitted)?;
    store.set_meta(&catalog_key(catalog.provider), &sha256_hex(&bytes))
}

pub(super) fn slot(item: &PersonalItem) -> Result<usize, String> {
    if !valid_ico_path(&item.path) || !(1..=MAX_ICO).contains(&item.size) || !hex40(&item.git_blob)
    {
        return Err("This item is not a valid pinned personal icon.".into());
    }
    let prefix = usize::from_str_radix(&item.git_blob[..2], 16)
        .map_err(|_| "The personal icon pin is invalid.")?;
    Ok(prefix % STRIPE_COUNT)
}

fn icon_path(store: &StorageStore, item: &PersonalItem) -> Result<PathBuf, String> {
    slot(item)?;
    Ok(root(store, item.provider)?.join(format!("blob-{}.ico", item.git_blob)))
}

fn trim_blob_cache(dir: &Path, byte_limit: u64, count_limit: usize) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut blobs = Vec::new();
    let mut bytes = 0u64;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name
            .strip_prefix("blob-")
            .and_then(|n| n.strip_suffix(".ico"))
            .is_some_and(hex40)
        {
            continue;
        }
        let path = entry.path();
        if let Ok(meta) = fs::symlink_metadata(&path)
            && meta.is_file()
            && !is_reparse_point_or_symlink(&path)
        {
            let modified = meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            bytes = bytes.saturating_add(meta.len());
            blobs.push((modified, path, meta.len()));
        }
    }
    let mut count = blobs.len();
    if count <= count_limit && bytes <= byte_limit {
        return;
    }
    blobs.sort_unstable_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    for (_, path, len) in blobs {
        if count <= count_limit && bytes <= byte_limit {
            break;
        }
        if fs::remove_file(path).is_ok() {
            count -= 1;
            bytes = bytes.saturating_sub(len);
        }
    }
}

fn read_pinned_icon(path: &Path, item: &PersonalItem) -> Option<Vec<u8>> {
    let bytes = read_file(path, item.size)?;
    (bytes.len() as u64 == item.size && git_blob_sha(&bytes) == item.git_blob).then_some(bytes)
}

fn read_cached_icon(path: &Path, item: &PersonalItem) -> Option<Vec<u8>> {
    read_pinned_icon(path, item).or_else(|| {
        // v0.5.0 direct-mapped slots could contain a different icon. Never
        // return a slot hit unless both its length and pinned blob match.
        if item.size > LEGACY_SLOT_BYTES {
            return None;
        }
        let prefix = usize::from_str_radix(item.git_blob.get(..2)?, 16).ok()?;
        let legacy = path.with_file_name(format!("visible-{:03}.ico", prefix % LEGACY_SLOT_COUNT));
        read_pinned_icon(&legacy, item)
    })
}

pub(super) fn read_icon(store: &StorageStore, item: &PersonalItem) -> Option<Vec<u8>> {
    read_cached_icon(&icon_path(store, item).ok()?, item)
}

pub(super) fn write_icon(
    store: &StorageStore,
    item: &PersonalItem,
    bytes: &[u8],
    permitted: impl Fn() -> Result<(), String>,
) -> Result<(), String> {
    let path = icon_path(store, item)?;
    // Protect against a byte-identical import alias before publishing raw bytes
    // under the cache path. No library or pack row is created.
    store.set_meta(&personal_no_export_key(&sha256_hex(bytes)), "1")?;
    permitted()?;
    publish(&path, bytes, permitted)?;
    if let Some(parent) = path.parent() {
        let mut counters = CACHE_WRITES.lock().unwrap_or_else(|err| err.into_inner());
        if trim_due(counters.entry(parent.to_path_buf()).or_default()) {
            // Leave room for the next batch (at most MAX_ICO per write),
            // so scans stay infrequent without losing the byte limit.
            trim_blob_cache(
                parent,
                MAX_BLOB_BYTES - (TRIM_INTERVAL as u64 - 1) * MAX_ICO,
                MAX_CACHED_BLOBS - (TRIM_INTERVAL - 1),
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_cache_returns_only_the_exact_pinned_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let bytes = b"test pin";
        let item = PersonalItem {
            provider: Provider::Folder11,
            path: "test.ico".into(),
            name: "Test".into(),
            category: "Test".into(),
            author: "Test".into(),
            tags: Vec::new(),
            size: bytes.len() as u64,
            git_blob: git_blob_sha(bytes),
        };
        let path = dir.path().join(format!("blob-{}.ico", item.git_blob));
        let prefix = usize::from_str_radix(&item.git_blob[..2], 16).unwrap();
        let old = dir
            .path()
            .join(format!("visible-{:03}.ico", prefix % LEGACY_SLOT_COUNT));
        fs::write(&old, b"wrongpin").unwrap();
        assert!(read_cached_icon(&path, &item).is_none());
        fs::write(&old, bytes).unwrap();
        assert_eq!(
            read_cached_icon(&path, &item).as_deref(),
            Some(bytes.as_slice())
        );
        fs::write(&path, b"wrongpin").unwrap();
        assert_eq!(
            read_cached_icon(&path, &item).as_deref(),
            Some(bytes.as_slice())
        );
    }

    #[test]
    fn cache_trims_by_bytes_and_count_without_touching_legacy_slots() {
        let dir = tempfile::tempdir().unwrap();
        for n in 0..3 {
            fs::write(dir.path().join(format!("blob-{n:040x}.ico")), [0u8; 16]).unwrap();
        }
        let legacy = dir.path().join("visible-001.ico");
        fs::write(&legacy, [0u8; 16]).unwrap();
        trim_blob_cache(dir.path(), 20, 10);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
        trim_blob_cache(dir.path(), 100, 0);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        assert!(legacy.exists());
    }

    #[test]
    fn scans_on_first_write_and_once_per_batch_afterwards() {
        let mut writes = 0;
        assert!(trim_due(&mut writes));
        for _ in 1..TRIM_INTERVAL {
            assert!(!trim_due(&mut writes));
        }
        assert!(trim_due(&mut writes));
    }
}
