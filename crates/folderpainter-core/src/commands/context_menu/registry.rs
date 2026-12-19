#[cfg(any(windows, test))]
use super::manifest::sanitize_menu_id;
use super::*;
#[cfg(windows)]
use windows::Win32::Foundation::{ERROR_SUCCESS, WIN32_ERROR};
#[cfg(windows)]
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_ENUMERATE_SUB_KEYS, KEY_QUERY_VALUE, KEY_READ,
    KEY_WRITE, REG_DWORD, REG_LINK, REG_OPTION_NON_VOLATILE, REG_OPTION_OPEN_LINK, REG_SZ,
    REG_VALUE_TYPE, RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegEnumKeyExW, RegEnumValueW,
    RegOpenKeyExW, RegQueryInfoKeyW, RegQueryValueExW, RegSetValueExW,
};
#[cfg(windows)]
use windows::core::{HSTRING, PCWSTR, PWSTR};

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

#[cfg(any(windows, test))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ClassicValue {
    Text(String),
    Dword(u32),
}

#[cfg(any(windows, test))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ClassicEntry {
    pub(super) key: String,
    pub(super) name: Option<String>,
    pub(super) value: ClassicValue,
}

#[cfg(any(windows, test))]
#[derive(Debug, Clone)]
pub(super) struct ClassicPlan {
    pub(super) parent_keys: [String; 2],
    pub(super) shell_root: String,
    pub(super) values: Vec<ClassicEntry>,
}

#[cfg(any(windows, test))]
impl ClassicPlan {
    fn text(&mut self, key: &str, name: Option<&str>, value: &str) -> Result<(), String> {
        if value.contains('\0') || value.encode_utf16().count() > 32_767 {
            return Err("An Explorer registry value is invalid or too long.".into());
        }
        self.values.push(ClassicEntry {
            key: key.to_owned(),
            name: name.map(str::to_owned),
            value: ClassicValue::Text(value.to_owned()),
        });
        Ok(())
    }

    fn dword(&mut self, key: &str, name: &str, value: u32) -> Result<(), String> {
        self.values.push(ClassicEntry {
            key: key.to_owned(),
            name: Some(name.to_owned()),
            value: ClassicValue::Dword(value),
        });
        Ok(())
    }

    pub(super) fn matches(
        &self,
        mut read: impl FnMut(&ClassicEntry) -> Result<bool, String>,
    ) -> Result<bool, String> {
        for entry in &self.values {
            if !read(entry)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

#[cfg(windows)]
#[derive(Debug, Clone, PartialEq, Eq)]
struct RegistryValueSnapshot {
    name: Option<String>,
    value_type: u32,
    data: Vec<u8>,
}

#[cfg(windows)]
#[derive(Debug, Clone, PartialEq, Eq)]
struct RegistryKeySnapshot {
    path: String,
    values: Vec<RegistryValueSnapshot>,
}

#[cfg(windows)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ClassicRegistrySnapshot {
    roots: Vec<String>,
    keys: Vec<RegistryKeySnapshot>,
}

#[cfg(windows)]
fn classic_root_keys(base_classes_key: &str) -> [String; 3] {
    [
        format!(r"{base_classes_key}\Directory\shell\FolderPainter"),
        format!(r"{base_classes_key}\Directory\Background\shell\FolderPainter"),
        format!(r"{base_classes_key}\Directory\ContextMenus\FolderPainter"),
    ]
}

#[cfg(windows)]
fn reg_open_no_follow(subkey: &str) -> Result<Option<HKEY>, String> {
    let wide = HSTRING::from(subkey);
    let mut hkey = HKEY::default();
    // SAFETY: read-only open with REG_OPTION_OPEN_LINK so redirects are not followed.
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            &wide,
            Some(REG_OPTION_OPEN_LINK.0),
            KEY_READ | KEY_ENUMERATE_SUB_KEYS | KEY_QUERY_VALUE,
            &mut hkey,
        )
    };
    if status == WIN32_ERROR(2) || status == WIN32_ERROR(3) {
        return Ok(None);
    }
    if status != ERROR_SUCCESS {
        return Err(format!(
            "Could not inspect registry key {subkey}: {status:?}"
        ));
    }
    let mut sym_type = REG_VALUE_TYPE::default();
    let link_name = HSTRING::from("SymbolicLinkValue");
    let link_status = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(link_name.as_ptr()),
            None,
            Some(&mut sym_type),
            None,
            None,
        )
    };
    if link_status == ERROR_SUCCESS && sym_type == REG_LINK {
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        return Err(format!(
            "Refusing to modify redirected registry symlink at {subkey}."
        ));
    }
    Ok(Some(hkey))
}

