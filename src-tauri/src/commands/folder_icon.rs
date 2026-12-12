use crate::shell::{attributes, desktop_ini, notify};
use crate::storage::db::canonical_folder_key;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const MAX_RECURSIVE_DIRS: usize = 5000;
pub const MAX_TRAVERSAL_DEPTH: usize = 64;

pub struct LaunchFolderState(pub Mutex<Option<String>>);

pub fn take_launch_folder_inner(state: &LaunchFolderState) -> Option<String> {
    state.0.lock().ok().and_then(|mut guard| guard.take())
}

#[tauri::command]
pub fn take_launch_folder(state: tauri::State<'_, LaunchFolderState>) -> Option<String> {
    take_launch_folder_inner(&state)
}

pub struct LaunchImportState(pub Mutex<Option<String>>);

pub fn take_launch_import_inner(state: &LaunchImportState) -> Option<String> {
    state.0.lock().ok().and_then(|mut guard| guard.take())
}

#[tauri::command]
pub fn take_launch_import_folder(state: tauri::State<'_, LaunchImportState>) -> Option<String> {
    take_launch_import_inner(&state)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FolderIconPreview {
    pub has_custom_icon: bool,
    pub icon_path: Option<String>,
    pub preview_data_url: String,
}

pub fn apply_icon(folder_path: String, icon_path: String) -> Result<(), String> {
    let folder = Path::new(&folder_path);
    if !folder.exists() || !folder.is_dir() {
        return Err(format!(
            "Folder does not exist or is not a directory: {}",
            folder_path
        ));
    }

    let icon = Path::new(&icon_path);
    if !icon.exists() {
        return Err(format!("Icon file does not exist: {}", icon_path));
    }

    desktop_ini::write_icon_resource(folder, &icon_path)
        .map_err(|e| format!("Failed to update desktop.ini: {}", e))?;

    attributes::set_folder_system(folder)
        .map_err(|e| format!("Failed to set folder attributes: {}", e))?;

    let (clean_path, parsed_idx) = desktop_ini::parse_icon_entry(&icon_path);
    notify::sync_folder_custom_settings(folder, Some((&clean_path, parsed_idx.unwrap_or(0))));
    notify::refresh_folder(folder);
    notify::broadcast_icon_repair();

    Ok(())
}

pub fn restore_icon(folder_path: String) -> Result<(), String> {
    let folder = Path::new(&folder_path);
    if !folder.exists() || !folder.is_dir() {
        return Err(format!("Folder does not exist: {}", folder_path));
    }

    if folder.join("desktop.ini").exists() {
        notify::sync_folder_custom_settings(folder, None);
    }

    desktop_ini::remove_icon_resource(folder)
        .map_err(|e| format!("Failed to clean desktop.ini: {}", e))?;

    attributes::clear_folder_system(folder)
        .map_err(|e| format!("Failed to reset folder attributes: {}", e))?;

    notify::refresh_folder(folder);
    notify::broadcast_icon_repair();

    Ok(())
}

#[tauri::command]
pub fn get_current_icon(folder_path: String) -> Result<Option<String>, String> {
    let folder = Path::new(&folder_path);
    if !folder.exists() {
        return Ok(None);
    }
    desktop_ini::read_icon_resource(folder)
        .map_err(|e| format!("Failed to read desktop.ini: {}", e))
}

#[tauri::command(async)]
pub async fn get_folder_current_icon_preview(
    folder_path: String,
) -> Result<FolderIconPreview, String> {
    tauri::async_runtime::spawn_blocking(move || get_folder_current_icon_preview_sync(&folder_path))
        .await
        .map_err(|e| format!("Preview task failed: {e}"))?
}

#[cfg(windows)]
fn extract_binary_icon_rgba(icon_file: &Path, icon_index: i32) -> Option<image::RgbaImage> {
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC,
        GetDIBits, GetObjectW, ReleaseDC,
    };
    use windows::Win32::UI::Shell::ExtractIconExW;
    use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};
    use windows::core::HSTRING;

    let path_w = HSTRING::from(icon_file.as_os_str());
    let mut large_icon = HICON::default();
    let extracted = unsafe { ExtractIconExW(&path_w, icon_index, Some(&mut large_icon), None, 1) };
    if extracted == 0 || large_icon.is_invalid() {
        return None;
    }

    struct HiconGuard(HICON);
    impl Drop for HiconGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = DestroyIcon(self.0);
            }
        }
    }
    let _icon_guard = HiconGuard(large_icon);

    let mut icon_info = ICONINFO::default();
    unsafe {
        if GetIconInfo(large_icon, &mut icon_info).is_err() {
            return None;
        }
    }

    struct HbmGuard(windows::Win32::Graphics::Gdi::HBITMAP);
    impl Drop for HbmGuard {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                unsafe {
                    let _ = DeleteObject(self.0.into());
                }
            }
        }
    }
    let _color_guard = HbmGuard(icon_info.hbmColor);
    let _mask_guard = HbmGuard(icon_info.hbmMask);

    if icon_info.hbmColor.is_invalid() {
        return None;
    }

    let mut bmp = BITMAP::default();
    let obj_size = unsafe {
        GetObjectW(
            icon_info.hbmColor.into(),
            std::mem::size_of::<BITMAP>() as i32,
            Some((&mut bmp as *mut BITMAP).cast()),
        )
    };
    if obj_size == 0 || bmp.bmWidth <= 0 || bmp.bmHeight <= 0 {
        return None;
    }
    let width = bmp.bmWidth as u32;
    let height = bmp.bmHeight as u32;

    let hdc = unsafe { GetDC(None) };
    if hdc.is_invalid() {
        return None;
    }
    struct DcGuard(windows::Win32::Graphics::Gdi::HDC);
    impl Drop for DcGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = ReleaseDC(None, self.0);
            }
        }
    }
    let _dc_guard = DcGuard(hdc);

    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut bgra = vec![0u8; (width * height * 4) as usize];
    let lines = unsafe {
        GetDIBits(
            hdc,
            icon_info.hbmColor,
            0,
            height,
            Some(bgra.as_mut_ptr().cast()),
            &mut bmi,
            DIB_RGB_COLORS,
        )
    };
    if lines == 0 {
        return None;
    }

    for px in bgra.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    image::RgbaImage::from_raw(width, height, bgra)
}

