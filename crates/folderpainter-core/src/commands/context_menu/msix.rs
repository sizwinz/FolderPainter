use super::*;
use std::fs;
use std::io::Read;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
#[cfg(windows)]
use windows::Win32::Foundation::ERROR_NO_MORE_ITEMS;
#[cfg(windows)]
use windows::Win32::Foundation::ERROR_SUCCESS;
#[cfg(windows)]
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, RegCloseKey, RegEnumKeyExW, RegOpenKeyExW,
};
#[cfg(windows)]
use windows::core::HSTRING;

pub fn escape_powershell_single_quoted(input: &str) -> String {
    input.replace('\'', "''")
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

pub fn has_package_prefix_in_names(names: &[String], package_name: &str) -> bool {
    let prefix = format!("{}_", package_name);
    names.iter().any(|name| name.starts_with(&prefix))
}

#[cfg(windows)]
fn enum_hkcu_subkey_names(subkey: &str) -> Vec<String> {
    let subkey_w = HSTRING::from(subkey);
    let mut hkey = HKEY::default();
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &subkey_w, None, KEY_READ, &mut hkey) }
        != ERROR_SUCCESS
    {
        return Vec::new();
    }
    let mut names = Vec::new();
    let mut idx = 0u32;
    let mut buf = [0u16; 260];
    loop {
        let mut len = buf.len() as u32;
        let status = unsafe {
            RegEnumKeyExW(
                hkey,
                idx,
                Some(windows::core::PWSTR(buf.as_mut_ptr())),
                &mut len,
                None,
                None,
                None,
                None,
            )
        };
        if status == ERROR_NO_MORE_ITEMS {
            break;
        }
        if status == ERROR_SUCCESS {
            names.push(String::from_utf16_lossy(&buf[..len as usize]));
        }
        idx += 1;
    }
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    names
}

pub fn is_win11_modern_registered() -> bool {
    #[cfg(windows)]
    {
        let names = enum_hkcu_subkey_names(
            r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages",
        );
        has_package_prefix_in_names(&names, MSIX_PACKAGE_NAME)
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

pub(super) fn register_staged_modern_package(
    pkg_dir: &Path,
    trust_cert_if_needed: bool,
) -> Result<(), String> {
    #[cfg(not(windows))]
    {
        let _ = (pkg_dir, trust_cert_if_needed);
        return Err("Windows 11 modern context menu is only supported on Windows.".to_string());
    }

    #[cfg(windows)]
    {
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
                    let temp_cer_esc = escape_powershell_single_quoted(&temp_cer.to_string_lossy());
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

        Ok(())
    }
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

        provision_default_or_pinned_manifest(ctx_dir, exe_path, resource_dir, app_version, false)?;
        let pkg_dir = ctx_dir.join("pkg").join(app_version);
        register_staged_modern_package(&pkg_dir, trust_cert_if_needed)?;
        prune_old_staged_packages(&ctx_dir.join("pkg"), app_version);
        Ok(())
    }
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

pub(super) fn remove_dir_all_long(path: &Path) {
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

pub(super) fn files_have_identical_bytes(src: &Path, dst: &Path) -> bool {
    let Ok(src_meta) = fs::metadata(src) else {
        return false;
    };
    let Ok(dst_meta) = fs::metadata(dst) else {
        return false;
    };
    if !src_meta.is_file() || !dst_meta.is_file() || src_meta.len() != dst_meta.len() {
        return false;
    }
    let Ok(mut src_file) = fs::File::open(src) else {
        return false;
    };
    let Ok(mut dst_file) = fs::File::open(dst) else {
        return false;
    };
    let mut src_buf = [0u8; 16 * 1024];
    let mut dst_buf = [0u8; 16 * 1024];
    loop {
        let Ok(n_src) = src_file.read(&mut src_buf) else {
            return false;
        };
        if n_src == 0 {
            return dst_file.read(&mut dst_buf).ok() == Some(0);
        }
        if dst_file.read_exact(&mut dst_buf[..n_src]).is_err() {
            return false;
        }
        if src_buf[..n_src] != dst_buf[..n_src] {
            return false;
        }
    }
}

fn copy_dir_recursive_with_guard(src: &Path, dst: &Path, dst_root: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("Failed to create {}: {}", dst.display(), e))?;
    let entries =
        fs::read_dir(src).map_err(|e| format!("Failed to read {}: {}", src.display(), e))?;
    for entry in entries.flatten() {
        let src_path = entry.path();
        if is_same_or_descendant_path(&src_path, dst_root) {
            continue;
        }
        if let Some(name) = entry.file_name().to_str() {
            // Skip runtime siblings when migrating from an overlapping legacy directory
            if (name.eq_ignore_ascii_case("pkg")
                || name.eq_ignore_ascii_case("icons")
                || name.eq_ignore_ascii_case("menu.json"))
                && is_same_or_descendant_path(src, dst_root)
            {
                continue;
            }
        }
        let dst_path = dst.join(entry.file_name());
        if src_path.is_dir() {
            copy_dir_recursive_with_guard(&src_path, &dst_path, dst_root)?;
        } else {
            // Skip identical files so Explorer's in-process read lock on the DLL does not block re-syncs.
            if files_have_identical_bytes(&src_path, &dst_path) {
                continue;
            }
            if let Err(e) = fs::copy(&src_path, &dst_path) {
                if e.raw_os_error() == Some(32)
                    && dst_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.eq_ignore_ascii_case(SHELL_EXT_DLL_NAME))
                {
                    return Err(format!(
                        "Failed to update {}: Windows Explorer currently has this shell extension DLL loaded in memory (os error 32). Restart Windows Explorer (Task Manager -> Windows Explorer -> Restart) to release it, then try again.",
                        dst_path.display()
                    ));
                }
                return Err(format!(
                    "Failed to copy {} to {}: {}",
                    src_path.display(),
                    dst_path.display(),
                    e
                ));
            }
        }
    }
    Ok(())
}

pub(super) fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    copy_dir_recursive_with_guard(src, dst, dst)
}

pub fn prune_old_staged_packages(pkg_root: &Path, keep_version: &str) {
    let Ok(entries) = fs::read_dir(pkg_root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir()
            && let Some(name) = path.file_name().and_then(|n| n.to_str())
            && name != keep_version
        {
            remove_dir_all_long(&path);
        }
    }
}
