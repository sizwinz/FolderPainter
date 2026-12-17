#[cfg(feature = "tauri-shell")]
use crate::shell::notify;
use std::fs;
use std::path::Path;

pub fn repair_icon_cache_in_dir(local_app_data: &Path) -> u32 {
    let mut cleaned_files = 0u32;
    let legacy_cache = local_app_data.join("IconCache.db");
    if legacy_cache.exists() && fs::remove_file(legacy_cache).is_ok() {
        cleaned_files += 1;
    }

    let explorer_cache_dir = local_app_data
        .join("Microsoft")
        .join("Windows")
        .join("Explorer");
    if explorer_cache_dir.exists()
        && let Ok(entries) = fs::read_dir(explorer_cache_dir)
    {
        for entry in entries.flatten() {
            let path = entry.path();
            if let Some(name) = path.file_name().and_then(|n| n.to_str())
                && (name.starts_with("iconcache") || name.starts_with("thumbcache"))
                && fs::remove_file(&path).is_ok()
            {
                cleaned_files += 1;
            }
        }
    }
    cleaned_files
}

#[cfg(feature = "tauri-shell")]
#[tauri::command(async)]
pub async fn repair_icon_cache() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let cleaned_files = dirs::data_local_dir()
            .map(|dir| repair_icon_cache_in_dir(&dir))
            .unwrap_or(0);
        notify::broadcast_icon_repair();
        Ok(format!(
            "Shell icon cache successfully rebuilt (cleaned {} cache databases).",
            cleaned_files
        ))
    })
    .await
    .map_err(|e| format!("Repair icon cache task failed: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_repair_icon_cache_executes_isolated() {
        let tmp = tempfile::tempdir().unwrap();
        let explorer_dir = tmp
            .path()
            .join("Microsoft")
            .join("Windows")
            .join("Explorer");
        fs::create_dir_all(&explorer_dir).unwrap();
        fs::write(tmp.path().join("IconCache.db"), b"cache").unwrap();
        fs::write(explorer_dir.join("iconcache_256.db"), b"cache").unwrap();
        fs::write(explorer_dir.join("keep_other.dat"), b"keep").unwrap();

        let removed = repair_icon_cache_in_dir(tmp.path());
        assert_eq!(removed, 2);
        assert!(explorer_dir.join("keep_other.dat").exists());
    }
}
