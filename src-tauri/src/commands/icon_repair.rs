use crate::shell::notify;
use std::fs;
use std::path::Path;

fn remove_cache_files(local_app_data: &Path) -> usize {
    let legacy = usize::from(fs::remove_file(local_app_data.join("IconCache.db")).is_ok());
    let modern = local_app_data.join("Microsoft").join("Windows").join("Explorer");
    let Ok(entries) = fs::read_dir(modern) else { return legacy };
    legacy + entries.flatten().filter(|entry| {
        let name = entry.file_name();
        let matches = name.to_str().is_some_and(|name| {
            name.starts_with("iconcache") || name.starts_with("thumbcache")
        });
        matches && fs::remove_file(entry.path()).is_ok()
    }).count()
}

#[tauri::command(async)]
pub fn repair_icon_cache() -> Result<String, String> {
    let cleaned_files = dirs::data_local_dir().as_deref().map_or(0, remove_cache_files);
    notify::broadcast_icon_repair();

    Ok(format!(
        "Shell icon cache successfully rebuilt (cleaned {} cache databases).",
        cleaned_files
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_repair_only_removes_icon_and_thumbnail_caches() {
        let root = std::env::temp_dir().join(format!("folderpainter-icon-repair-{}", std::process::id()));
        let explorer = root.join("Microsoft").join("Windows").join("Explorer");
        fs::create_dir_all(&explorer).unwrap();
        let keep = explorer.join("settings.db");
        fs::write(root.join("IconCache.db"), []).unwrap();
        fs::write(explorer.join("iconcache_32.db"), []).unwrap();
        fs::write(explorer.join("thumbcache_32.db"), []).unwrap();
        fs::write(&keep, []).unwrap();
        assert_eq!(remove_cache_files(&root), 3);
        assert!(keep.is_file());
        assert_eq!(remove_cache_files(&root), 0);
        fs::remove_file(keep).unwrap();
        fs::remove_dir(&explorer).unwrap();
        fs::remove_dir(explorer.parent().unwrap()).unwrap();
        fs::remove_dir(root.join("Microsoft")).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