#[cfg(not(windows))]
fn extract_binary_icon_rgba(_icon_file: &Path, _icon_index: i32) -> Option<image::RgbaImage> {
    None
}

pub fn get_folder_current_icon_preview_sync(
    folder_path: &str,
) -> Result<FolderIconPreview, String> {
    let folder = Path::new(folder_path);
    if !folder.exists() {
        return Err(format!("Folder does not exist: {}", folder_path));
    }

    if let Ok(Some(spec)) = desktop_ini::read_icon_spec(folder) {
        let (resolved, icon_idx) = desktop_ini::resolve_icon_reference(folder, &spec.raw_value);
        if resolved.exists() {
            let ext = resolved
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase())
                .unwrap_or_default();

            let rgba_opt = if matches!(ext.as_str(), "dll" | "exe" | "icl" | "mun") {
                extract_binary_icon_rgba(&resolved, icon_idx)
            } else {
                image::open(&resolved)
                    .ok()
                    .map(|img| img.to_rgba8())
                    .or_else(|| extract_binary_icon_rgba(&resolved, icon_idx))
            };

            if let Some(rgba) = rgba_opt
                && let Ok(data_url) = crate::commands::color_icons::encode_png_data_url(&rgba)
            {
                return Ok(FolderIconPreview {
                    has_custom_icon: true,
                    icon_path: Some(spec.raw_value),
                    preview_data_url: data_url,
                });
            }
        }
    }

    let default_preview = crate::commands::color_icons::get_default_folder_preview()?;
    Ok(FolderIconPreview {
        has_custom_icon: false,
        icon_path: None,
        preview_data_url: default_preview,
    })
}

#[derive(Debug, Clone)]
pub struct CollectedTree {
    pub dirs: Vec<PathBuf>,
    pub skipped_reparse: Vec<PathBuf>,
}

