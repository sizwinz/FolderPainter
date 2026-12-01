use std::fs;
use std::io::{Error, ErrorKind, Result, Write};
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

#[cfg(windows)]
use windows::Win32::Globalization::{CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};
#[cfg(windows)]
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_SYSTEM,
    FILE_FLAGS_AND_ATTRIBUTES, GetFileAttributesW, INVALID_FILE_ATTRIBUTES, REPLACE_FILE_FLAGS,
    ReplaceFileW, SetFileAttributesW,
};
#[cfg(windows)]
use windows::Win32::UI::Shell::{FCS_FORCEWRITE, FCSM_ICONFILE, SHFOLDERCUSTOMSETTINGS, SHGetSetFolderCustomSettings};
#[cfg(windows)]
use windows::core::{HSTRING, PCWSTR, PWSTR};

static INI_WRITE: Mutex<()> = Mutex::new(());

pub fn read_icon_resource(folder: &Path) -> Result<Option<String>> {
    read_icon_location(folder).map(|location| location.map(|icon| icon.path))
}

pub struct IconLocation {
    pub path: String,
    pub index: i32,
}

pub fn read_icon_location(folder: &Path) -> Result<Option<IconLocation>> {
    let ini = folder.join("desktop.ini");
    let Some(content) = retry_sharing(|| read_ini(&ini))? else {
        return Ok(None);
    };

    let mut in_shell = false;
    let mut legacy = None;
    let mut legacy_index = None;
    for line in content.lines() {
        if let Some(section) = section_name(line) {
            in_shell = is_shell_section(section);
        } else if in_shell {
            if let Some((key, value)) = setting(line) {
                if key.eq_ignore_ascii_case("IconResource") {
                    // The final comma separates the index. Earlier commas can be part of the filename.
                    let (path, index) = value.rsplit_once(',')
                        .and_then(|(path, index)| index.trim().parse().ok().map(|index| (path, index)))
                        .unwrap_or((value, 0));
                    return Ok(Some(IconLocation { path: path.trim().trim_matches('"').to_owned(), index }));
                }
                if key.eq_ignore_ascii_case("IconFile") && legacy.is_none() {
                    legacy = Some(value.trim_matches('"').to_owned());
                }
                if key.eq_ignore_ascii_case("IconIndex") && legacy_index.is_none() {
                    legacy_index = value.parse().ok();
                }
            }
        }
    }
    Ok(legacy.map(|path| IconLocation { path, index: legacy_index.unwrap_or_default() }))
}

pub fn reapply_icon_resource(folder: &Path, icon: &IconLocation) -> Result<()> {
    let _guard = INI_WRITE.lock().map_err(|_| Error::other("desktop.ini write lock poisoned"))?;
    let ini = folder.join("desktop.ini");
    retry_sharing(|| {
        mark_hidden_system(&ini)?;
        commit_shell_icon(folder, &ini, &icon.path, icon.index)
    })
}

pub fn write_icon_resource(folder: &Path, icon_path: &str) -> Result<()> {
    edit_icon_resource(folder, Some(icon_path)).map(|_| ())
}

pub fn remove_icon_resource(folder: &Path) -> Result<bool> {
    edit_icon_resource(folder, None)
}

fn edit_icon_resource(folder: &Path, icon: Option<&str>) -> Result<bool> {
    let _guard = INI_WRITE.lock().map_err(|_| Error::other("desktop.ini write lock poisoned"))?;
    let path = folder.join("desktop.ini");
    retry_sharing(|| {
        let original = read_ini(&path)?;
        let content = original.as_deref().unwrap_or_default();
        let mut lines = Vec::new();
        let mut in_shell = false;
        let mut first_shell_end = None;
        let mut saw_shell = false;
        let mut removed_icon = false;

        for line in content.lines() {
            if let Some(section) = section_name(line) {
                if in_shell && first_shell_end.is_none() {
                    first_shell_end = Some(lines.len());
                }
                in_shell = is_shell_section(section);
                saw_shell |= in_shell;
            } else if in_shell && setting(line).is_some_and(|(key, _)| is_icon_key(key)) {
                removed_icon = true;
                continue;
            }
            lines.push(line.to_owned());
        }

        if let Some(icon_path) = icon {
            let entry = format!("IconResource={icon_path},0");
            if saw_shell {
                lines.insert(first_shell_end.unwrap_or(lines.len()), entry);
            } else {
                if lines.last().is_some_and(|line| !line.trim().is_empty()) {
                    lines.push(String::new());
                }
                lines.push("[.ShellClassInfo]".into());
                lines.push(entry);
            }
        } else if !removed_icon {
            return Ok(false);
        } else if lines.iter().all(|line| {
            line.trim().is_empty() || section_name(line).is_some_and(is_shell_section)
        }) {
            #[cfg(windows)]
            with_replaceable_attributes(&path, || fs::remove_file(&path))?;
            #[cfg(not(windows))]
            fs::remove_file(&path)?;
            return Ok(true);
        }

        let updated = lines.join("\r\n") + "\r\n";
        if updated != content {
            save_ini(&path, &updated, original.is_some())?;
        } else {
            mark_hidden_system(&path)?;
        }
        if let Some(icon_path) = icon {
            // The configuration is already saved. Keep it usable as a fallback if the
            // Shell API is unavailable, and make sure undo can record this write.
            let _ = commit_shell_icon(folder, &path, icon_path, 0);
        }
        Ok(true)
    })
}

