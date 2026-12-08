use crate::cli::preset_id_from_name;
use crate::commands::color_icons::{
    DEFAULT_WINDOWS_FOLDER_PNG, build_preset_ico_bytes, encode_multi_res_ico, list_preset_colors,
};
use serde::{Deserialize, Serialize};
use std::fs;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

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

const APP_ICO_BYTES: &[u8] = include_bytes!("../../icons/icon.ico");
const CLASSES_BASE: &str = r"Software\Classes";
pub const MSIX_PACKAGE_NAME: &str = "FolderPainterContextMenu";
pub const SHELL_EXT_DLL_NAME: &str = "folderpainter_shell_ext.dll";

pub fn escape_powershell_single_quoted(input: &str) -> String {
    input.replace('\'', "''")
}

pub fn should_auto_enable_classic(
    is_dev_build: bool,
    exe_path: &Path,
    settings: &ContextMenuSettings,
    classic_enabled: bool,
    win11_enabled: bool,
) -> bool {
    !is_dev_build
        && !is_dev_executable(exe_path)
        && !settings.classic_opt_out
        && settings.preferred_mode != "win11_modern"
        && !classic_enabled
        && !win11_enabled
}

pub fn should_refresh_active_menu(
    is_dev_build: bool,
    exe_path: &Path,
    exe_changed: bool,
    needs_pkg_upgrade: bool,
) -> bool {
    !is_dev_build && !is_dev_executable(exe_path) && (exe_changed || needs_pkg_upgrade)
}

#[cfg(windows)]
fn run_hidden_powershell(script: &str) -> Result<String, String> {
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    let output = Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            script,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Failed to invoke PowerShell: {}", e))?;

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if output.status.success() {
        Ok(stdout)
    } else if !stderr.is_empty() {
        Err(stderr)
    } else if !stdout.is_empty() {
        Err(stdout)
    } else {
        Err(format!(
            "PowerShell command exited with status {}",
            output.status
        ))
    }
}