fn is_protected_system_path(path: &Path) -> bool {
    let raw_key = canonical_folder_key(&path.to_string_lossy());
    if path.parent().is_none() || (raw_key.len() <= 3 && raw_key.ends_with(":\\")) {
        return true;
    }

    let canon_key = fs::canonicalize(path)
        .map(|p| canonical_folder_key(&p.to_string_lossy()))
        .unwrap_or(raw_key);

    if canon_key.len() <= 3 && canon_key.ends_with(":\\") {
        return true;
    }

    let temp_key = std::env::temp_dir()
        .canonicalize()
        .map(|p| canonical_folder_key(&p.to_string_lossy()))
        .unwrap_or_default();
    if !temp_key.is_empty()
        && (canon_key == temp_key || canon_key.starts_with(&format!("{temp_key}\\")))
    {
        return false;
    }

    let mut protected_roots = Vec::new();
    for var in [
        "SystemRoot",
        "windir",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramData",
    ] {
        if let Ok(val) = std::env::var(var) {
            let k = fs::canonicalize(&val)
                .map(|p| canonical_folder_key(&p.to_string_lossy()))
                .unwrap_or_else(|_| canonical_folder_key(&val));
            if !k.is_empty() {
                protected_roots.push(k);
            }
        }
    }

    for p_root in &protected_roots {
        if canon_key == *p_root || canon_key.starts_with(&format!("{p_root}\\")) {
            return true;
        }
    }

    // Protect exact user profile and AppData root directories without blocking
    // normal subfolders (e.g. Desktop, Documents, Projects, or Local\Temp).
    let mut exact_protected_roots = Vec::new();
    for var in ["USERPROFILE", "APPDATA", "LOCALAPPDATA"] {
        if let Ok(val) = std::env::var(var) {
            let k = fs::canonicalize(&val)
                .map(|p| canonical_folder_key(&p.to_string_lossy()))
                .unwrap_or_else(|_| canonical_folder_key(&val));
            if !k.is_empty() {
                exact_protected_roots.push(k);
            }
        }
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let appdata = Path::new(&profile).join("AppData");
        let k = fs::canonicalize(&appdata)
            .map(|p| canonical_folder_key(&p.to_string_lossy()))
            .unwrap_or_else(|_| canonical_folder_key(&appdata.to_string_lossy()));
        if !k.is_empty() {
            exact_protected_roots.push(k);
        }
    }
    if exact_protected_roots.contains(&canon_key) {
        return true;
    }

    if let Some(drive_prefix) = canon_key.get(..3)
        && drive_prefix.ends_with(":\\")
    {
        let rel = &canon_key[3..];
        if rel.eq_ignore_ascii_case("users")
            || rel.eq_ignore_ascii_case("$recycle.bin")
            || rel.eq_ignore_ascii_case("system volume information")
            || rel.eq_ignore_ascii_case("recovery")
        {
            return true;
        }
    }

    false
}

pub fn validate_target_folder(folder: &Path) -> Result<(), String> {
    if !folder.exists() || !folder.is_dir() {
        return Err(format!(
            "Folder does not exist or is not a directory: {}",
            folder.display()
        ));
    }

    if attributes::is_reparse_point_or_symlink(folder) {
        return Err(format!(
            "Refusing to modify a symlink or NTFS junction directory: {}",
            folder.display()
        ));
    }

    if is_protected_system_path(folder) {
        return Err(format!(
            "Refusing to modify protected Windows system directory or drive root: {}",
            folder.display()
        ));
    }

    Ok(())
}

