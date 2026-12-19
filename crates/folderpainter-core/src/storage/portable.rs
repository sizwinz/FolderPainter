use crate::storage::library::LibrarySettings;
use crate::storage::paths::AppPaths;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const PORTABLE_INI_NAME: &str = "portable.ini";
pub const ALT_PORTABLE_INI_NAME: &str = "FolderPainter.ini";
pub const PORTABLE_MARKER_NAME: &str = ".portable";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PortableStatusInfo {
    pub is_portable: bool,
    pub ini_path: Option<String>,
    pub data_root: String,
}

pub fn portable_status_from_paths(paths: &AppPaths) -> PortableStatusInfo {
    PortableStatusInfo {
        is_portable: paths.portable_ini_path.is_some(),
        ini_path: paths
            .portable_ini_path
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned()),
        data_root: paths.data_root.to_string_lossy().into_owned(),
    }
}

pub fn portable_webview_data_dir(paths: &AppPaths) -> Option<PathBuf> {
    paths
        .portable_ini_path
        .as_ref()
        .map(|_| paths.data_root.join("webview2"))
}

pub fn detect_portable_ini(exe_dir: &Path, force_portable: bool) -> Option<PathBuf> {
    let primary = exe_dir.join(PORTABLE_INI_NAME);
    if primary.exists() {
        return Some(primary);
    }
    let alt = exe_dir.join(ALT_PORTABLE_INI_NAME);
    if alt.exists() {
        return Some(alt);
    }
    if force_portable || exe_dir.join(PORTABLE_MARKER_NAME).exists() {
        return Some(primary);
    }
    None
}

