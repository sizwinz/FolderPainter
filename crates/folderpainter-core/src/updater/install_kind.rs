//! Identifies whether the running binary is Portable, NSIS, MSI (with its
//! Windows Installer language), or Unknown so the updater never downloads an
//! installer from the wrong package family.
use std::path::Path;

pub const MSI_UPGRADE_CODE: &str = "{DFB90A72-8879-5CF7-9972-9B28E88C46CA}";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MsiLanguage {
    EnUs,
    ZhCn,
}

impl MsiLanguage {
    pub fn locale(self) -> &'static str {
        match self {
            Self::EnUs => "en-US",
            Self::ZhCn => "zh-CN",
        }
    }

    pub fn from_windows_id(id: &str) -> Option<Self> {
        match id.trim() {
            "1033" => Some(Self::EnUs),
            "2052" => Some(Self::ZhCn),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallChannel {
    Portable,
    Nsis,
    Msi { language: MsiLanguage },
    Unknown,
}

fn normalize_dir(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('/', "\\");
    raw.trim_end_matches('\\').to_lowercase()
}

pub fn classify_install_channel(
    portable: bool,
    exe_dir_has_nsis_uninstaller: bool,
    exe_dir: Option<&Path>,
    msi_install_location: Option<&Path>,
    msi_language: Option<&str>,
) -> InstallChannel {
    if portable {
        return InstallChannel::Portable;
    }
    if exe_dir_has_nsis_uninstaller {
        return InstallChannel::Nsis;
    }
    if let Some(language) = msi_language.and_then(MsiLanguage::from_windows_id) {
        let msi_dir = msi_install_location.filter(|p| !p.as_os_str().is_empty());
        if let (Some(exe), Some(msi)) = (exe_dir, msi_dir)
            && normalize_dir(exe) != normalize_dir(msi)
        {
            return InstallChannel::Unknown;
        }
        return InstallChannel::Msi { language };
    }
    InstallChannel::Unknown
}

#[cfg(all(windows, target_arch = "x86_64"))]
fn query_installed_msi() -> (Option<std::path::PathBuf>, Option<String>) {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::System::ApplicationInstallationAndServicing::{
        INSTALLSTATE_DEFAULT, MsiEnumRelatedProductsW, MsiGetProductInfoW, MsiQueryProductStateW,
    };
    use windows::core::{PCWSTR, PWSTR, w};

    let mut code: Vec<u16> = OsStr::new(MSI_UPGRADE_CODE).encode_wide().collect();
    code.push(0);
    let mut product = [0u16; 39];
    // SAFETY: documented 39-WCHAR buffer and NUL-terminated UpgradeCode.
    if unsafe {
        MsiEnumRelatedProductsW(PCWSTR(code.as_ptr()), None, 0, PWSTR(product.as_mut_ptr()))
    } != 0
    {
        return (None, None);
    }
    let mut more = [0u16; 39];
    // Ambiguous multiple MSI registrations fail closed to Unknown.
    if unsafe { MsiEnumRelatedProductsW(PCWSTR(code.as_ptr()), None, 1, PWSTR(more.as_mut_ptr())) }
        != 259
    {
        return (None, None);
    }
    let id = PCWSTR(product.as_ptr());
    if unsafe { MsiQueryProductStateW(id) } != INSTALLSTATE_DEFAULT {
        return (None, None);
    }
    let read_prop = |key: PCWSTR| -> Option<String> {
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        if unsafe { MsiGetProductInfoW(id, key, Some(PWSTR(buf.as_mut_ptr())), Some(&mut len)) }
            == 0
            && (len as usize) < buf.len()
        {
            String::from_utf16(&buf[..len as usize]).ok()
        } else {
            None
        }
    };
    let install_dir = read_prop(w!("InstallLocation"))
        .filter(|s| !s.trim().is_empty())
        .map(std::path::PathBuf::from);
    let language = read_prop(w!("Language"));
    (install_dir, language)
}

#[cfg(not(all(windows, target_arch = "x86_64")))]
fn query_installed_msi() -> (Option<std::path::PathBuf>, Option<String>) {
    (None, None)
}

pub fn detect_install_channel(portable: bool) -> InstallChannel {
    if portable {
        return InstallChannel::Portable;
    }
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let has_nsis_uninstaller = exe_dir
        .as_ref()
        .is_some_and(|dir| dir.join("uninstall.exe").is_file());
    if has_nsis_uninstaller {
        return InstallChannel::Nsis;
    }
    let (msi_dir, msi_lang) = query_installed_msi();
    classify_install_channel(
        false,
        false,
        exe_dir.as_deref(),
        msi_dir.as_deref(),
        msi_lang.as_deref(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_portable_nsis_msi_and_mismatched_dev_binary() {
        let nsis_dir = Path::new(r"C:\Users\Alex\AppData\Local\FolderPainter");
        let msi_dir = Path::new(r"C:\Program Files\FolderPainter\");
        let dev_dir = Path::new(r"D:\src\FolderPainter\target\release");

        assert_eq!(
            classify_install_channel(true, true, Some(msi_dir), Some(msi_dir), Some("1033")),
            InstallChannel::Portable
        );
        assert_eq!(
            classify_install_channel(false, true, Some(nsis_dir), Some(msi_dir), Some("1033")),
            InstallChannel::Nsis
        );
        assert_eq!(
            classify_install_channel(
                false,
                false,
                Some(Path::new(r"c:\program files\folderpainter")),
                Some(msi_dir),
                Some("1033"),
            ),
            InstallChannel::Msi {
                language: MsiLanguage::EnUs
            }
        );
        assert_eq!(
            classify_install_channel(false, false, Some(msi_dir), None, Some("2052")),
            InstallChannel::Msi {
                language: MsiLanguage::ZhCn
            }
        );
        assert_eq!(
            classify_install_channel(false, false, Some(dev_dir), Some(msi_dir), Some("1033")),
            InstallChannel::Unknown
        );
        assert_eq!(
            classify_install_channel(false, false, Some(msi_dir), Some(msi_dir), Some("1031")),
            InstallChannel::Unknown
        );
    }
}