pub fn collect_directories_safe(dir: &Path, recursive: bool) -> Result<CollectedTree, String> {
    validate_target_folder(dir)?;

    let root_canon = fs::canonicalize(dir)
        .map_err(|e| format!("Failed to resolve directory {}: {e}", dir.display()))?;
    let root_key = canonical_folder_key(&root_canon.to_string_lossy());
    let root_scope_prefix = if root_key.ends_with('\\') {
        root_key.clone()
    } else {
        format!("{root_key}\\")
    };

    let mut dirs = vec![dir.to_path_buf()];
    let mut skipped_reparse = Vec::new();
    if !recursive {
        return Ok(CollectedTree {
            dirs,
            skipped_reparse,
        });
    }

    let mut visited = HashSet::new();
    visited.insert(root_key);
    let mut stack = vec![(dir.to_path_buf(), 0usize)];

    while let Some((current, depth)) = stack.pop() {
        if depth >= MAX_TRAVERSAL_DEPTH {
            return Err(format!(
                "Directory nesting exceeded maximum safe depth of {MAX_TRAVERSAL_DEPTH}"
            ));
        }

        let entries = fs::read_dir(&current).map_err(|e| {
            format!(
                "Inaccessible directory during recursive scan ({}): {e}",
                current.display()
            )
        })?;

        let mut children: Vec<(PathBuf, fs::FileType)> = Vec::new();
        for entry_res in entries {
            let entry = entry_res
                .map_err(|e| format!("Failed reading entry inside {}: {e}", current.display()))?;
            let ft = entry
                .file_type()
                .map_err(|e| format!("Failed inspecting entry {}: {e}", entry.path().display()))?;
            children.push((entry.path(), ft));
        }
        children.sort_by(|a, b| a.0.cmp(&b.0));

        for (sub, ft) in children {
            if let Some(name) = sub.file_name().and_then(|n| n.to_str())
                && (name.starts_with('.')
                    || name.eq_ignore_ascii_case("$RECYCLE.BIN")
                    || name.eq_ignore_ascii_case("System Volume Information"))
            {
                continue;
            }

            if attributes::is_reparse_point_or_symlink(&sub) {
                if ft.is_dir() || ft.is_symlink() || sub.is_dir() {
                    skipped_reparse.push(sub);
                }
                continue;
            }

            if !ft.is_dir() {
                continue;
            }

            if is_protected_system_path(&sub) {
                skipped_reparse.push(sub);
                continue;
            }

            let Ok(sub_canon) = fs::canonicalize(&sub) else {
                return Err(format!(
                    "Inaccessible or broken subdirectory: {}",
                    sub.display()
                ));
            };
            let sub_key = canonical_folder_key(&sub_canon.to_string_lossy());
            if !sub_key.starts_with(&root_scope_prefix) {
                skipped_reparse.push(sub);
                continue;
            }
            if !visited.insert(sub_key) {
                continue;
            }

            if dirs.len() >= MAX_RECURSIVE_DIRS {
                return Err(format!(
                    "Recursive operation exceeded maximum folder limit ({MAX_RECURSIVE_DIRS})"
                ));
            }

            dirs.push(sub.clone());
            stack.push((sub, depth + 1));
        }
    }

    Ok(CollectedTree {
        dirs,
        skipped_reparse,
    })
}

pub fn apply_icon_tree(folder: &Path, icon_path: &str, recursive: bool) -> Result<u32, String> {
    let tree = collect_directories_safe(folder, recursive)?;
    let mut count = 0;

    for dir in &tree.dirs {
        desktop_ini::write_icon_resource(dir, icon_path)
            .map_err(|e| format!("Failed to write icon resource: {}", e))?;
        attributes::set_folder_system(dir)
            .map_err(|e| format!("Failed to set system attribute: {}", e))?;
        if recursive {
            if dir != folder {
                notify::refresh_folder_lightweight(dir);
            }
        } else {
            notify::refresh_folder(dir);
        }
        count += 1;
    }

    if recursive {
        notify::refresh_folder(folder);
    }

    Ok(count)
}

