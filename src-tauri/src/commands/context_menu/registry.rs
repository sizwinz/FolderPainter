use super::manifest::sanitize_menu_id;
use super::*;
#[cfg(windows)]
use windows::Win32::Foundation::{ERROR_SUCCESS, WIN32_ERROR};
#[cfg(windows)]
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, REG_DWORD,
    REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegOpenKeyExW,
    RegQueryValueExW, RegSetValueExW,
};
#[cfg(windows)]
use windows::core::{HSTRING, PCWSTR};

#[cfg(windows)]
fn to_wide_sz_bytes(value: &str) -> Vec<u8> {
    let mut wide: Vec<u16> = value.encode_utf16().collect();
    wide.push(0);
    wide.iter().flat_map(|u| u.to_le_bytes()).collect()
}

#[cfg(windows)]
pub(super) fn reg_set_sz(subkey: &str, value_name: Option<&str>, data: &str) -> Result<(), String> {
    let subkey_w = HSTRING::from(subkey);
    let mut hkey = HKEY::default();
    let res = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &subkey_w,
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE | KEY_READ,
            None,
            &mut hkey,
            None,
        )
    };
    if res != ERROR_SUCCESS {
        return Err(format!("RegCreateKeyExW failed for {}: {:?}", subkey, res));
    }

    let name_w = value_name.map(HSTRING::from);
    let name_pcwstr = name_w
        .as_ref()
        .map(|s| PCWSTR(s.as_ptr()))
        .unwrap_or(PCWSTR::null());
    let bytes = to_wide_sz_bytes(data);
    let set_res = unsafe { RegSetValueExW(hkey, name_pcwstr, None, REG_SZ, Some(&bytes)) };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if set_res != ERROR_SUCCESS {
        return Err(format!(
            "RegSetValueExW failed for {} ({:?}): {:?}",
            subkey, value_name, set_res
        ));
    }
    Ok(())
}

#[cfg(windows)]
pub(super) fn reg_set_dword(subkey: &str, value_name: &str, data: u32) -> Result<(), String> {
    let subkey_w = HSTRING::from(subkey);
    let mut hkey = HKEY::default();
    let res = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &subkey_w,
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE | KEY_READ,
            None,
            &mut hkey,
            None,
        )
    };
    if res != ERROR_SUCCESS {
        return Err(format!("RegCreateKeyExW failed for {}: {:?}", subkey, res));
    }

    let name_w = HSTRING::from(value_name);
    let bytes = data.to_le_bytes();
    let set_res = unsafe { RegSetValueExW(hkey, &name_w, None, REG_DWORD, Some(&bytes)) };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if set_res != ERROR_SUCCESS {
        return Err(format!(
            "RegSetValueExW DWORD failed for {} ({}): {:?}",
            subkey, value_name, set_res
        ));
    }
    Ok(())
}

#[cfg(windows)]
pub(super) fn reg_key_exists(subkey: &str) -> bool {
    let subkey_w = HSTRING::from(subkey);
    let mut hkey = HKEY::default();
    let res = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &subkey_w, None, KEY_READ, &mut hkey) };
    if res == ERROR_SUCCESS {
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        true
    } else {
        false
    }
}

#[cfg(windows)]
pub(super) fn reg_delete_tree_if_present(subkey: &str) -> Result<(), String> {
    let subkey_w = HSTRING::from(subkey);
    let res = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &subkey_w) };
    // ERROR_FILE_NOT_FOUND (2) or ERROR_PATH_NOT_FOUND (3) are expected when already absent
    if res == ERROR_SUCCESS || res == WIN32_ERROR(2) || res == WIN32_ERROR(3) {
        Ok(())
    } else {
        Err(format!("RegDeleteTreeW failed for {}: {:?}", subkey, res))
    }
}