pub fn is_win11_modern_registered() -> bool {
    #[cfg(windows)]
    {
        let script = format!(
            "if (Get-AppxPackage -Name '{}' -ErrorAction SilentlyContinue) {{ 'REGISTERED' }}",
            escape_powershell_single_quoted(MSIX_PACKAGE_NAME)
        );
        run_hidden_powershell(&script)
            .map(|out| out.contains("REGISTERED"))
            .unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

pub fn disable_win11_modern_package() -> Result<(), String> {
    #[cfg(windows)]
    {
        let script = format!(
            "Get-AppxPackage -Name '{}' -ErrorAction SilentlyContinue | Remove-AppxPackage -ErrorAction Stop",
            escape_powershell_single_quoted(MSIX_PACKAGE_NAME)
        );
        run_hidden_powershell(&script)?;
    }
    Ok(())
}

pub fn enable_win11_modern_package(
    ctx_dir: &Path,
    resource_dir: Option<&Path>,
    exe_path: &Path,
    app_version: &str,
    trust_cert_if_needed: bool,
) -> Result<(), String> {
    #[cfg(not(windows))]
    {
        let _ = (
            ctx_dir,
            resource_dir,
            exe_path,
            app_version,
            trust_cert_if_needed,
        );
        return Err("Windows 11 modern context menu is only supported on Windows.".to_string());
    }

    #[cfg(windows)]
    {
        if !is_windows_11() {
            return Err(
                "Windows 11 top-level menu requires Windows 11 (build 22000 or newer).".to_string(),
            );
        }

        provision_context_menu_files_with_prune(
            ctx_dir,
            exe_path,
            resource_dir,
            app_version,
            false,
        )?;
        let pkg_dir = ctx_dir.join("pkg").join(app_version);
        let dll_path = pkg_dir.join(SHELL_EXT_DLL_NAME);
        let manifest_path = pkg_dir.join("AppxManifest.xml");
        let msix_path = pkg_dir.join("FolderPainterShell.msix");

        if !dll_path.exists() {
            return Err(format!(
                "Shell extension DLL is missing from {}. Rebuild context menu artifacts or reinstall FolderPainter.",
                pkg_dir.display()
            ));
        }

        let pkg_name_esc = escape_powershell_single_quoted(MSIX_PACKAGE_NAME);
        let pkg_dir_esc = escape_powershell_single_quoted(&pkg_dir.to_string_lossy());

        if is_developer_mode_enabled() && manifest_path.exists() {
            let manifest_esc = escape_powershell_single_quoted(&manifest_path.to_string_lossy());
            let script = format!(
                "$existing = Get-AppxPackage -Name '{name}' -ErrorAction SilentlyContinue; \
                 if ($existing) {{ $existing | Remove-AppxPackage -ErrorAction Stop }}; \
                 Add-AppxPackage -Register '{manifest}' -ExternalLocation '{ext}' -ErrorAction Stop",
                name = pkg_name_esc,
                manifest = manifest_esc,
                ext = pkg_dir_esc
            );
            run_hidden_powershell(&script).map_err(|e| {
                format!(
                    "Failed to register Windows 11 context menu Sparse Package: {}",
                    e
                )
            })?;
        } else if msix_path.exists() {
            let msix_esc = escape_powershell_single_quoted(&msix_path.to_string_lossy());
            let sig_status = run_hidden_powershell(&format!(
                "(Get-AuthenticodeSignature -FilePath '{}').Status.ToString()",
                msix_esc
            ))
            .unwrap_or_else(|_| "UnknownError".to_string());

            if sig_status != "Valid" {
                if trust_cert_if_needed {
                    let temp_cer = std::env::temp_dir().join("FolderPainterShell.cer");
                    let temp_cer_esc =
                        escape_powershell_single_quoted(&temp_cer.to_string_lossy());
                    let export_script = format!(
                        "$cert = (Get-AuthenticodeSignature -FilePath '{msix}').SignerCertificate; \
                         if (-not $cert) {{ throw 'NO_CERT' }}; \
                         Export-Certificate -Cert $cert -FilePath '{cer}' -Force | Out-Null",
                        msix = msix_esc,
                        cer = temp_cer_esc
                    );
                    if run_hidden_powershell(&export_script).is_err() {
                        return Err(
                            "Windows 11 Modern top-level menu requires Windows Developer Mode (Settings > System > For developers) or a signed Sparse MSIX package."
                                .to_string(),
                        );
                    }
                    let trust_script = format!(
                        "Start-Process -FilePath 'certutil.exe' -ArgumentList '-addstore','TrustedPeople','{cer}' -Verb RunAs -Wait",
                        cer = temp_cer_esc
                    );
                    let trust_res = run_hidden_powershell(&trust_script);
                    let _ = fs::remove_file(&temp_cer);
                    trust_res.map_err(|e| format!("Failed to trust MSIX certificate: {}", e))?;
                } else {
                    return Err(
                        "Windows 11 Modern top-level menu requires Windows Developer Mode (Settings > System > For developers) or a signed Sparse MSIX package."
                            .to_string(),
                    );
                }
            }

            let install_script = format!(
                "$existing = Get-AppxPackage -Name '{name}' -ErrorAction SilentlyContinue; \
                 if ($existing) {{ $existing | Remove-AppxPackage -ErrorAction Stop }}; \
                 Add-AppxPackage -Path '{msix}' -ExternalLocation '{ext}' -ErrorAction Stop",
                name = pkg_name_esc,
                msix = msix_esc,
                ext = pkg_dir_esc
            );
            run_hidden_powershell(&install_script).map_err(|e| {
                format!(
                    "Failed to install Sparse MSIX package for Windows 11 top-level menu: {}",
                    e
                )
            })?;
        } else {
            return Err(
                "Windows 11 Modern top-level menu requires Windows Developer Mode enabled (Settings > System > For developers) or a bundled Sparse MSIX package."
                    .to_string(),
            );
        }

        if !is_win11_modern_registered() {
            return Err(
                "Windows 11 context menu registration completed, but package status could not be verified."
                    .to_string(),
            );
        }

        prune_old_staged_packages(&ctx_dir.join("pkg"), app_version);

        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ContextMenuMode {
    Off,
    Classic,
    Win11Modern,
}

impl ContextMenuMode {
    pub fn from_str_mode(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "off" => Ok(Self::Off),
            "classic" => Ok(Self::Classic),
            "win11_modern" => Ok(Self::Win11Modern),
            other => Err(format!("Unknown context menu mode: {}", other)),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Classic => "classic",
            Self::Win11Modern => "win11_modern",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextMenuStatus {
    pub mode: String,
    pub classic_enabled: bool,
    pub win11_modern_enabled: bool,
    pub classic_opt_out: bool,
    pub win11_supported: bool,
    pub developer_mode_enabled: bool,
    pub has_msix_artifacts: bool,
    pub exe_path: String,
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ContextMenuSettings {
    #[serde(default)]
    pub classic_opt_out: bool,
    #[serde(default = "default_preferred_mode")]
    pub preferred_mode: String,
}

fn default_preferred_mode() -> String {
    "auto".to_string()
}

impl Default for ContextMenuSettings {
    fn default() -> Self {
        Self {
            classic_opt_out: false,
            preferred_mode: default_preferred_mode(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ContextMenuItem {
    pub id: String,
    pub title: String,
    pub ico_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ContextMenuManifest {
    pub version: u32,
    pub title: String,
    pub exe_path: String,
    pub app_icon_path: String,
    pub restore_icon_path: String,
    pub items: Vec<ContextMenuItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeTransitionPlan {
    pub write_classic: bool,
    pub remove_classic: bool,
    pub register_win11: bool,
    pub unregister_win11: bool,
    pub opt_out: bool,
}

pub fn plan_mode_transition(target: &ContextMenuMode) -> ModeTransitionPlan {
    match target {
        ContextMenuMode::Off => ModeTransitionPlan {
            write_classic: false,
            remove_classic: true,
            register_win11: false,
            unregister_win11: true,
            opt_out: true,
        },
        ContextMenuMode::Classic => ModeTransitionPlan {
            write_classic: true,
            remove_classic: false,
            register_win11: false,
            unregister_win11: true,
            opt_out: false,
        },
        ContextMenuMode::Win11Modern => ModeTransitionPlan {
            write_classic: false,
            remove_classic: true,
            register_win11: true,
            unregister_win11: false,
            opt_out: false,
        },
    }
}

pub fn get_app_data_dir() -> Result<PathBuf, String> {
    let dir = dirs::data_local_dir()
        .ok_or_else(|| "Unable to resolve local AppData directory".to_string())?
        .join("FolderPainter");
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create AppData directory: {}", e))?;
    Ok(dir)
}

pub fn get_context_menu_dir() -> Result<PathBuf, String> {
    Ok(get_app_data_dir()?.join("context_menu"))
}

pub fn get_settings_path() -> Result<PathBuf, String> {
    Ok(get_app_data_dir()?.join("settings.json"))
}

pub fn load_settings_from_path(path: &Path) -> ContextMenuSettings {
    if !path.exists() {
        return ContextMenuSettings::default();
    }
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<ContextMenuSettings>(&raw).ok())
        .unwrap_or_default()
}

pub fn save_settings_to_path(path: &Path, settings: &ContextMenuSettings) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| e.to_string())
}

pub fn resolve_context_menu_bundle_dir(res_root: &Path) -> Option<PathBuf> {
    let isolated = res_root.join("context_menu_bundle");
    if isolated.is_dir() {
        return Some(isolated);
    }
    let legacy = res_root.join("context_menu");
    if legacy.is_dir() {
        return Some(legacy);
    }
    None
}

fn normalize_path_for_prefix(path: &Path) -> String {
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut s = resolved
        .to_string_lossy()
        .replace('/', "\\")
        .to_ascii_lowercase();
    if let Some(stripped) = s.strip_prefix(r"\\?\unc\") {
        s = format!(r"\\{}", stripped);
    } else if let Some(stripped) = s.strip_prefix(r"\\?\") {
        s = stripped.to_string();
    }
    while s.ends_with('\\') && s.len() > 3 {
        s.pop();
    }
    s
}

pub fn is_same_or_descendant_path(candidate: &Path, target: &Path) -> bool {
    let cand_norm = normalize_path_for_prefix(candidate);
    let target_norm = normalize_path_for_prefix(target);
    if cand_norm == target_norm {
        return true;
    }
    let prefix = if cand_norm.ends_with('\\') {
        cand_norm
    } else {
        format!(r"{}\", cand_norm)
    };
    target_norm.starts_with(&prefix)
}

fn remove_dir_all_long(path: &Path) {
    if !path.exists() {
        return;
    }
    let root = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    fn walk_remove(dir: &Path) {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let p = dir.join(entry.file_name());
                let is_dir = entry
                    .file_type()
                    .map(|ft| ft.is_dir() && !ft.is_symlink())
                    .unwrap_or(false);
                if is_dir {
                    walk_remove(&p);
                } else {
                    let _ = fs::remove_file(&p);
                }
            }
        }
        let _ = fs::remove_dir(dir);
    }
    walk_remove(&root);
}

fn copy_dir_recursive_with_guard(src: &Path, dst: &Path, dst_root: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("Failed to create {}: {}", dst.display(), e))?;
    let entries = fs::read_dir(src).map_err(|e| format!("Failed to read {}: {}", src.display(), e))?;
    for entry in entries.flatten() {
        let src_path = entry.path();
        if is_same_or_descendant_path(&src_path, dst_root) {
            continue;
        }
        if let Some(name) = entry.file_name().to_str() {
            // Skip runtime siblings when migrating from an overlapping legacy directory
            if name.eq_ignore_ascii_case("pkg")
                || name.eq_ignore_ascii_case("icons")
                || name.eq_ignore_ascii_case("menu.json")
            {
                if is_same_or_descendant_path(src, dst_root) {
                    continue;
                }
            }
        }
        let dst_path = dst.join(entry.file_name());
        if src_path.is_dir() {
            copy_dir_recursive_with_guard(&src_path, &dst_path, dst_root)?;
        } else {
            fs::copy(&src_path, &dst_path)
                .map_err(|e| format!("Failed to copy {}: {}", src_path.display(), e))?;
        }
    }
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    copy_dir_recursive_with_guard(src, dst, dst)
}

pub fn prune_old_staged_packages(pkg_root: &Path, keep_version: &str) {
    let Ok(entries) = fs::read_dir(pkg_root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                if name != keep_version {
                    remove_dir_all_long(&path);
                }
            }
        }
    }
}

pub fn provision_context_menu_files_with_prune(
    base_dir: &Path,
    exe_path: &Path,
    resource_dir: Option<&Path>,
    app_version: &str,
    prune_old_pkgs: bool,
) -> Result<ContextMenuManifest, String> {
    let icons_dir = base_dir.join("icons");
    fs::create_dir_all(&icons_dir)
        .map_err(|e| format!("Failed to create context menu icons dir: {}", e))?;

    let app_icon_path = icons_dir.join("app.ico");
    if !app_icon_path.exists() {
        fs::write(&app_icon_path, APP_ICO_BYTES)
            .map_err(|e| format!("Failed to write app.ico: {}", e))?;
    }

    let restore_icon_path = icons_dir.join("restore.ico");
    if !restore_icon_path.exists() {
        let default_img = image::load_from_memory(DEFAULT_WINDOWS_FOLDER_PNG)
            .map_err(|e| format!("Failed to decode default folder PNG: {}", e))?
            .to_rgba8();
        let restore_ico = encode_multi_res_ico(&default_img)
            .map_err(|e| format!("Failed to encode restore.ico: {}", e))?;
        fs::write(&restore_icon_path, restore_ico)
            .map_err(|e| format!("Failed to write restore.ico: {}", e))?;
    }

    let mut items = Vec::new();
    for preset in list_preset_colors() {
        let id = preset_id_from_name(&preset.name);
        let ico_path = icons_dir.join(format!("{}.ico", id));
        if !ico_path.exists() {
            let ico_bytes = build_preset_ico_bytes(preset.hue, preset.saturation, preset.lightness)?;
            fs::write(&ico_path, ico_bytes)
                .map_err(|e| format!("Failed to write preset icon {}: {}", id, e))?;
        }
        items.push(ContextMenuItem {
            id,
            title: preset.name,
            ico_path: ico_path.to_string_lossy().to_string(),
        });
    }

    if let Some(res_root) = resource_dir {
        if let Some(ctx_res) = resolve_context_menu_bundle_dir(res_root) {
            let pkg_root = base_dir.join("pkg");
            let target_pkg = pkg_root.join(app_version);
            copy_dir_recursive(&ctx_res, &target_pkg)?;
            let leftover_nested_pkg = target_pkg.join("pkg");
            if leftover_nested_pkg.exists() {
                remove_dir_all_long(&leftover_nested_pkg);
            }
            if prune_old_pkgs {
                prune_old_staged_packages(&pkg_root, app_version);
            }
        }
    }

    let manifest = ContextMenuManifest {
        version: 1,
        title: "Change Folder Icon".to_string(),
        exe_path: exe_path.to_string_lossy().to_string(),
        app_icon_path: app_icon_path.to_string_lossy().to_string(),
        restore_icon_path: restore_icon_path.to_string_lossy().to_string(),
        items,
    };

    let json = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
    fs::write(base_dir.join("menu.json"), json)
        .map_err(|e| format!("Failed to write menu.json: {}", e))?;

    Ok(manifest)
}

pub fn provision_context_menu_files(
    base_dir: &Path,
    exe_path: &Path,
    resource_dir: Option<&Path>,
    app_version: &str,
) -> Result<ContextMenuManifest, String> {
    provision_context_menu_files_with_prune(base_dir, exe_path, resource_dir, app_version, true)
}

#[cfg(windows)]
fn to_wide_sz_bytes(value: &str) -> Vec<u8> {
    let mut wide: Vec<u16> = value.encode_utf16().collect();
    wide.push(0);
    wide.iter().flat_map(|u| u.to_le_bytes()).collect()
}

#[cfg(windows)]
fn reg_set_sz(subkey: &str, value_name: Option<&str>, data: &str) -> Result<(), String> {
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
fn reg_set_dword(subkey: &str, value_name: &str, data: u32) -> Result<(), String> {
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
fn reg_key_exists(subkey: &str) -> bool {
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
fn reg_delete_tree_if_present(subkey: &str) -> Result<(), String> {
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
            format!(r"{}\Directory\Background\shell\FolderPainter", base_classes_key),
        ];

        for key in &parent_keys {
            reg_set_sz(key, Some("MUIVerb"), &manifest.title)?;
            reg_set_sz(key, Some("Icon"), &manifest.app_icon_path)?;
            reg_set_sz(key, Some("ExtendedSubCommandsKey"), &subcommands_rel)?;
        }

        let shell_root = format!(r"{}\Directory\ContextMenus\FolderPainter\shell", base_classes_key);
        let _ = reg_delete_tree_if_present(&shell_root);

        for (idx, item) in manifest.items.iter().enumerate() {
            let verb_key = format!(r"{}\{:02}_{}", shell_root, idx, item.id);
            let cmd_key = format!(r"{}\command", verb_key);
            let cmd = format!("\"{}\" --context-apply {} \"%V\"", manifest.exe_path, item.id);
            reg_set_sz(&verb_key, Some("MUIVerb"), &item.title)?;
            reg_set_sz(&verb_key, Some("Icon"), &item.ico_path)?;
            reg_set_sz(&cmd_key, None, &cmd)?;
        }

        let restore_key = format!(r"{}\90_restore", shell_root);
        let restore_cmd_key = format!(r"{}\command", restore_key);
        let restore_cmd = format!("\"{}\" --context-restore \"%V\"", manifest.exe_path);
        reg_set_sz(&restore_key, Some("MUIVerb"), "Restore Default Icon")?;
        reg_set_sz(&restore_key, Some("Icon"), &manifest.restore_icon_path)?;
        reg_set_dword(&restore_key, "CommandFlags", 0x20)?;
        reg_set_sz(&restore_cmd_key, None, &restore_cmd)?;

        let open_key = format!(r"{}\99_open", shell_root);
        let open_cmd_key = format!(r"{}\command", open_key);
        let open_cmd = format!("\"{}\" --folder \"%V\"", manifest.exe_path);
        reg_set_sz(&open_key, Some("MUIVerb"), "More Icons (Open FolderPainter)...")?;
        reg_set_sz(&open_key, Some("Icon"), &manifest.app_icon_path)?;
        reg_set_dword(&open_key, "CommandFlags", 0x20)?;
        reg_set_sz(&open_cmd_key, None, &open_cmd)?;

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
        reg_delete_tree_if_present(&format!(r"{}\Directory\shell\FolderPainter", base_classes_key))?;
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
        reg_key_exists(&format!(r"{}\Directory\shell\FolderPainter", base_classes_key))
            && reg_key_exists(&format!(
                r"{}\Directory\ContextMenus\FolderPainter\shell",
                base_classes_key
            ))
    }
}

#[cfg(windows)]
fn read_hklm_string(subkey: &str, value_name: &str) -> Option<String> {
    let subkey_w = HSTRING::from(subkey);
    let mut hkey = HKEY::default();
    if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, &subkey_w, None, KEY_READ, &mut hkey) } != ERROR_SUCCESS {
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
    if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, &subkey_w, None, KEY_READ, &mut hkey) } != ERROR_SUCCESS {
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

pub fn current_exe_or_fallback() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("FolderPainter.exe"))
}

pub fn is_dev_executable(exe_path: &Path) -> bool {
    let normalized = exe_path.to_string_lossy().to_ascii_lowercase();
    normalized.contains(r"\target\debug\") || normalized.contains("/target/debug/")
}

pub fn register_classic_cli_if_allowed() -> Result<(), String> {
    let settings_path = get_settings_path()?;
    let mut settings = load_settings_from_path(&settings_path);
    let ctx_dir = get_context_menu_dir()?;
    let exe_path = current_exe_or_fallback();
    let res_dir = exe_path.parent().map(Path::to_path_buf);
    let version = env!("CARGO_PKG_VERSION");

    if settings.preferred_mode == "win11_modern" {
        if enable_win11_modern_package(
            &ctx_dir,
            res_dir.as_deref(),
            &exe_path,
            version,
            false,
        )
        .is_ok()
        {
            return Ok(());
        }
        if settings.classic_opt_out {
            return Ok(());
        }
        // Fallback cleanly to Classic so manual reinstalls never leave the user with no menu.
        settings.preferred_mode = "classic".to_string();
        let _ = save_settings_to_path(&settings_path, &settings);
    }

    if settings.classic_opt_out {
        let _ = provision_context_menu_files(
            &ctx_dir,
            &exe_path,
            res_dir.as_deref(),
            version,
        );
        return Ok(());
    }

    let manifest = provision_context_menu_files(
        &ctx_dir,
        &exe_path,
        res_dir.as_deref(),
        version,
    )?;
    write_classic_registry_under(CLASSES_BASE, &manifest)
}

pub fn uninstall_cleanup_cli() -> Result<(), String> {
    let _ = remove_classic_registry_under(CLASSES_BASE);
    let _ = disable_win11_modern_package();
    if let Ok(settings_path) = get_settings_path() {
        if settings_path.exists() {
            let mut settings = load_settings_from_path(&settings_path);
            if !settings.classic_opt_out && settings.preferred_mode == "win11_modern" {
                settings.preferred_mode = "classic".to_string();
                let _ = save_settings_to_path(&settings_path, &settings);
            }
        }
    }
    if let Ok(ctx_dir) = get_context_menu_dir() {
        remove_dir_all_long(&ctx_dir);
    }
    Ok(())
}

pub fn apply_startup_context_menu_sync(
    is_dev_build: bool,
    resource_dir: Option<&Path>,
    app_version: &str,
) {
    let Ok(ctx_dir) = get_context_menu_dir() else {
        return;
    };
    let Ok(settings_path) = get_settings_path() else {
        return;
    };
    let settings = load_settings_from_path(&settings_path);
    let exe_path = current_exe_or_fallback();

    let classic_enabled = check_classic_registry_under(CLASSES_BASE);
    let win11_enabled = is_win11_modern_registered();

    if should_auto_enable_classic(
        is_dev_build,
        &exe_path,
        &settings,
        classic_enabled,
        win11_enabled,
    ) {
        if let Ok(manifest) =
            provision_context_menu_files(&ctx_dir, &exe_path, resource_dir, app_version)
        {
            let _ = write_classic_registry_under(CLASSES_BASE, &manifest);
        }
        return;
    }

    if win11_enabled {
        let menu_file = ctx_dir.join("menu.json");
        let target_pkg = ctx_dir.join("pkg").join(app_version);
        let exe_changed = fs::read_to_string(&menu_file)
            .ok()
            .and_then(|raw| serde_json::from_str::<ContextMenuManifest>(&raw).ok())
            .map(|m| m.exe_path != exe_path.to_string_lossy())
            .unwrap_or(true);
        let needs_pkg_upgrade = resource_dir
            .and_then(resolve_context_menu_bundle_dir)
            .map(|_| !target_pkg.join(SHELL_EXT_DLL_NAME).exists())
            .unwrap_or(false);

        if should_refresh_active_menu(is_dev_build, &exe_path, exe_changed, needs_pkg_upgrade) {
            if needs_pkg_upgrade {
                let _ = enable_win11_modern_package(
                    &ctx_dir,
                    resource_dir,
                    &exe_path,
                    app_version,
                    false,
                );
            } else {
                let _ = provision_context_menu_files_with_prune(
                    &ctx_dir,
                    &exe_path,
                    resource_dir,
                    app_version,
                    false,
                );
            }
        }
    } else if classic_enabled {
        let menu_file = ctx_dir.join("menu.json");
        let needs_refresh = fs::read_to_string(&menu_file)
            .ok()
            .and_then(|raw| serde_json::from_str::<ContextMenuManifest>(&raw).ok())
            .map(|m| m.exe_path != exe_path.to_string_lossy())
            .unwrap_or(true);
        if should_refresh_active_menu(is_dev_build, &exe_path, needs_refresh, false) {
            if let Ok(manifest) =
                provision_context_menu_files(&ctx_dir, &exe_path, resource_dir, app_version)
            {
                let _ = write_classic_registry_under(CLASSES_BASE, &manifest);
            }
        }
    } else if let Some(res) = resource_dir {
        let pkg_root = ctx_dir.join("pkg");
        let target_pkg = pkg_root.join(app_version);
        if !target_pkg.exists()
            && resolve_context_menu_bundle_dir(res).is_some()
            && !is_dev_build
            && !is_dev_executable(&exe_path)
        {
            let _ = provision_context_menu_files(&ctx_dir, &exe_path, resource_dir, app_version);
        } else {
            prune_old_staged_packages(&pkg_root, app_version);
        }
    }
}

fn get_context_menu_status_blocking(resource_dir: Option<PathBuf>) -> Result<ContextMenuStatus, String> {
    let settings_path = get_settings_path()?;
    let settings = load_settings_from_path(&settings_path);
    let classic_enabled = check_classic_registry_under(CLASSES_BASE);
    let win11_modern_enabled = is_win11_modern_registered();
    let exe_path = current_exe_or_fallback();
    let ctx_dir = get_context_menu_dir()?;
    let version = env!("CARGO_PKG_VERSION").to_string();

    let has_staged = ctx_dir
        .join("pkg")
        .join(&version)
        .join(SHELL_EXT_DLL_NAME)
        .exists();
    let has_bundled = resource_dir
        .as_deref()
        .and_then(resolve_context_menu_bundle_dir)
        .map(|d| d.join(SHELL_EXT_DLL_NAME).exists())
        .unwrap_or(false);

    let mode = if win11_modern_enabled {
        ContextMenuMode::Win11Modern.as_str().to_string()
    } else if classic_enabled {
        ContextMenuMode::Classic.as_str().to_string()
    } else {
        ContextMenuMode::Off.as_str().to_string()
    };

    Ok(ContextMenuStatus {
        mode,
        classic_enabled,
        win11_modern_enabled,
        classic_opt_out: settings.classic_opt_out,
        win11_supported: is_windows_11(),
        developer_mode_enabled: is_developer_mode_enabled(),
        has_msix_artifacts: has_staged || has_bundled,
        exe_path: exe_path.to_string_lossy().to_string(),
        version,
    })
}

#[tauri::command]
pub async fn get_context_menu_status(app: tauri::AppHandle) -> Result<ContextMenuStatus, String> {
    use tauri::Manager;
    let resource_dir = app.path().resource_dir().ok();
    tauri::async_runtime::spawn_blocking(move || get_context_menu_status_blocking(resource_dir))
        .await
        .map_err(|e| format!("Failed to check context menu status: {}", e))?
}

#[tauri::command]
pub async fn set_context_menu_mode(
    app: tauri::AppHandle,
    mode: String,
    trust_cert_if_needed: Option<bool>,
) -> Result<ContextMenuStatus, String> {
    use tauri::Manager;
    let resource_dir = app.path().resource_dir().ok();
    tauri::async_runtime::spawn_blocking(move || {
        let target = ContextMenuMode::from_str_mode(&mode)?;
        let plan = plan_mode_transition(&target);

        let ctx_dir = get_context_menu_dir()?;
        let settings_path = get_settings_path()?;
        let mut settings = load_settings_from_path(&settings_path);
        let exe_path = current_exe_or_fallback();
        let version = env!("CARGO_PKG_VERSION");

        if plan.register_win11 {
            enable_win11_modern_package(
                &ctx_dir,
                resource_dir.as_deref(),
                &exe_path,
                version,
                trust_cert_if_needed.unwrap_or(false),
            )?;
        }

        if plan.unregister_win11 {
            disable_win11_modern_package()?;
        }

        if plan.remove_classic {
            remove_classic_registry_under(CLASSES_BASE)?;
        }

        if plan.write_classic {
            let manifest = provision_context_menu_files(
                &ctx_dir,
                &exe_path,
                resource_dir.as_deref(),
                version,
            )?;
            write_classic_registry_under(CLASSES_BASE, &manifest)?;
        }

        settings.classic_opt_out = plan.opt_out;
        settings.preferred_mode = target.as_str().to_string();
        save_settings_to_path(&settings_path, &settings)?;

        get_context_menu_status_blocking(resource_dir)
    })
    .await
    .map_err(|e| format!("Failed to update context menu mode: {}", e))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn test_provision_context_menu_writes_manifest_icons_and_prunes_old_pkg() {
        let temp_dir = std::env::temp_dir().join(format!(
            "fp_ctx_prov_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let res_dir = temp_dir.join("resources");
        let ctx_res = res_dir.join("context_menu");
        fs::create_dir_all(ctx_res.join("Assets")).unwrap();
        fs::write(ctx_res.join("folderpainter_shell_ext.dll"), b"dll").unwrap();
        fs::write(ctx_res.join("AppxManifest.xml"), b"<Package/>").unwrap();
        fs::write(ctx_res.join("Assets").join("StoreLogo.png"), b"png").unwrap();

        let base_dir = temp_dir.join("context_menu");
        let stale_pkg = base_dir.join("pkg").join("0.2.3");
        fs::create_dir_all(&stale_pkg).unwrap();
        fs::write(stale_pkg.join("folderpainter_shell_ext.dll"), b"old").unwrap();

        let fake_exe = temp_dir.join("FolderPainter.exe");
        let manifest = provision_context_menu_files(&base_dir, &fake_exe, Some(&res_dir), "0.2.5")
            .expect("should provision menu files");

        assert!(base_dir.join("menu.json").exists());
        assert!(Path::new(&manifest.app_icon_path).exists());
        assert!(Path::new(&manifest.restore_icon_path).exists());
        assert_eq!(manifest.items.len(), 13);
        for item in &manifest.items {
            assert!(Path::new(&item.ico_path).exists());
        }
        assert!(
            base_dir
                .join("pkg")
                .join("0.2.5")
                .join(SHELL_EXT_DLL_NAME)
                .exists()
        );
        assert!(!stale_pkg.exists(), "Stale pkg directory should be pruned");

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_hkcu_registry_roundtrip_isolated_test_key() {
        let unique_base = format!(
            r"Software\Classes\FolderPainterTest_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let manifest = ContextMenuManifest {
            version: 1,
            title: "Change Folder Icon".to_string(),
            exe_path: r"C:\Apps\FolderPainter.exe".to_string(),
            app_icon_path: r"C:\Apps\app.ico".to_string(),
            restore_icon_path: r"C:\Apps\restore.ico".to_string(),
            items: vec![ContextMenuItem {
                id: "crimson_red".to_string(),
                title: "Crimson Red".to_string(),
                ico_path: r"C:\Apps\red.ico".to_string(),
            }],
        };

        write_classic_registry_under(&unique_base, &manifest).expect("write test registry keys");
        assert!(check_classic_registry_under(&unique_base));

        remove_classic_registry_under(&unique_base).expect("cleanup test registry keys");
        assert!(!check_classic_registry_under(&unique_base));
    }

    #[test]
    fn test_settings_opt_out_persists() {
        let temp_dir = std::env::temp_dir().join(format!(
            "fp_ctx_set_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&temp_dir).unwrap();
        let path = temp_dir.join("settings.json");

        let saved = ContextMenuSettings {
            classic_opt_out: true,
            preferred_mode: "off".to_string(),
        };
        save_settings_to_path(&path, &saved).unwrap();
        let loaded = load_settings_from_path(&path);
        assert_eq!(loaded, saved);

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_mode_transition_plan_suppresses_classic_for_win11() {
        let to_win11 = plan_mode_transition(&ContextMenuMode::Win11Modern);
        assert_eq!(
            to_win11,
            ModeTransitionPlan {
                write_classic: false,
                remove_classic: true,
                register_win11: true,
                unregister_win11: false,
                opt_out: false,
            }
        );

        let to_classic = plan_mode_transition(&ContextMenuMode::Classic);
        assert_eq!(
            to_classic,
            ModeTransitionPlan {
                write_classic: true,
                remove_classic: false,
                register_win11: false,
                unregister_win11: true,
                opt_out: false,
            }
        );

        let to_off = plan_mode_transition(&ContextMenuMode::Off);
        assert_eq!(
            to_off,
            ModeTransitionPlan {
                write_classic: false,
                remove_classic: true,
                register_win11: false,
                unregister_win11: true,
                opt_out: true,
            }
        );
    }

    #[test]
    fn test_escape_powershell_single_quoted() {
        assert_eq!(
            escape_powershell_single_quoted(r"C:\Users\O'Connor\AppData\Local\pkg"),
            r"C:\Users\O''Connor\AppData\Local\pkg"
        );
    }

    #[test]
    fn test_should_auto_enable_classic_guards() {
        let prod = Path::new(r"C:\Program Files\FolderPainter\FolderPainter.exe");
        let dev = Path::new(r"D:\Repo\src-tauri\target\debug\folderpainter.exe");
        let default_settings = ContextMenuSettings::default();
        let win11_settings = ContextMenuSettings {
            classic_opt_out: false,
            preferred_mode: "win11_modern".to_string(),
        };
        let opted_out = ContextMenuSettings {
            classic_opt_out: true,
            preferred_mode: "off".to_string(),
        };

        assert!(should_auto_enable_classic(false, prod, &default_settings, false, false));
        assert!(!should_auto_enable_classic(true, prod, &default_settings, false, false));
        assert!(!should_auto_enable_classic(false, dev, &default_settings, false, false));
        assert!(!should_auto_enable_classic(false, prod, &opted_out, false, false));
        assert!(!should_auto_enable_classic(false, prod, &win11_settings, false, false));
        assert!(!should_auto_enable_classic(false, prod, &default_settings, true, false));
        assert!(!should_auto_enable_classic(false, prod, &default_settings, false, true));
    }

    #[test]
    fn test_should_refresh_active_menu_blocks_dev_builds_even_when_manifest_exists() {
        let prod = Path::new(r"C:\Program Files\FolderPainter\FolderPainter.exe");
        let dev = Path::new(r"D:\Repo\src-tauri\target\debug\folderpainter.exe");

        assert!(should_refresh_active_menu(false, prod, true, false));
        assert!(should_refresh_active_menu(false, prod, false, true));
        assert!(!should_refresh_active_menu(false, prod, false, false));
        assert!(!should_refresh_active_menu(true, prod, true, true));
        assert!(!should_refresh_active_menu(false, dev, true, true));
    }

    #[test]
    fn test_provision_context_menu_can_defer_pruning_until_activation_succeeds() {
        let temp_dir = std::env::temp_dir().join(format!(
            "fp_ctx_defer_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let res_dir = temp_dir.join("resources");
        let ctx_res = res_dir.join("context_menu");
        fs::create_dir_all(ctx_res.join("Assets")).unwrap();
        fs::write(ctx_res.join(SHELL_EXT_DLL_NAME), b"dll").unwrap();
        fs::write(ctx_res.join("AppxManifest.xml"), b"<Package/>").unwrap();
        fs::write(ctx_res.join("Assets").join("StoreLogo.png"), b"png").unwrap();

        let base_dir = temp_dir.join("context_menu");
        let stale_pkg = base_dir.join("pkg").join("0.2.3");
        fs::create_dir_all(&stale_pkg).unwrap();
        fs::write(stale_pkg.join(SHELL_EXT_DLL_NAME), b"old").unwrap();

        let fake_exe = temp_dir.join("FolderPainter.exe");
        let _manifest = provision_context_menu_files_with_prune(
            &base_dir,
            &fake_exe,
            Some(&res_dir),
            "0.2.5",
            false,
        )
        .expect("should provision without pruning");

        assert!(base_dir.join("pkg").join("0.2.5").join(SHELL_EXT_DLL_NAME).exists());
        assert!(stale_pkg.exists(), "Deferred pruning must preserve old pkg until activation succeeds");

        prune_old_staged_packages(&base_dir.join("pkg"), "0.2.5");
        assert!(!stale_pkg.exists());

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_resolve_context_menu_bundle_dir_prefers_isolated_bundle() {
        let temp_dir = std::env::temp_dir().join(format!(
            "fp_ctx_res_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let legacy = temp_dir.join("context_menu");
        let isolated = temp_dir.join("context_menu_bundle");
        fs::create_dir_all(&legacy).unwrap();
        assert_eq!(resolve_context_menu_bundle_dir(&temp_dir), Some(legacy));

        fs::create_dir_all(&isolated).unwrap();
        assert_eq!(resolve_context_menu_bundle_dir(&temp_dir), Some(isolated));

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_is_same_or_descendant_path_guards_against_self_recursion() {
        let root = Path::new(r"C:\Users\Test\AppData\Local\FolderPainter\context_menu");
        let pkg_entry = root.join("pkg");
        let nested_dst = pkg_entry.join("0.2.4");
        let assets = root.join("Assets");

        assert!(is_same_or_descendant_path(&pkg_entry, &nested_dst));
        assert!(is_same_or_descendant_path(&nested_dst, &nested_dst));
        assert!(!is_same_or_descendant_path(&assets, &nested_dst));
    }
}