#[cfg(windows)]
fn snapshot_registry_tree(subkey: &str, out: &mut Vec<RegistryKeySnapshot>) -> Result<(), String> {
    let Some(hkey) = reg_open_no_follow(subkey)? else {
        return Ok(());
    };
    let result = (|| {
        let mut subkey_count = 0u32;
        let mut max_subkey_len = 0u32;
        let mut value_count = 0u32;
        let mut max_value_name_len = 0u32;
        let mut max_value_len = 0u32;
        // SAFETY: hkey is open and all output pointers are valid stack locals.
        let info = unsafe {
            RegQueryInfoKeyW(
                hkey,
                None,
                None,
                None,
                Some(&mut subkey_count),
                Some(&mut max_subkey_len),
                None,
                Some(&mut value_count),
                Some(&mut max_value_name_len),
                Some(&mut max_value_len),
                None,
                None,
            )
        };
        if info != ERROR_SUCCESS {
            return Err(format!("RegQueryInfoKeyW failed for {subkey}: {info:?}"));
        }

        let mut values = Vec::with_capacity(value_count as usize);
        let name_cap = max_value_name_len as usize + 2;
        for idx in 0..value_count {
            let mut name_buf = vec![0u16; name_cap];
            let mut name_len = name_buf.len() as u32;
            let mut val_type = 0u32;
            let mut data_buf = vec![0u8; max_value_len as usize + 4];
            let mut data_len = data_buf.len() as u32;
            // SAFETY: buffers are sized using RegQueryInfoKeyW maxima (+ headroom).
            let res = unsafe {
                RegEnumValueW(
                    hkey,
                    idx,
                    Some(PWSTR(name_buf.as_mut_ptr())),
                    &mut name_len,
                    None,
                    Some(&mut val_type),
                    Some(data_buf.as_mut_ptr()),
                    Some(&mut data_len),
                )
            };
            if res != ERROR_SUCCESS {
                return Err(format!("RegEnumValueW failed for {subkey}: {res:?}"));
            }
            data_buf.truncate(data_len as usize);
            let name = if name_len == 0 {
                None
            } else {
                Some(String::from_utf16_lossy(&name_buf[..name_len as usize]))
            };
            values.push(RegistryValueSnapshot {
                name,
                value_type: val_type,
                data: data_buf,
            });
        }
        out.push(RegistryKeySnapshot {
            path: subkey.to_string(),
            values,
        });

        let mut child_names = Vec::with_capacity(subkey_count as usize);
        let key_cap = max_subkey_len as usize + 2;
        for idx in 0..subkey_count {
            let mut key_buf = vec![0u16; key_cap];
            let mut key_len = key_buf.len() as u32;
            // SAFETY: buffer is sized using RegQueryInfoKeyW max_subkey_len + headroom.
            let res = unsafe {
                RegEnumKeyExW(
                    hkey,
                    idx,
                    Some(PWSTR(key_buf.as_mut_ptr())),
                    &mut key_len,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if res != ERROR_SUCCESS {
                return Err(format!("RegEnumKeyExW failed for {subkey}: {res:?}"));
            }
            child_names.push(String::from_utf16_lossy(&key_buf[..key_len as usize]));
        }
        Ok(child_names)
    })();
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    let child_names = result?;
    for child in child_names {
        snapshot_registry_tree(&format!(r"{subkey}\{child}"), out)?;
    }
    Ok(())
}

#[cfg(windows)]
fn reg_set_raw(
    subkey: &str,
    value_name: Option<&str>,
    value_type: u32,
    data: &[u8],
) -> Result<(), String> {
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
        return Err(format!("RegCreateKeyExW failed for {subkey}: {res:?}"));
    }
    let name_w = value_name.map(HSTRING::from);
    let name_pcwstr = name_w
        .as_ref()
        .map_or(PCWSTR::null(), |s| PCWSTR(s.as_ptr()));
    let set_res = unsafe {
        RegSetValueExW(
            hkey,
            name_pcwstr,
            None,
            REG_VALUE_TYPE(value_type),
            Some(data),
        )
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if set_res != ERROR_SUCCESS {
        return Err(format!(
            "RegSetValueExW failed for {subkey} ({value_name:?}): {set_res:?}"
        ));
    }
    Ok(())
}

#[cfg(windows)]
fn reg_ensure_key(subkey: &str) -> Result<(), String> {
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
        return Err(format!("RegCreateKeyExW failed for {subkey}: {res:?}"));
    }
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    Ok(())
}

#[cfg(windows)]
fn ensure_not_symlink(subkey: &str) -> Result<(), String> {
    if let Some(hkey) = reg_open_no_follow(subkey)? {
        unsafe {
            let _ = RegCloseKey(hkey);
        }
    }
    Ok(())
}

#[cfg(windows)]
impl ClassicRegistrySnapshot {
    pub(super) fn capture(base_classes_key: &str) -> Result<Self, String> {
        let roots = classic_root_keys(base_classes_key).to_vec();
        let mut keys = Vec::new();
        for root in &roots {
            snapshot_registry_tree(root, &mut keys)?;
        }
        Ok(Self { roots, keys })
    }

    pub(super) fn restore(&self) -> Result<(), String> {
        for root in &self.roots {
            ensure_not_symlink(root)?;
            reg_delete_tree_if_present(root)?;
        }
        for key in &self.keys {
            reg_ensure_key(&key.path)?;
            for value in &key.values {
                reg_set_raw(
                    &key.path,
                    value.name.as_deref(),
                    value.value_type,
                    &value.data,
                )?;
            }
        }
        Ok(())
    }
}

#[cfg(windows)]
fn write_entries(
    values: &[ClassicEntry],
    on_after_write: &mut impl FnMut(usize) -> Result<(), String>,
) -> Result<(), String> {
    for (idx, entry) in values.iter().enumerate() {
        match &entry.value {
            ClassicValue::Text(text) => reg_set_sz(&entry.key, entry.name.as_deref(), text)?,
            ClassicValue::Dword(number) => reg_set_dword(
                &entry.key,
                entry
                    .name
                    .as_deref()
                    .ok_or("Expected an Explorer value name.")?,
                *number,
            )?,
        }
        on_after_write(idx)?;
    }
    Ok(())
}

#[cfg(windows)]
impl ClassicPlan {
    fn stage_root_values(&self, staged_shell_root: &str) -> Vec<ClassicEntry> {
        self.values
            .iter()
            .filter_map(|entry| {
                let tail = entry.key.strip_prefix(&self.shell_root)?;
                Some(ClassicEntry {
                    key: format!("{staged_shell_root}{tail}"),
                    name: entry.name.clone(),
                    value: entry.value.clone(),
                })
            })
            .collect()
    }

    pub(super) fn verify_staged(&self, base_classes_key: &str) -> Result<(), String> {
        let stage_parent = format!(
            r"{base_classes_key}\Directory\ContextMenus\FolderPainter_fp_stage_{}",
            uuid::Uuid::new_v4().simple()
        );
        let stage_shell = format!(r"{stage_parent}\shell");
        let staged_entries = self.stage_root_values(&stage_shell);
        let stage_result = write_entries(&staged_entries, &mut |_| Ok(())).and_then(|()| {
            let staged_plan = ClassicPlan {
                parent_keys: self.parent_keys.clone(),
                shell_root: stage_shell,
                values: staged_entries,
            };
            if staged_plan.readback()? {
                Ok(())
            } else {
                Err("Staged Explorer registry verification failed.".into())
            }
        });
        let cleanup_err = reg_delete_tree_if_present(&stage_parent).err();
        match (stage_result, cleanup_err) {
            (Ok(()), None) => Ok(()),
            (Err(err), Some(cleanup)) => Err(format!("{err} Stage cleanup failed: {cleanup}")),
            (Err(err), None) => Err(err),
            (Ok(()), Some(cleanup)) => Err(format!("Stage cleanup failed: {cleanup}")),
        }
    }

    pub(super) fn write_with_snapshot(
        &self,
        snapshot: &ClassicRegistrySnapshot,
        mut on_after_write: impl FnMut(usize) -> Result<(), String>,
    ) -> Result<(), String> {
        let commit = (|| {
            for root in &snapshot.roots {
                ensure_not_symlink(root)?;
            }
            reg_delete_tree_if_present(&self.shell_root)?;
            write_entries(&self.values, &mut on_after_write)?;
            if !self.readback()? {
                return Err("Explorer registry readback did not match the new commands.".into());
            }
            Ok(())
        })();
        if let Err(err) = commit {
            return match snapshot.restore() {
                Ok(()) => Err(err),
                Err(restore_err) => Err(format!(
                    "{err} Restoring the previous Explorer registration also failed: {restore_err}"
                )),
            };
        }
        Ok(())
    }

    #[cfg(windows)]
    pub(super) fn readback(&self) -> Result<bool, String> {
        self.matches(read_expected_value)
    }
}

#[cfg(any(windows, test))]
fn require_id(id: &str) -> Result<(), String> {
    // Preset slugs, UUIDs and historical lib:<id> selectors are argv tokens.
    // Keep them as such; never reinterpret a corrupt library ID as flags.
    if id.is_empty()
        || id.starts_with('-')
        || id.len() > 512
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.:".contains(&b))
    {
        return Err("An Explorer command has an invalid icon identifier.".into());
    }
    Ok(())
}

#[cfg(any(windows, test))]
pub(super) fn classic_plan(
    base_classes_key: &str,
    manifest: &ContextMenuManifest,
) -> Result<ClassicPlan, String> {
    classic_plan_inner(base_classes_key, manifest, true)
}

#[cfg(windows)]
pub(super) fn classic_plan_without_position(
    base_classes_key: &str,
    manifest: &ContextMenuManifest,
) -> Result<ClassicPlan, String> {
    classic_plan_inner(base_classes_key, manifest, false)
}

#[cfg(any(windows, test))]
fn classic_plan_inner(
    base_classes_key: &str,
    manifest: &ContextMenuManifest,
    include_position: bool,
) -> Result<ClassicPlan, String> {
    if manifest.exe_path.is_empty()
        || manifest.exe_path.contains('"')
        || manifest.exe_path.ends_with(['/', '\\'])
        || manifest.exe_path.chars().any(char::is_control)
    {
        return Err("An Explorer command needs an unambiguous executable path.".into());
    }
    if manifest.items.len() > 512 {
        return Err("Too many Explorer menu commands.".into());
    }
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

    let mut plan = ClassicPlan {
        parent_keys,
        shell_root: format!(
            r"{}\Directory\ContextMenus\FolderPainter\shell",
            base_classes_key
        ),
        values: Vec::new(),
    };
    // Assemble child entries first, so a first-time registration never
    // exposes an empty menu while generating its commands.
    let shell_root = plan.shell_root.clone();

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
                require_id(target)?;
                let safe_id = sanitize_menu_id(&item.id);
                let verb_key = format!(r"{}\{:03}_{}", shell_root, verb_idx, safe_id);
                let cmd_key = format!(r"{}\command", verb_key);
                let cmd = format!(
                    "\"{}\" --context-apply {} \"%V\"",
                    manifest.exe_path, target
                );
                plan.text(&verb_key, Some("MUIVerb"), &item.title)?;
                plan.text(&verb_key, Some("MultiSelectModel"), "Player")?;
                if !item.ico_path.is_empty() {
                    plan.text(&verb_key, Some("Icon"), &item.ico_path)?;
                }
                if pending_separator {
                    plan.dword(&verb_key, "CommandFlags", 0x20)?;
                    pending_separator = false;
                }
                plan.text(&cmd_key, None, &cmd)?;
                verb_idx += 1;
            }
            MenuActionKind::ApplySavedIcon => {
                let target = item.target_id.as_deref().unwrap_or(&item.id);
                if item.title.trim().is_empty() || target.trim().is_empty() {
                    continue;
                }
                require_id(target)?;
                let safe_id = sanitize_menu_id(&item.id);
                let verb_key = format!(r"{}\{:03}_{}", shell_root, verb_idx, safe_id);
                let cmd_key = format!(r"{}\command", verb_key);
                let cmd = format!("\"{}\" --apply-icon {} \"%V\"", manifest.exe_path, target);
                plan.text(&verb_key, Some("MUIVerb"), &item.title)?;
                plan.text(&verb_key, Some("MultiSelectModel"), "Player")?;
                if !item.ico_path.is_empty() {
                    plan.text(&verb_key, Some("Icon"), &item.ico_path)?;
                }
                if pending_separator {
                    plan.dword(&verb_key, "CommandFlags", 0x20)?;
                    pending_separator = false;
                }
                plan.text(&cmd_key, None, &cmd)?;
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
                plan.text(&verb_key, Some("MUIVerb"), label)?;
                plan.text(&verb_key, Some("MultiSelectModel"), "Player")?;
                let ico = if item.ico_path.is_empty() {
                    &manifest.restore_icon_path
                } else {
                    &item.ico_path
                };
                plan.text(&verb_key, Some("Icon"), ico)?;
                if pending_separator {
                    plan.dword(&verb_key, "CommandFlags", 0x20)?;
                    pending_separator = false;
                }
                plan.text(&cmd_key, None, &cmd)?;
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
                plan.text(&verb_key, Some("MUIVerb"), label)?;
                plan.text(&verb_key, Some("MultiSelectModel"), "Player")?;
                let ico = if item.ico_path.is_empty() {
                    &manifest.app_icon_path
                } else {
                    &item.ico_path
                };
                plan.text(&verb_key, Some("Icon"), ico)?;
                if pending_separator {
                    plan.dword(&verb_key, "CommandFlags", 0x20)?;
                    pending_separator = false;
                }
                plan.text(&cmd_key, None, &cmd)?;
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
                plan.text(&verb_key, Some("MUIVerb"), label)?;
                plan.text(&verb_key, Some("MultiSelectModel"), "Player")?;
                let ico = if item.ico_path.is_empty() {
                    &manifest.app_icon_path
                } else {
                    &item.ico_path
                };
                plan.text(&verb_key, Some("Icon"), ico)?;
                if pending_separator {
                    plan.dword(&verb_key, "CommandFlags", 0x20)?;
                    pending_separator = false;
                }
                plan.text(&cmd_key, None, &cmd)?;
                verb_idx += 1;
            }
        }
    }

    if !has_explicit_v2_layout {
        let restore_key = format!(r"{}\990_restore", shell_root);
        let restore_cmd_key = format!(r"{}\command", restore_key);
        let restore_cmd = format!("\"{}\" --context-restore \"%V\"", manifest.exe_path);
        plan.text(&restore_key, Some("MUIVerb"), "Restore Default Icon")?;
        plan.text(&restore_key, Some("Icon"), &manifest.restore_icon_path)?;
        plan.text(&restore_key, Some("MultiSelectModel"), "Player")?;
        plan.dword(&restore_key, "CommandFlags", 0x20)?;
        plan.text(&restore_cmd_key, None, &restore_cmd)?;

        let open_key = format!(r"{}\999_open", shell_root);
        let open_cmd_key = format!(r"{}\command", open_key);
        let open_cmd = format!("\"{}\" --folder \"%V\"", manifest.exe_path);
        plan.text(
            &open_key,
            Some("MUIVerb"),
            "More Icons (Open FolderPainter)...",
        )?;
        plan.text(&open_key, Some("Icon"), &manifest.app_icon_path)?;
        plan.text(&open_key, Some("MultiSelectModel"), "Player")?;
        plan.dword(&open_key, "CommandFlags", 0x20)?;
        plan.text(&open_cmd_key, None, &open_cmd)?;
    }

    if !plan
        .values
        .iter()
        .any(|entry| entry.key.ends_with(r"\command"))
    {
        return Err("Select at least one Explorer menu action before registering.".into());
    }
    for entry in &plan.values {
        if entry
            .key
            .split('\\')
            .any(|segment| segment.encode_utf16().count() > 255)
        {
            return Err(
                "An Explorer registry key name exceeds the Windows 255-character limit.".into(),
            );
        }
    }

    for key in plan.parent_keys.clone() {
        plan.text(&key, Some("MUIVerb"), &manifest.title)?;
        plan.text(&key, Some("Icon"), &manifest.app_icon_path)?;
        plan.text(&key, Some("ExtendedSubCommandsKey"), &subcommands_rel)?;
        plan.text(&key, Some("MultiSelectModel"), "Player")?;
        if include_position {
            plan.text(&key, Some("Position"), "Top")?;
        }
    }
    Ok(plan)
}

