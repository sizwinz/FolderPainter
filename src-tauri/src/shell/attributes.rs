use crate::shell::desktop_ini::has_shell_class_info_entries;
use std::io::{Error, ErrorKind, Result};
use std::path::Path;

#[cfg(windows)]
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_READONLY,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_SYSTEM, FILE_FLAGS_AND_ATTRIBUTES,
    GetFileAttributesW, INVALID_FILE_ATTRIBUTES, SetFileAttributesW,
};
#[cfg(windows)]
use windows::core::HSTRING;

pub fn retry_sharing<T, F>(mut op: F) -> Result<T>
where
    F: FnMut() -> Result<T>,
{
    let delays_ms = [15u64, 30, 60, 120, 200];
    let mut attempt = 0usize;
    loop {
        match op() {
            Ok(v) => return Ok(v),
            Err(e) => {
                let raw = e.raw_os_error();
                let is_sharing_or_lock = matches!(raw, Some(5) | Some(32) | Some(33));
                if !is_sharing_or_lock || attempt >= delays_ms.len() {
                    return Err(e);
                }
                std::thread::sleep(std::time::Duration::from_millis(delays_ms[attempt]));
                attempt += 1;
            }
        }
    }
}

pub fn get_folder_attributes(folder: &Path) -> Result<u32> {
    if !folder.exists() {
        return Err(Error::new(
            ErrorKind::NotFound,
            format!("Folder does not exist: {}", folder.display()),
        ));
    }

    #[cfg(windows)]
    {
        let wide = HSTRING::from(folder.as_os_str());
        unsafe {
            let attrs = GetFileAttributesW(&wide);
            if attrs == INVALID_FILE_ATTRIBUTES {
                return Err(Error::last_os_error());
            }
            Ok(attrs)
        }
    }

    #[cfg(not(windows))]
    {
        Ok(0)
    }
}

pub fn restore_folder_attributes(folder: &Path, attrs: u32) -> Result<()> {
    if !folder.exists() {
        return Err(Error::new(
            ErrorKind::NotFound,
            format!("Folder does not exist: {}", folder.display()),
        ));
    }

    #[cfg(windows)]
    {
        let wide = HSTRING::from(folder.as_os_str());
        retry_sharing(|| unsafe {
            let target = if attrs == 0 {
                FILE_ATTRIBUTE_NORMAL
            } else {
                FILE_FLAGS_AND_ATTRIBUTES(attrs)
            };
            SetFileAttributesW(&wide, target)
                .map_err(|e| Error::new(ErrorKind::PermissionDenied, e.to_string()))
        })?;
    }

    Ok(())
}

pub fn get_file_attributes_opt(path: &Path) -> Option<u32> {
    #[cfg(windows)]
    {
        let wide = HSTRING::from(path.as_os_str());
        unsafe {
            let attrs = GetFileAttributesW(&wide);
            if attrs == INVALID_FILE_ATTRIBUTES {
                None
            } else {
                Some(attrs)
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        None
    }
}

pub fn is_reparse_point_or_symlink(path: &Path) -> bool {
    if let Ok(meta) = std::fs::symlink_metadata(path)
        && meta.file_type().is_symlink()
    {
        return true;
    }

    #[cfg(windows)]
    {
        let wide = HSTRING::from(path.as_os_str());
        unsafe {
            let attrs = GetFileAttributesW(&wide);
            if attrs != INVALID_FILE_ATTRIBUTES && (attrs & FILE_ATTRIBUTE_REPARSE_POINT.0) != 0 {
                return true;
            }
        }
    }

    false
}

pub fn set_folder_system(folder: &Path) -> Result<()> {
    let attrs = get_folder_attributes(folder)?;

    #[cfg(windows)]
    {
        let wide = HSTRING::from(folder.as_os_str());
        let new_attrs =
            FILE_FLAGS_AND_ATTRIBUTES(attrs | FILE_ATTRIBUTE_SYSTEM.0 | FILE_ATTRIBUTE_READONLY.0);
        retry_sharing(|| unsafe {
            SetFileAttributesW(&wide, new_attrs)
                .map_err(|e| Error::new(ErrorKind::PermissionDenied, e.to_string()))
        })?;
    }

    Ok(())
}

pub fn clear_folder_system(folder: &Path) -> Result<()> {
    let attrs = get_folder_attributes(folder)?;

    if has_shell_class_info_entries(folder).unwrap_or(false) {
        return Ok(());
    }

    #[cfg(windows)]
    {
        let wide = HSTRING::from(folder.as_os_str());
        let cleared = attrs & !(FILE_ATTRIBUTE_SYSTEM.0 | FILE_ATTRIBUTE_READONLY.0);
        let new_attrs = if cleared == 0 {
            FILE_ATTRIBUTE_NORMAL
        } else {
            FILE_FLAGS_AND_ATTRIBUTES(cleared)
        };
        retry_sharing(|| unsafe {
            SetFileAttributesW(&wide, new_attrs)
                .map_err(|e| Error::new(ErrorKind::PermissionDenied, e.to_string()))
        })?;
    }

    Ok(())
}

pub fn set_file_hidden_system(path: &Path) -> Result<()> {
    let attrs = get_file_attributes_opt(path).unwrap_or(0);
    #[cfg(windows)]
    {
        let wide = HSTRING::from(path.as_os_str());
        let new_attrs =
            FILE_FLAGS_AND_ATTRIBUTES(attrs | FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0);
        retry_sharing(|| unsafe {
            SetFileAttributesW(&wide, new_attrs)
                .map_err(|e| Error::new(ErrorKind::PermissionDenied, e.to_string()))
        })?;
    }
    #[cfg(not(windows))]
    {
        let _ = attrs;
    }
    Ok(())
}

pub fn clear_file_readonly_hidden_system(path: &Path) -> Result<()> {
    let Some(attrs) = get_file_attributes_opt(path) else {
        return Ok(());
    };
    #[cfg(windows)]
    {
        let wide = HSTRING::from(path.as_os_str());
        let cleared = attrs
            & !(FILE_ATTRIBUTE_READONLY.0 | FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0);
        let new_attrs = if cleared == 0 {
            FILE_ATTRIBUTE_NORMAL
        } else {
            FILE_FLAGS_AND_ATTRIBUTES(cleared)
        };
        retry_sharing(|| unsafe {
            SetFileAttributesW(&wide, new_attrs)
                .map_err(|e| Error::new(ErrorKind::PermissionDenied, e.to_string()))
        })?;
    }
    #[cfg(not(windows))]
    {
        let _ = attrs;
    }
    Ok(())
}
