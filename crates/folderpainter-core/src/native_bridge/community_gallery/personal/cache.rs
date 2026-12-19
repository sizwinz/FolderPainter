//! Bounded, revision-specific storage inside the isolated personal profile.
use super::{
    MAX_ENTRIES, MAX_ICO, MAX_METADATA, PersonalCatalog, PersonalItem, Provider,
    check_local_directory, git_blob_sha, hex40, is_reparse_point_or_symlink,
    personal_no_export_key, sha256_hex, valid_ico_path,
};
use crate::storage::db::StorageStore;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

// Content-addressed by pinned Git blob SHA so large catalogs (1,720+ icons)
// do not thrash a tiny direct-mapped slot table.
const STRIPE_COUNT: usize = 64;
const MAX_CACHED_BLOBS: usize = 2_048;
const SLOT_BYTES: u64 = MAX_ICO;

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

fn trim_blob_cache(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut blobs = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with("blob-") || !name.ends_with(".ico") {
            continue;
        }
        let path = entry.path();
        if let Ok(meta) = fs::symlink_metadata(&path)
            && meta.is_file()
            && !is_reparse_point_or_symlink(&path)
        {
            let modified = meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            blobs.push((modified, path));
        }
    }
    if blobs.len() <= MAX_CACHED_BLOBS {
        return;
    }
    blobs.sort_by_key(|(modified, _)| *modified);
    let excess = blobs.len() - MAX_CACHED_BLOBS;
    for (_, path) in blobs.into_iter().take(excess) {
        let _ = fs::remove_file(path);
    }
}

pub(super) fn read_icon(store: &StorageStore, item: &PersonalItem) -> Option<Vec<u8>> {
    if item.size > SLOT_BYTES {
        return None;
    }
    let bytes = read_file(&icon_path(store, item).ok()?, item.size)?;
    (bytes.len() as u64 == item.size && git_blob_sha(&bytes) == item.git_blob).then_some(bytes)
}

pub(super) fn write_icon(
    store: &StorageStore,
    item: &PersonalItem,
    bytes: &[u8],
    permitted: impl Fn() -> Result<(), String>,
) -> Result<(), String> {
    if item.size > SLOT_BYTES {
        return Ok(());
    }
    let path = icon_path(store, item)?;
    // Protect against a byte-identical import alias before publishing raw bytes
    // under the cache path. No library or pack row is created.
    store.set_meta(&personal_no_export_key(&sha256_hex(bytes)), "1")?;
    permitted()?;
    publish(&path, bytes, permitted)?;
    if let Some(parent) = path.parent() {
        trim_blob_cache(parent);
    }
    Ok(())
}
