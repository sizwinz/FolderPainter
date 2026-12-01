#[cfg(windows)]
mod windows_menu {
    use std::io::{self, ErrorKind};
    use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
    use winreg::{
        RegKey,
        enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE},
    };

    const VERB: &str = r"Software\Classes\Directory\shell\FolderPainter.EditIcon";
    const DISABLED: &str = "LegacyDisable";

    fn exists<T>(result: io::Result<T>) -> io::Result<bool> {
        match result {
            Ok(_) => Ok(true),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error),
        }
    }

    pub fn visible() -> io::Result<Option<bool>> {
        let current = RegKey::predef(HKEY_CURRENT_USER);
        let machine = RegKey::predef(HKEY_LOCAL_MACHINE);
        let command = format!(r"{VERB}\command");
        if !exists(current.open_subkey(&command))? && !exists(machine.open_subkey(&command))? {
            return Ok(None);
        }
        let disabled = match current.open_subkey(VERB) {
            Ok(key) => exists(key.get_raw_value(DISABLED))?,
            Err(error) if error.kind() == ErrorKind::NotFound => false,
            Err(error) => return Err(error),
        };
        Ok(Some(!disabled))
    }

    pub fn set_visible(show: bool) -> io::Result<Option<bool>> {
        if visible()? == Some(!show) {
            let current = RegKey::predef(HKEY_CURRENT_USER);
            if show {
                let key = current.open_subkey_with_flags(VERB, KEY_READ | KEY_SET_VALUE)?;
                key.delete_value(DISABLED)?;
                let meta = key.query_info()?;
                drop(key);
                // MSI's machine-wide verb may have a per-user key only for the toggle.
                if meta.values == 0 && meta.sub_keys == 0 {
                    current.delete_subkey(VERB)?;
                }
            } else {
                let (key, _) = current.create_subkey(VERB)?;
                key.set_value(DISABLED, &"")?;
            }
            unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
        }
        visible()
    }
}

#[tauri::command]
pub async fn get_folder_menu_visibility() -> Result<Option<bool>, String> {
    #[cfg(windows)]
    return super::run_blocking(|| windows_menu::visible().map_err(|error| error.to_string())).await;
    #[cfg(not(windows))]
    Ok(None)
}

#[tauri::command]
pub async fn set_folder_menu_visibility(visible: bool) -> Result<Option<bool>, String> {
    #[cfg(windows)]
    return super::run_blocking(move || {
        windows_menu::set_visible(visible).map_err(|error| error.to_string())
    })
    .await;
    #[cfg(not(windows))]
    {
        let _ = visible;
        Ok(None)
    }
}