#[cfg(windows)]
fn with_key<T>(
    subkey: &str,
    read: impl FnOnce(HKEY) -> Result<T, String>,
) -> Result<Option<T>, String> {
    let wide = HSTRING::from(subkey);
    let mut key = HKEY::default();
    // SAFETY: requested key is read-only and each successful open is closed.
    let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &wide, None, KEY_READ, &mut key) };
    if status == WIN32_ERROR(2) || status == WIN32_ERROR(3) {
        return Ok(None);
    }
    if status != ERROR_SUCCESS {
        return Err(format!(
            "Could not read the Explorer registration: {status:?}"
        ));
    }
    let result = read(key);
    unsafe {
        let _ = RegCloseKey(key);
    }
    result.map(Some)
}

#[cfg(windows)]
pub(super) fn has_owned_classic_keys() -> Result<bool, String> {
    for child in [
        r"Directory\shell\FolderPainter",
        r"Directory\Background\shell\FolderPainter",
        r"Directory\ContextMenus\FolderPainter",
    ] {
        if with_key(&format!(r"{CLASSES_BASE}\{child}"), |_| Ok(()))?.is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(windows)]
fn read_expected_value(entry: &ClassicEntry) -> Result<bool, String> {
    let col = entry.name.as_deref().map(HSTRING::from);
    let name = col
        .as_ref()
        .map_or(PCWSTR::null(), |label| PCWSTR(label.as_ptr()));
    let (want_type, want_data) = match &entry.value {
        ClassicValue::Text(text) => (REG_SZ, to_wide_sz_bytes(text)),
        ClassicValue::Dword(number) => (REG_DWORD, number.to_le_bytes().to_vec()),
    };
    with_key(&entry.key, |key| {
        let mut actual_type = REG_SZ;
        let mut actual_len = want_data.len() as u32;
        let mut actual = vec![0u8; want_data.len()];
        // SAFETY: buffers are sized to the expected value. A longer value
        // returns ERROR_MORE_DATA, never a successful truncated comparison.
        let status = unsafe {
            RegQueryValueExW(
                key,
                name,
                None,
                Some(&mut actual_type),
                Some(actual.as_mut_ptr()),
                Some(&mut actual_len),
            )
        };
        if status == WIN32_ERROR(2) || status == WIN32_ERROR(234) {
            return Ok(false);
        }
        if status != ERROR_SUCCESS {
            return Err(format!(
                "Could not verify an Explorer registry value: {status:?}"
            ));
        }
        Ok(actual_type == want_type
            && actual_len as usize == want_data.len()
            && actual == want_data)
    })
    .map(|value| value.unwrap_or(false))
}

pub fn write_classic_registry_under(
    base_classes_key: &str,
    manifest: &ContextMenuManifest,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        let plan = classic_plan(base_classes_key, manifest)?;
        let snapshot = ClassicRegistrySnapshot::capture(base_classes_key)?;
        plan.verify_staged(base_classes_key)?;
        plan.write_with_snapshot(&snapshot, |_| Ok(()))
    }
    #[cfg(not(windows))]
    {
        let _ = (base_classes_key, manifest);
        Err("Windows Registry integration is only supported on Windows".to_string())
    }
}

#[cfg(windows)]
pub fn write_classic_registry_with_failure_hook_under(
    base_classes_key: &str,
    manifest: &ContextMenuManifest,
    mut on_after_write: impl FnMut(usize) -> Result<(), String>,
) -> Result<(), String> {
    let plan = classic_plan(base_classes_key, manifest)?;
    let snapshot = ClassicRegistrySnapshot::capture(base_classes_key)?;
    plan.verify_staged(base_classes_key)?;
    plan.write_with_snapshot(&snapshot, &mut on_after_write)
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
        .as_chunks::<2>()
        .0
        .iter()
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