fn parse_bool(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

pub fn apply_ini_overrides(settings: &mut LibrarySettings, ini_text: &str) {
    let mut in_settings = false;
    for raw_line in ini_text.lines() {
        let line = raw_line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let section = line[1..line.len() - 1].trim();
            in_settings = section.eq_ignore_ascii_case("Settings");
            continue;
        }
        if !in_settings {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let val = v.trim();
        match key.as_str() {
            "default_workspace" if !val.is_empty() => settings.default_workspace = val.to_string(),
            "disable_all_online_providers" => {
                if let Some(b) = parse_bool(val) {
                    settings.disable_all_online_providers = b;
                }
            }
            "hide_builtin_collections" => {
                if let Some(b) = parse_bool(val) {
                    settings.hide_builtin_collections = b;
                }
            }
            "hide_online_collections" => {
                if let Some(b) = parse_bool(val) {
                    settings.hide_online_collections = b;
                }
            }
            "community_catalog_url" => {
                settings.community_catalog_url = if val.is_empty() {
                    None
                } else {
                    Some(val.to_string())
                };
            }
            "language" if !val.is_empty() => settings.language = val.to_string(),
            "theme" if !val.is_empty() => settings.theme = val.to_string(),
            "auto_check_updates" => {
                if let Some(b) = parse_bool(val) {
                    settings.auto_check_updates = b;
                }
            }
            "confirm_before_destructive" => {
                if let Some(b) = parse_bool(val) {
                    settings.confirm_before_destructive = b;
                }
            }
            "default_import_recursive" => {
                if let Some(b) = parse_bool(val) {
                    settings.default_import_recursive = b;
                }
            }
            "default_skip_duplicates" => {
                if let Some(b) = parse_bool(val) {
                    settings.default_skip_duplicates = b;
                }
            }
            "reduced_motion" => {
                if let Some(b) = parse_bool(val) {
                    settings.reduced_motion = b;
                }
            }
            "high_contrast_focus" => {
                if let Some(b) = parse_bool(val) {
                    settings.high_contrast_focus = b;
                }
            }
            "hide_legacy_discovery_banner" => {
                if let Some(b) = parse_bool(val) {
                    settings.hide_legacy_discovery_banner = b;
                }
            }
            _ => {}
        }
    }
}

fn sanitize_ini_value(raw: &str) -> String {
    raw.replace(['\r', '\n'], " ").trim().to_string()
}

pub fn render_settings_ini(settings: &LibrarySettings) -> String {
    format!(
        "; FolderPainter portable preferences\r\n\
; Keeping this file next to folderpainter.exe enables portable mode.\r\n\
\r\n\
[Settings]\r\n\
default_workspace={}\r\n\
disable_all_online_providers={}\r\n\
hide_builtin_collections={}\r\n\
hide_online_collections={}\r\n\
community_catalog_url={}\r\n\
language={}\r\n\
theme={}\r\n\
auto_check_updates={}\r\n\
confirm_before_destructive={}\r\n\
default_import_recursive={}\r\n\
default_skip_duplicates={}\r\n\
reduced_motion={}\r\n\
high_contrast_focus={}\r\n\
hide_legacy_discovery_banner={}\r\n",
        sanitize_ini_value(&settings.default_workspace),
        settings.disable_all_online_providers,
        settings.hide_builtin_collections,
        settings.hide_online_collections,
        sanitize_ini_value(settings.community_catalog_url.as_deref().unwrap_or("")),
        sanitize_ini_value(&settings.language),
        sanitize_ini_value(&settings.theme),
        settings.auto_check_updates,
        settings.confirm_before_destructive,
        settings.default_import_recursive,
        settings.default_skip_duplicates,
        settings.reduced_motion,
        settings.high_contrast_focus,
        settings.hide_legacy_discovery_banner,
    )
}

pub fn ensure_portable_ini_initialized(
    ini_path: &Path,
    defaults: &LibrarySettings,
) -> Result<(), String> {
    if !ini_path.exists() {
        write_portable_settings(ini_path, defaults)?;
    }
    Ok(())
}

pub fn read_portable_settings(ini_path: &Path, mut base: LibrarySettings) -> LibrarySettings {
    if let Ok(text) = fs::read_to_string(ini_path) {
        apply_ini_overrides(&mut base, &text);
    }
    base
}

pub fn write_portable_settings(ini_path: &Path, settings: &LibrarySettings) -> Result<(), String> {
    if let Some(parent) = ini_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed creating portable config directory: {e}"))?;
    }
    let body = render_settings_ini(settings);
    fs::write(ini_path, body).map_err(|e| {
        format!(
            "Failed writing portable settings {}: {e}",
            ini_path.display()
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_portable_ini_detection_and_roundtrip() {
        let dir = tempdir().unwrap();
        assert!(detect_portable_ini(dir.path(), false).is_none());
        assert_eq!(
            detect_portable_ini(dir.path(), true),
            Some(dir.path().join(PORTABLE_INI_NAME))
        );

        let marker = dir.path().join(PORTABLE_MARKER_NAME);
        fs::write(&marker, "").unwrap();
        assert_eq!(
            detect_portable_ini(dir.path(), false),
            Some(dir.path().join(PORTABLE_INI_NAME))
        );
        fs::remove_file(&marker).unwrap();

        let ini_path = dir.path().join(PORTABLE_INI_NAME);
        let original = LibrarySettings {
            default_workspace: "my_library".to_string(),
            disable_all_online_providers: false,
            language: "de".to_string(),
            theme: "dark".to_string(),
            reduced_motion: true,
            ..LibrarySettings::default()
        };
        write_portable_settings(&ini_path, &original).unwrap();
        assert_eq!(
            detect_portable_ini(dir.path(), false),
            Some(ini_path.clone())
        );

        let loaded = read_portable_settings(&ini_path, LibrarySettings::default());
        assert_eq!(loaded.default_workspace, "my_library");
        assert!(!loaded.disable_all_online_providers);
        assert_eq!(loaded.language, "de");
        assert_eq!(loaded.theme, "dark");
        assert!(loaded.reduced_motion);
    }

    #[test]
    fn test_portable_store_initializes_and_roundtrips_ini_overrides() {
        use crate::storage::db::StorageStore;
        use crate::storage::paths::AppPaths;

        let dir = tempdir().unwrap();
        let ini_path = dir.path().join(PORTABLE_INI_NAME);
        assert!(!ini_path.exists());

        let paths = AppPaths::portable(dir.path(), ini_path.clone());
        let store = StorageStore::open(paths.clone()).unwrap();
        assert!(
            ini_path.exists(),
            "Opening StorageStore in portable mode should create portable.ini if missing"
        );

        let mut updated = store.get_library_settings().unwrap();
        updated.community_catalog_url = Some("https://example.org/packs.json".to_string());
        updated.theme = "system".to_string();
        store.save_library_settings(&updated).unwrap();

        let disk_ini = fs::read_to_string(&ini_path).unwrap();
        assert!(disk_ini.contains("community_catalog_url=https://example.org/packs.json"));

        // Simulating moving portable.ini to a clean folder without SQLite metadata
        let fresh_dir = tempdir().unwrap();
        let fresh_ini = fresh_dir.path().join(PORTABLE_INI_NAME);
        fs::write(&fresh_ini, &disk_ini).unwrap();
        let fresh_store =
            StorageStore::open(AppPaths::portable(fresh_dir.path(), fresh_ini)).unwrap();
        let reloaded = fresh_store.get_library_settings().unwrap();
        assert_eq!(
            reloaded.community_catalog_url.as_deref(),
            Some("https://example.org/packs.json")
        );
        assert_eq!(reloaded.theme, "system");
    }

    #[test]
    fn test_portable_status_and_webview_data_dir() {
        use crate::storage::paths::AppPaths;

        let dir = tempdir().unwrap();
        let installed = AppPaths::with_roots(dir.path().join("app"), dir.path().join("legacy"));
        let installed_status = portable_status_from_paths(&installed);
        assert!(!installed_status.is_portable);
        assert_eq!(installed_status.ini_path, None);
        assert_eq!(portable_webview_data_dir(&installed), None);

        let ini_path = dir.path().join(PORTABLE_INI_NAME);
        let portable = AppPaths::portable(dir.path(), ini_path.clone());
        let portable_status = portable_status_from_paths(&portable);
        assert!(portable_status.is_portable);
        assert_eq!(
            portable_status.ini_path.as_deref(),
            Some(ini_path.to_string_lossy().as_ref())
        );
        assert_eq!(
            portable_webview_data_dir(&portable),
            Some(portable.data_root.join("webview2"))
        );
    }
}