pub fn write_classic_registry_under(
    base_classes_key: &str,
    manifest: &ContextMenuManifest,
) -> Result<(), String> {
    #[cfg(not(windows))]
    {
        let _ = (base_classes_key, manifest);
        return Err("Windows Registry integration is only supported on Windows".to_string());
    }

    #[cfg(windows)]
    {
        let subcommands_rel = if base_classes_key.eq_ignore_ascii_case(CLASSES_BASE) {
            r"Directory\ContextMenus\FolderPainter".to_string()
        } else {
            format!(
                r"{}\Directory\ContextMenus\FolderPainter",
                base_classes_key
                    .trim_start_matches(r"Software\Classes\")
                    .trim_start_matches(r"Software\Classes")
            )
        };

        let parent_keys = [
            format!(r"{}\Directory\shell\FolderPainter", base_classes_key),
            format!(
                r"{}\Directory\Background\shell\FolderPainter",
                base_classes_key
            ),
        ];

        for key in &parent_keys {
            reg_set_sz(key, Some("MUIVerb"), &manifest.title)?;
            reg_set_sz(key, Some("Icon"), &manifest.app_icon_path)?;
            reg_set_sz(key, Some("ExtendedSubCommandsKey"), &subcommands_rel)?;
            reg_set_sz(key, Some("MultiSelectModel"), "Player")?;
        }

        let shell_root = format!(
            r"{}\Directory\ContextMenus\FolderPainter\shell",
            base_classes_key
        );
        let _ = reg_delete_tree_if_present(&shell_root);

        let has_explicit_v2_layout = manifest.version >= 2
            || manifest.items.iter().any(|i| {
                matches!(
                    i.action_kind,
                    MenuActionKind::RestoreDefault
                        | MenuActionKind::OpenApp
                        | MenuActionKind::ImportIcon
                        | MenuActionKind::Separator
                )
            });

        let mut verb_idx = 0usize;
        let mut pending_separator = false;

        for item in &manifest.items {
            match item.action_kind {
                MenuActionKind::Separator => {
                    if verb_idx > 0 {
                        pending_separator = true;
                    }
                    continue;
                }
                MenuActionKind::ApplyPreset => {
                    let target = item.target_id.as_deref().unwrap_or(&item.id);
                    if item.title.trim().is_empty() || target.trim().is_empty() {
                        continue;
                    }
                    let safe_id = sanitize_menu_id(&item.id);
                    let verb_key = format!(r"{}\{:03}_{}", shell_root, verb_idx, safe_id);
                    let cmd_key = format!(r"{}\command", verb_key);
                    let cmd = format!(
                        "\"{}\" --context-apply {} \"%V\"",
                        manifest.exe_path, target
                    );
                    reg_set_sz(&verb_key, Some("MUIVerb"), &item.title)?;
                    reg_set_sz(&verb_key, Some("MultiSelectModel"), "Player")?;
                    if !item.ico_path.is_empty() {
                        reg_set_sz(&verb_key, Some("Icon"), &item.ico_path)?;
                    }
                    if pending_separator {
                        reg_set_dword(&verb_key, "CommandFlags", 0x20)?;
                        pending_separator = false;
                    }
                    reg_set_sz(&cmd_key, None, &cmd)?;
                    verb_idx += 1;
                }
                MenuActionKind::ApplySavedIcon => {
                    let target = item.target_id.as_deref().unwrap_or(&item.id);
                    if item.title.trim().is_empty() || target.trim().is_empty() {
                        continue;
                    }
                    let safe_id = sanitize_menu_id(&item.id);
                    let verb_key = format!(r"{}\{:03}_{}", shell_root, verb_idx, safe_id);
                    let cmd_key = format!(r"{}\command", verb_key);
                    let cmd = format!("\"{}\" --apply-icon {} \"%V\"", manifest.exe_path, target);
                    reg_set_sz(&verb_key, Some("MUIVerb"), &item.title)?;
                    reg_set_sz(&verb_key, Some("MultiSelectModel"), "Player")?;
                    if !item.ico_path.is_empty() {
                        reg_set_sz(&verb_key, Some("Icon"), &item.ico_path)?;
                    }
                    if pending_separator {
                        reg_set_dword(&verb_key, "CommandFlags", 0x20)?;
                        pending_separator = false;
                    }
                    reg_set_sz(&cmd_key, None, &cmd)?;
                    verb_idx += 1;
                }
                MenuActionKind::RestoreDefault => {
                    let verb_key = format!(r"{}\{:03}_restore", shell_root, verb_idx);
                    let cmd_key = format!(r"{}\command", verb_key);
                    let cmd = format!("\"{}\" --context-restore \"%V\"", manifest.exe_path);
                    let label = if item.title.trim().is_empty() {
                        "Restore Default Icon"
                    } else {
                        item.title.trim()
                    };
                    reg_set_sz(&verb_key, Some("MUIVerb"), label)?;
                    reg_set_sz(&verb_key, Some("MultiSelectModel"), "Player")?;
                    let ico = if item.ico_path.is_empty() {
                        &manifest.restore_icon_path
                    } else {
                        &item.ico_path
                    };
                    reg_set_sz(&verb_key, Some("Icon"), ico)?;
                    if pending_separator {
                        reg_set_dword(&verb_key, "CommandFlags", 0x20)?;
                        pending_separator = false;
                    }
                    reg_set_sz(&cmd_key, None, &cmd)?;
                    verb_idx += 1;
                }
                MenuActionKind::ImportIcon => {
                    let verb_key = format!(r"{}\{:03}_import", shell_root, verb_idx);
                    let cmd_key = format!(r"{}\command", verb_key);
                    let cmd = format!("\"{}\" --import-folder \"%V\"", manifest.exe_path);
                    let label = if item.title.trim().is_empty() {
                        "Import Icon to Library..."
                    } else {
                        item.title.trim()
                    };
                    reg_set_sz(&verb_key, Some("MUIVerb"), label)?;
                    reg_set_sz(&verb_key, Some("MultiSelectModel"), "Player")?;
                    let ico = if item.ico_path.is_empty() {
                        &manifest.app_icon_path
                    } else {
                        &item.ico_path
                    };
                    reg_set_sz(&verb_key, Some("Icon"), ico)?;
                    if pending_separator {
                        reg_set_dword(&verb_key, "CommandFlags", 0x20)?;
                        pending_separator = false;
                    }
                    reg_set_sz(&cmd_key, None, &cmd)?;
                    verb_idx += 1;
                }
                MenuActionKind::OpenApp => {
                    let verb_key = format!(r"{}\{:03}_open", shell_root, verb_idx);
                    let cmd_key = format!(r"{}\command", verb_key);
                    let cmd = format!("\"{}\" --folder \"%V\"", manifest.exe_path);
                    let label = if item.title.trim().is_empty() {
                        "More Icons (Open FolderPainter)..."
                    } else {
                        item.title.trim()
                    };
                    reg_set_sz(&verb_key, Some("MUIVerb"), label)?;
                    reg_set_sz(&verb_key, Some("MultiSelectModel"), "Player")?;
                    let ico = if item.ico_path.is_empty() {
                        &manifest.app_icon_path
                    } else {
                        &item.ico_path
                    };
                    reg_set_sz(&verb_key, Some("Icon"), ico)?;
                    if pending_separator {
                        reg_set_dword(&verb_key, "CommandFlags", 0x20)?;
                        pending_separator = false;
                    }
                    reg_set_sz(&cmd_key, None, &cmd)?;
                    verb_idx += 1;
                }
            }
        }

        if !has_explicit_v2_layout {
            let restore_key = format!(r"{}\990_restore", shell_root);
            let restore_cmd_key = format!(r"{}\command", restore_key);
            let restore_cmd = format!("\"{}\" --context-restore \"%V\"", manifest.exe_path);
            reg_set_sz(&restore_key, Some("MUIVerb"), "Restore Default Icon")?;
            reg_set_sz(&restore_key, Some("Icon"), &manifest.restore_icon_path)?;
            reg_set_sz(&restore_key, Some("MultiSelectModel"), "Player")?;
            reg_set_dword(&restore_key, "CommandFlags", 0x20)?;
            reg_set_sz(&restore_cmd_key, None, &restore_cmd)?;

            let open_key = format!(r"{}\999_open", shell_root);
            let open_cmd_key = format!(r"{}\command", open_key);
            let open_cmd = format!("\"{}\" --folder \"%V\"", manifest.exe_path);
            reg_set_sz(
                &open_key,
                Some("MUIVerb"),
                "More Icons (Open FolderPainter)...",
            )?;
            reg_set_sz(&open_key, Some("Icon"), &manifest.app_icon_path)?;
            reg_set_sz(&open_key, Some("MultiSelectModel"), "Player")?;
            reg_set_dword(&open_key, "CommandFlags", 0x20)?;
            reg_set_sz(&open_cmd_key, None, &open_cmd)?;
        }

        Ok(())
    }
}

pub fn remove_classic_registry_under(base_classes_key: &str) -> Result<(), String> {
    #[cfg(not(windows))]
    {
        let _ = base_classes_key;
        return Ok(());
    }

    #[cfg(windows)]
    {
        reg_delete_tree_if_present(&format!(
            r"{}\Directory\shell\FolderPainter",
            base_classes_key
        ))?;
        reg_delete_tree_if_present(&format!(
            r"{}\Directory\Background\shell\FolderPainter",
            base_classes_key
        ))?;
        reg_delete_tree_if_present(&format!(
            r"{}\Directory\ContextMenus\FolderPainter",
            base_classes_key
        ))?;

        if !base_classes_key.eq_ignore_ascii_case(CLASSES_BASE)
            && base_classes_key.starts_with(r"Software\Classes\FolderPainterTest_")
        {
            reg_delete_tree_if_present(base_classes_key)?;
        }
        Ok(())
    }
}

pub fn check_classic_registry_under(base_classes_key: &str) -> bool {
    #[cfg(not(windows))]
    {
        let _ = base_classes_key;
        return false;
    }

    #[cfg(windows)]
    {
        reg_key_exists(&format!(
            r"{}\Directory\shell\FolderPainter",
            base_classes_key
        )) && reg_key_exists(&format!(
            r"{}\Directory\ContextMenus\FolderPainter\shell",
            base_classes_key
        ))
    }
}

#[cfg(windows)]
fn read_hklm_string(subkey: &str, value_name: &str) -> Option<String> {
    let subkey_w = HSTRING::from(subkey);
    let mut hkey = HKEY::default();
    if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, &subkey_w, None, KEY_READ, &mut hkey) }
        != ERROR_SUCCESS
    {
        return None;
    }
    let name_w = HSTRING::from(value_name);
    let mut len: u32 = 0;
    let status = unsafe { RegQueryValueExW(hkey, &name_w, None, None, None, Some(&mut len)) };
    if status != ERROR_SUCCESS || len == 0 {
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        return None;
    }
    let mut buf = vec![0u8; len as usize];
    let status2 = unsafe {
        RegQueryValueExW(
            hkey,
            &name_w,
            None,
            None,
            Some(buf.as_mut_ptr()),
            Some(&mut len),
        )
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if status2 != ERROR_SUCCESS {
        return None;
    }
    let u16s: Vec<u16> = buf
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&v| v != 0)
        .collect();
    Some(String::from_utf16_lossy(&u16s))
}