pub fn restore_icon_tree(folder: &Path, recursive: bool) -> Result<u32, String> {
    let tree = collect_directories_safe(folder, recursive)?;
    let mut count = 0;

    for dir in &tree.dirs {
        desktop_ini::remove_icon_resource(dir)
            .map_err(|e| format!("Failed to remove icon resource: {}", e))?;
        attributes::clear_folder_system(dir)
            .map_err(|e| format!("Failed to reset folder attributes: {}", e))?;
        if recursive {
            if dir != folder {
                notify::refresh_folder_lightweight(dir);
            }
        } else {
            notify::refresh_folder(dir);
        }
        count += 1;
    }

    if recursive {
        notify::refresh_folder(folder);
    }

    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn test_apply_icon_tree_recursive() {
        let temp_dir = std::env::temp_dir().join(format!(
            "test_tree_folder_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let sub1 = temp_dir.join("sub1");
        let sub2 = temp_dir.join("sub2").join("nested");
        fs::create_dir_all(&sub1).unwrap();
        fs::create_dir_all(&sub2).unwrap();

        let icon_file = temp_dir.join("icon.ico");
        fs::write(&icon_file, b"dummy ico").unwrap();

        let count = apply_icon_tree(&temp_dir, icon_file.to_str().unwrap(), true).unwrap();
        assert_eq!(
            count, 4,
            "Should have applied to root, sub1, sub2, and nested"
        );

        let restore_count = restore_icon_tree(&temp_dir, true).unwrap();
        assert_eq!(
            restore_count, 4,
            "Should have restored root, sub1, sub2, and nested"
        );

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_apply_and_restore_icon_flow() {
        let temp_dir = std::env::temp_dir().join(format!(
            "test_cmd_folder_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&temp_dir).unwrap();

        let icon_file = temp_dir.join("test.ico");
        fs::write(&icon_file, b"dummy ico").unwrap();

        apply_icon(
            temp_dir.to_str().unwrap().to_string(),
            icon_file.to_str().unwrap().to_string(),
        )
        .unwrap();

        let current = get_current_icon(temp_dir.to_str().unwrap().to_string()).unwrap();
        assert_eq!(current, Some(icon_file.to_str().unwrap().to_string()));

        restore_icon(temp_dir.to_str().unwrap().to_string()).unwrap();
        let after_restore = get_current_icon(temp_dir.to_str().unwrap().to_string()).unwrap();
        assert_eq!(after_restore, None);

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_get_folder_current_icon_preview() {
        let temp_dir = std::env::temp_dir().join(format!(
            "test_preview_folder_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&temp_dir).unwrap();

        // 1. Initially folder has no custom icon -> default preview returned
        let preview_default =
            get_folder_current_icon_preview_sync(temp_dir.to_str().unwrap()).unwrap();
        assert!(!preview_default.has_custom_icon);
        assert_eq!(preview_default.icon_path, None);
        assert!(
            preview_default
                .preview_data_url
                .starts_with("data:image/png;base64,")
        );

        // 2. Create sample image icon and apply
        let png_icon = temp_dir.join("sample.png");
        let mut sample_img = image::RgbaImage::new(16, 16);
        for pixel in sample_img.pixels_mut() {
            *pixel = image::Rgba([10, 150, 200, 255]);
        }
        sample_img.save(&png_icon).unwrap();

        desktop_ini::write_icon_resource(&temp_dir, png_icon.to_str().unwrap()).unwrap();

        let preview_custom =
            get_folder_current_icon_preview_sync(temp_dir.to_str().unwrap()).unwrap();
        assert!(preview_custom.has_custom_icon);
        assert!(preview_custom.icon_path.is_some());
        assert!(
            preview_custom
                .preview_data_url
                .starts_with("data:image/png;base64,")
        );

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_collect_directories_skips_junctions_and_blocks_protected_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("work");
        let sub = root.join("normal_sub");
        let outside = tmp.path().join("outside_secret");
        fs::create_dir_all(&sub).unwrap();
        fs::create_dir_all(&outside).unwrap();

        let junction = root.join("link_to_outside");
        #[cfg(windows)]
        {
            let status = std::process::Command::new("cmd")
                .args([
                    "/C",
                    "mklink",
                    "/J",
                    junction.to_str().unwrap(),
                    outside.to_str().unwrap(),
                ])
                .output()
                .expect("failed to invoke cmd mklink");
            assert!(
                status.status.success(),
                "mklink /J failed: {}",
                String::from_utf8_lossy(&status.stderr)
            );
        }

        let tree = collect_directories_safe(&root, true).expect("safe tree collection failed");
        assert!(tree.dirs.contains(&root));
        assert!(tree.dirs.contains(&sub));
        assert!(
            !tree.dirs.iter().any(|d| d == &junction || d == &outside),
            "must never traverse NTFS junction targets"
        );
        #[cfg(windows)]
        assert!(tree.skipped_reparse.contains(&junction));

        // Root itself as junction must be rejected
        #[cfg(windows)]
        assert!(collect_directories_safe(&junction, false).is_err());

        // Drive roots and Windows directory must be blocked
        #[cfg(windows)]
        {
            assert!(validate_target_folder(Path::new(r"C:\")).is_err());
            if let Ok(win_dir) = std::env::var("SystemRoot") {
                assert!(validate_target_folder(Path::new(&win_dir)).is_err());
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn test_protected_paths_block_user_profile_and_appdata_roots_only() {
        for var in ["USERPROFILE", "APPDATA", "LOCALAPPDATA"] {
            if let Ok(val) = std::env::var(var) {
                let p = Path::new(&val);
                if p.exists() {
                    assert!(
                        is_protected_system_path(p),
                        "exact {} root ({}) must be protected",
                        var,
                        p.display()
                    );
                }
            }
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            let appdata_dir = Path::new(&profile).join("AppData");
            if appdata_dir.exists() {
                assert!(
                    is_protected_system_path(&appdata_dir),
                    "exact AppData root ({}) must be protected",
                    appdata_dir.display()
                );
            }
        }
        // Safe folder under temp_dir (%LOCALAPPDATA%\Temp\...) must still be permitted
        let tmp = tempfile::tempdir().unwrap();
        assert!(!is_protected_system_path(tmp.path()));
    }
}