#[cfg(windows)]
fn commit_shell_icon(folder: &Path, ini: &Path, icon_path: &str, index: i32) -> Result<()> {
    let folder = HSTRING::from(folder.as_os_str());
    let mut icon_file: Vec<u16> = icon_path.encode_utf16().chain([0]).collect();
    let mut settings = SHFOLDERCUSTOMSETTINGS {
        dwSize: std::mem::size_of::<SHFOLDERCUSTOMSETTINGS>() as u32,
        dwMask: FCSM_ICONFILE,
        pszIconFile: PWSTR(icon_file.as_mut_ptr()),
        iIconIndex: index,
        ..Default::default()
    };
    // Explorer can keep the content thumbnail after a raw desktop.ini edit.
    // Submitting the icon through the Shell applies the same setting as folder Properties.
    with_replaceable_attributes(ini, || {
        unsafe { SHGetSetFolderCustomSettings(&mut settings, &folder, FCS_FORCEWRITE) }
            .map_err(win32_io_error)
    })
}

#[cfg(not(windows))]
fn commit_shell_icon(_: &Path, _: &Path, _: &str, _: i32) -> Result<()> { Ok(()) }

fn section_name(line: &str) -> Option<&str> {
    line.trim().strip_prefix('[')?.strip_suffix(']').map(str::trim)
}

fn is_shell_section(section: &str) -> bool {
    section.eq_ignore_ascii_case(".ShellClassInfo")
}

fn setting(line: &str) -> Option<(&str, &str)> {
    let (key, value) = line.split_once('=')?;
    Some((key.trim(), value.trim()))
}

fn is_icon_key(key: &str) -> bool {
    ["IconResource", "IconFile", "IconIndex"].iter().any(|name| key.eq_ignore_ascii_case(name))
}

fn read_ini(path: &Path) -> Result<Option<String>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let utf16_le = bytes.starts_with(&[0xff, 0xfe]);
    if utf16_le || bytes.starts_with(&[0xfe, 0xff]) {
        if bytes.len() % 2 != 0 {
            return Err(Error::new(ErrorKind::InvalidData, "Incomplete UTF-16 desktop.ini"));
        }
        let words = bytes[2..].chunks_exact(2).map(|pair| {
            if utf16_le { u16::from_le_bytes([pair[0], pair[1]]) }
            else { u16::from_be_bytes([pair[0], pair[1]]) }
        }).collect::<Vec<_>>();
        return String::from_utf16(&words).map(Some).map_err(|error| Error::new(ErrorKind::InvalidData, error));
    }
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes);
    match std::str::from_utf8(bytes) {
        Ok(content) => Ok(Some(content.to_owned())),
        #[cfg(windows)]
        Err(_) => decode_windows_ansi(bytes).map(Some),
        #[cfg(not(windows))]
        Err(error) => Err(Error::new(ErrorKind::InvalidData, error)),
    }
}

#[cfg(windows)]
fn decode_windows_ansi(bytes: &[u8]) -> Result<String> {
    let flags = MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0);
    let length = unsafe { MultiByteToWideChar(CP_ACP, flags, bytes, None) };
    if length == 0 {
        return Err(Error::last_os_error());
    }
    let mut words = vec![0u16; length as usize];
    if unsafe { MultiByteToWideChar(CP_ACP, flags, bytes, Some(&mut words)) } == 0 {
        return Err(Error::last_os_error());
    }
    String::from_utf16(&words).map_err(|error| Error::new(ErrorKind::InvalidData, error))
}

fn encode_ini(content: &str) -> Vec<u8> {
    [0xff, 0xfe].into_iter().chain(content.encode_utf16().flat_map(u16::to_le_bytes)).collect()
}

fn save_ini(path: &Path, content: &str, exists: bool) -> Result<()> {
    let parent = path.parent().ok_or_else(|| Error::new(ErrorKind::InvalidInput, "Missing folder path"))?;
    let mut temporary = tempfile::Builder::new().prefix(".folderpainter-").suffix(".tmp").tempfile_in(parent)?;
    temporary.write_all(&encode_ini(content))?;
    temporary.as_file().sync_all()?;

    if exists {
        let temporary = temporary.into_temp_path();
        #[cfg(windows)]
        {
            let destination = HSTRING::from(path.as_os_str());
            let source = HSTRING::from(temporary.as_os_str());
            with_replaceable_attributes(path, || unsafe {
                ReplaceFileW(&destination, &source, PCWSTR::null(), REPLACE_FILE_FLAGS(0), None, None)
            }.map_err(win32_io_error))?;
        }
        #[cfg(not(windows))]
        temporary.persist(path).map_err(|error| error.error)?;
    } else {
        temporary.persist_noclobber(path).map_err(|error| error.error)?;
    }
    mark_hidden_system(path)
}