#[cfg(windows)]
fn read_hklm_dword(subkey: &str, value_name: &str) -> Option<u32> {
    let subkey_w = HSTRING::from(subkey);
    let mut hkey = HKEY::default();
    if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, &subkey_w, None, KEY_READ, &mut hkey) }
        != ERROR_SUCCESS
    {
        return None;
    }
    let name_w = HSTRING::from(value_name);
    let mut buf = [0u8; 4];
    let mut len = 4u32;
    let status = unsafe {
        RegQueryValueExW(
            hkey,
            &name_w,
            None,
            None,
            Some(buf.as_mut_ptr()),
            Some(&mut len),
        )
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if status == ERROR_SUCCESS && len == 4 {
        Some(u32::from_le_bytes(buf))
    } else {
        None
    }
}

pub fn is_windows_11() -> bool {
    #[cfg(windows)]
    {
        read_hklm_string(
            r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
            "CurrentBuildNumber",
        )
        .and_then(|s| s.trim().parse::<u32>().ok())
        .map(|build| build >= 22000)
        .unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

pub fn is_developer_mode_enabled() -> bool {
    #[cfg(windows)]
    {
        read_hklm_dword(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock",
            "AllowDevelopmentWithoutDevLicense",
        ) == Some(1)
    }
    #[cfg(not(windows))]
    {
        false
    }
}
