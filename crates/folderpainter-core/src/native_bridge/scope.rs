use super::{NativeBridge, path_text};
use crate::commands::{folder_icon, undo};
use crate::shell::attributes;
use crate::storage::{db::canonical_folder_key, library::sha256_hex};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

pub(super) const SCOPE_CHANGED: &str =
    "The folder selection has changed. Review it again before applying.";

#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub(super) struct FolderStamp {
    location: String,
    // Windows and filesystems that expose the birth time can distinguish a
    // folder that was removed and replaced at the same path.
    created: Option<(u64, u32)>,
    #[cfg(unix)]
    device_and_inode: (u64, u64),
}

pub(super) struct NativeScope {
    pub(super) roots: Vec<PathBuf>,
    pub(super) dirs: Vec<PathBuf>,
    pub(super) skipped_count: usize,
    pub(super) fingerprint: String,
    stamps: HashMap<PathBuf, FolderStamp>,
}

impl NativeScope {
    pub(super) fn check(&self, dir: &Path) -> Result<(), String> {
        if self.stamps.get(dir) != Some(&folder_stamp(dir)?) {
            return Err(SCOPE_CHANGED.into());
        }
        for name in ["desktop.ini", undo::PORTABLE_ICON_FILENAME] {
            if attributes::is_reparse_point_or_symlink(&dir.join(name)) {
                return Err(format!(
                    "Refusing to change linked folder metadata ({name})."
                ));
            }
        }
        Ok(())
    }
}

pub(super) fn folder_stamp(folder: &Path) -> Result<FolderStamp, String> {
    if attributes::is_reparse_point_or_symlink(folder) {
        return Err(format!(
            "Refusing to change a linked folder: {}",
            folder.display()
        ));
    }
    let location = std::fs::canonicalize(folder)
        .map_err(|e| format!("Could not resolve {}: {e}", folder.display()))?;
    let metadata = std::fs::metadata(&location)
        .map_err(|e| format!("Could not inspect {}: {e}", folder.display()))?;
    if !metadata.is_dir() {
        return Err(format!("Not a directory: {}", folder.display()));
    }
    #[cfg(unix)]
    use std::os::unix::fs::MetadataExt;
    Ok(FolderStamp {
        location: path_text(&location)?.to_owned(),
        created: metadata
            .created()
            .ok()
            .and_then(|when| when.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|since| (since.as_secs(), since.subsec_nanos())),
        #[cfg(unix)]
        device_and_inode: (metadata.dev(), metadata.ino()),
    })
}

fn friendly_location(location: &str) -> PathBuf {
    #[cfg(windows)]
    {
        // Use ordinary Explorer paths when they resolve to the same
        // destination. Keep the extended prefix where Windows requires it.
        let friendly = location
            .strip_prefix(r"\\?\UNC\")
            .map(|tail| format!(r"\\{tail}"))
            .or_else(|| location.strip_prefix(r"\\?\").map(str::to_owned));
        if let Some(candidate) = friendly
            && std::fs::canonicalize(&candidate).as_deref().ok() == Some(Path::new(location))
        {
            return PathBuf::from(candidate);
        }
    }
    PathBuf::from(location)
}

pub(super) fn collect_scope(
    selected: &[PathBuf],
    recursive: bool,
    check_cancel: impl Fn() -> Result<(), String>,
) -> Result<NativeScope, String> {
    if selected.is_empty() {
        return Err("Choose at least one destination folder.".into());
    }
    let limit = folder_icon::MAX_RECURSIVE_DIRS;
    if selected.len() > limit {
        return Err(format!(
            "Choose no more than {limit} destination folders at once."
        ));
    }
    let mut roots = Vec::new();
    let mut root_keys = BTreeSet::new();
    let mut skipped_keys = BTreeSet::new();
    let mut stamps = HashMap::<PathBuf, FolderStamp>::new();
    let mut by_key = BTreeMap::<String, PathBuf>::new();
    let mut dirs = Vec::new();
    for root in selected {
        check_cancel()?;
        NativeBridge::validate(root)?;
        let root_stamp = folder_stamp(root)?;
        let location = friendly_location(&root_stamp.location);
        if !root_keys.insert(location.clone()) {
            continue;
        }
        let tree = folder_icon::collect_directories_checked(&location, recursive, &check_cancel)?;
        if folder_stamp(&location)? != root_stamp {
            return Err(SCOPE_CHANGED.into());
        }
        roots.push(location);
        for dir in tree.dirs {
            check_cancel()?;
            let stamp = folder_stamp(&dir)?;
            let key = canonical_folder_key(&stamp.location);
            if let Some(duplicate) = by_key.get(&key) {
                if stamps.get(duplicate) != Some(&stamp) {
                    return Err(format!(
                        "History cannot safely distinguish {} and {}.",
                        duplicate.display(),
                        dir.display()
                    ));
                }
                continue;
            }
            if dirs.len() == limit {
                return Err(format!(
                    "This selection exceeds the {limit}-folder batch limit."
                ));
            }
            let path = if canonical_folder_key(path_text(&dir)?) == key {
                dir
            } else {
                friendly_location(&stamp.location)
            };
            by_key.insert(key, path.clone());
            stamps.insert(path.clone(), stamp);
            dirs.push(path);
        }
        for link in tree.skipped_reparse {
            check_cancel()?;
            skipped_keys.insert(path_text(&link)?.to_owned());
        }
    }
    // Hash the exact writable paths, excluded junctions, explicit roots,
    // and mode. Sorted keys make overlap traversal order irrelevant.
    let unique = by_key
        .values()
        .map(|path| &stamps[path])
        .collect::<Vec<_>>();
    let bytes = serde_json::to_vec(&(recursive, &roots, unique, &skipped_keys))
        .map_err(|e| e.to_string())?;
    Ok(NativeScope {
        roots,
        dirs,
        skipped_count: skipped_keys.len(),
        fingerprint: sha256_hex(&bytes),
        stamps,
    })
}