fn retry_sharing<T>(mut operation: impl FnMut() -> Result<T>) -> Result<T> {
    for delay in [30, 70, 140, 280, 450] {
        match operation() {
            Err(error) if cfg!(windows) && matches!(error.raw_os_error(), Some(5 | 32 | 33)) => {
                std::thread::sleep(Duration::from_millis(delay));
            }
            result => return result,
        }
    }
    operation()
}

#[cfg(windows)]
fn win32_io_error(error: windows::core::Error) -> Error {
    let code = error.code().0 as u32;
    if code >> 16 == 0x8007 {
        Error::from_raw_os_error((code & 0xffff) as i32)
    } else {
        Error::other(error)
    }
}

#[cfg(windows)]
fn get_attributes(path: &Path) -> Result<u32> {
    let wide = HSTRING::from(path.as_os_str());
    let attrs = unsafe { GetFileAttributesW(&wide) };
    if attrs == INVALID_FILE_ATTRIBUTES { Err(Error::last_os_error()) } else { Ok(attrs) }
}

#[cfg(windows)]
fn set_attributes(path: &Path, attrs: u32) -> Result<()> {
    let wide = HSTRING::from(path.as_os_str());
    let flags = if attrs == 0 { FILE_ATTRIBUTE_NORMAL } else { FILE_FLAGS_AND_ATTRIBUTES(attrs) };
    unsafe { SetFileAttributesW(&wide, flags) }.map_err(win32_io_error)
}

#[cfg(windows)]
fn with_replaceable_attributes(path: &Path, operation: impl FnOnce() -> Result<()>) -> Result<()> {
    let original = get_attributes(path)?;
    let writable = original & !FILE_ATTRIBUTE_READONLY.0;
    if writable != original {
        set_attributes(path, writable)?;
    }
    let result = operation();
    if result.is_err() && writable != original {
        // Restore the original file's attributes if the replacement or deletion failed.
        let _ = set_attributes(path, original);
    } else if result.is_ok() && writable != original && path.exists() {
        set_attributes(path, get_attributes(path)? | FILE_ATTRIBUTE_READONLY.0)?;
    }
    result
}

fn mark_hidden_system(path: &Path) -> Result<()> {
    #[cfg(windows)]
    {
        let current = get_attributes(path)?;
        let hidden = (current & !FILE_ATTRIBUTE_NORMAL.0) | FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0;
        if current != hidden {
            set_attributes(path, hidden)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_icon_repeatedly_in_existing_unicode_ini() {
        let folder = tempfile::tempdir().unwrap();
        let ini = folder.path().join("desktop.ini");
        let original = "[.ShellClassInfo]\r\nLocalizedResourceName=文件夹\r\niconfile=old.ico\r\nIconIndex=4\r\nICONRESOURCE=duplicate.ico,0\r\n[ViewState]\r\nMode=Details\r\n";
        fs::write(&ini, encode_ini(original)).unwrap();
        mark_hidden_system(&ini).unwrap();
        #[cfg(windows)]
        set_attributes(&ini, get_attributes(&ini).unwrap() | FILE_ATTRIBUTE_READONLY.0).unwrap();

        for icon in [r"C:\图标\第一.ico", r"C:\图标\第二,版.ico", r"C:\图标\第三.ico"] {
            write_icon_resource(folder.path(), icon).unwrap();
            assert_eq!(read_icon_resource(folder.path()).unwrap().as_deref(), Some(icon));
            assert!(fs::read(&ini).unwrap().starts_with(&[0xff, 0xfe]));
            let content = read_ini(&ini).unwrap().unwrap();
            assert_eq!(content.matches("IconResource=").count(), 1);
            assert!(content.contains("LocalizedResourceName=文件夹"));
            assert!(content.contains("Mode=Details"));
        }

        assert!(remove_icon_resource(folder.path()).unwrap());
        let content = read_ini(&ini).unwrap().unwrap();
        assert!(content.contains("LocalizedResourceName=文件夹"));
        assert!(!content.to_lowercase().contains("iconresource"));
        #[cfg(windows)]
        set_attributes(&ini, FILE_ATTRIBUTE_NORMAL.0).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn retries_a_temporary_sharing_violation_without_losing_settings() {
        use std::os::windows::fs::OpenOptionsExt;
        let folder = tempfile::tempdir().unwrap();
        let ini = folder.path().join("desktop.ini");
        fs::write(&ini, "[ViewState]\r\nMode=Details\r\n").unwrap();
        let blocker = fs::OpenOptions::new().read(true).share_mode(3).open(&ini).unwrap();
        let unlock = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(160));
            drop(blocker);
        });
        let result = write_icon_resource(folder.path(), r"C:\Icons\new.ico");
        unlock.join().unwrap();
        result.unwrap();
        assert!(read_ini(&ini).unwrap().unwrap().contains("Mode=Details"));
        assert_eq!(read_icon_resource(folder.path()).unwrap().as_deref(), Some(r"C:\Icons\new.ico"));
    }
}
