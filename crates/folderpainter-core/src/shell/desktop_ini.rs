use crate::shell::attributes::{get_folder_attributes, restore_folder_attributes, retry_sharing};
use std::fs;
use std::io::{Error, ErrorKind, Result, Write};
use std::path::{Path, PathBuf};

#[cfg(windows)]
use windows::Win32::Globalization::{CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};
#[cfg(windows)]
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_ARCHIVE, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_NORMAL,
    FILE_ATTRIBUTE_NOT_CONTENT_INDEXED, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_READONLY,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_SYSTEM, FILE_ATTRIBUTE_TEMPORARY,
    FILE_FLAGS_AND_ATTRIBUTES, MOVE_FILE_FLAGS, MOVEFILE_REPLACE_EXISTING, MoveFileExW,
    REPLACE_FILE_FLAGS, ReplaceFileW, SetFileAttributesW,
};
#[cfg(windows)]
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
#[cfg(windows)]
use windows::core::HSTRING;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconSpec {
    pub path: String,
    pub index: Option<i32>,
    pub raw_value: String,
}

#[derive(Debug, Clone)]
pub struct FolderSnapshot {
    pub desktop_ini_existed: bool,
    pub desktop_ini_raw: Option<Vec<u8>>,
    pub desktop_ini_attrs: Option<u32>,
    pub icon_resource: Option<String>,
    pub icon_index: Option<i32>,
    pub folder_attrs: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct RemoveOutcome {
    pub modified: bool,
    pub has_remaining_shell_class_info: bool,
}

pub fn decode_ini_bytes(bytes: &[u8]) -> Result<String> {
    if bytes.is_empty() {
        return Ok(String::new());
    }

    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        if rest.len() % 2 != 0 {
            return Err(Error::new(
                ErrorKind::InvalidData,
                "Invalid UTF-16LE desktop.ini byte length",
            ));
        }
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16(&units)
            .map_err(|e| Error::new(ErrorKind::InvalidData, format!("Invalid UTF-16LE: {e}")));
    }

    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        if rest.len() % 2 != 0 {
            return Err(Error::new(
                ErrorKind::InvalidData,
                "Invalid UTF-16BE desktop.ini byte length",
            ));
        }
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16(&units)
            .map_err(|e| Error::new(ErrorKind::InvalidData, format!("Invalid UTF-16BE: {e}")));
    }

    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return std::str::from_utf8(rest)
            .map(|s| s.to_string())
            .map_err(|e| Error::new(ErrorKind::InvalidData, format!("Invalid UTF-8 BOM: {e}")));
    }

    // Heuristic for BOM-less UTF-16LE Windows INI files
    if bytes.len() >= 4 && bytes.len().is_multiple_of(2) {
        let zero_odd = bytes.iter().skip(1).step_by(2).filter(|&&b| b == 0).count();
        if zero_odd * 2 >= bytes.len() / 2 && bytes.first() != Some(&0) {
            let units: Vec<u16> = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            if let Ok(decoded) = String::from_utf16(&units) {
                return Ok(decoded);
            }
        }
    }

    if let Ok(s) = std::str::from_utf8(bytes) {
        return Ok(s.to_string());
    }

    #[cfg(windows)]
    {
        unsafe {
            let len = MultiByteToWideChar(CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, None);
            if len > 0 {
                let mut wide = vec![0u16; len as usize];
                let written = MultiByteToWideChar(
                    CP_ACP,
                    MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0),
                    bytes,
                    Some(&mut wide),
                );
                if written > 0 {
                    wide.truncate(written as usize);
                    return String::from_utf16(&wide).map_err(|e| {
                        Error::new(
                            ErrorKind::InvalidData,
                            format!("Invalid CP_ACP UTF-16 conversion: {e}"),
                        )
                    });
                }
            }
        }
    }

    Ok(String::from_utf8_lossy(bytes).into_owned())
}

pub fn encode_utf16le_bom(text: &str) -> Vec<u8> {
    let mut normalized = String::with_capacity(text.len() + 16);
    for line in text.split('\n') {
        let clean = line.strip_suffix('\r').unwrap_or(line);
        normalized.push_str(clean);
        normalized.push_str("\r\n");
    }
    if normalized.ends_with("\r\n\r\n") && !text.ends_with("\r\n\r\n") && !text.ends_with("\n\n") {
        normalized.truncate(normalized.len() - 2);
    }

    let mut out = Vec::with_capacity(2 + normalized.len() * 2);
    out.extend_from_slice(&[0xFF, 0xFE]);
    for unit in normalized.encode_utf16() {
        out.extend_from_slice(&unit.to_le_bytes());
    }
    out
}

fn strip_outer_quotes(s: &str) -> &str {
    let trimmed = s.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    }
}

pub fn parse_icon_entry(raw_val: &str) -> (String, Option<i32>) {
    let trimmed = raw_val.trim();
    if let Some((left, right)) = trimmed.rsplit_once(',')
        && let Ok(idx) = right.trim().parse::<i32>()
    {
        let path = strip_outer_quotes(left).to_string();
        return (path, Some(idx));
    }
    (strip_outer_quotes(trimmed).to_string(), None)
}

pub fn expand_env_vars(input: &str) -> String {
    #[cfg(windows)]
    {
        let src = HSTRING::from(input);
        unsafe {
            let needed = ExpandEnvironmentStringsW(&src, None);
            if needed > 0 {
                let mut buf = vec![0u16; needed as usize];
                let written = ExpandEnvironmentStringsW(&src, Some(&mut buf));
                if written > 0 {
                    let slice = if written as usize <= buf.len() {
                        &buf[..written as usize]
                    } else {
                        &buf[..]
                    };
                    let trimmed = slice.strip_suffix(&[0]).unwrap_or(slice);
                    return String::from_utf16_lossy(trimmed);
                }
            }
        }
    }
    input.to_string()
}

pub fn resolve_icon_reference(folder: &Path, raw: &str) -> (PathBuf, i32) {
    let (raw_path, idx) = parse_icon_entry(raw);
    let expanded = expand_env_vars(&raw_path);
    let candidate = Path::new(&expanded);
    let resolved = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        folder.join(candidate)
    };
    (resolved, idx.unwrap_or(0))
}

fn split_ini_kv(line: &str) -> Option<(&str, &str)> {
    let trimmed = line.trim();
    if trimmed.is_empty()
        || trimmed.starts_with(';')
        || trimmed.starts_with('#')
        || (trimmed.starts_with('[') && trimmed.ends_with(']'))
    {
        return None;
    }
    let (k, v) = trimmed.split_once('=')?;
    Some((k.trim(), v.trim()))
}

pub fn read_icon_spec(folder: &Path) -> Result<Option<IconSpec>> {
    let ini_path = folder.join("desktop.ini");
    if !ini_path.exists() {
        return Ok(None);
    }

    let bytes = retry_sharing(|| fs::read(&ini_path))?;
    icon_spec_from_ini_bytes(&bytes)
}

fn icon_spec_from_ini_bytes(bytes: &[u8]) -> Result<Option<IconSpec>> {
    let content = decode_ini_bytes(bytes)?;

    let mut in_shell_class_info = false;
    let mut icon_resource: Option<IconSpec> = None;
    let mut icon_file: Option<(String, String)> = None;
    let mut icon_index: Option<i32> = None;

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_shell_class_info = trimmed.eq_ignore_ascii_case("[.ShellClassInfo]");
            continue;
        }
        if !in_shell_class_info {
            continue;
        }
        let Some((key, val)) = split_ini_kv(line) else {
            continue;
        };

        if key.eq_ignore_ascii_case("IconResource") && !val.is_empty() && icon_resource.is_none() {
            let (path, index) = parse_icon_entry(val);
            icon_resource = Some(IconSpec {
                path,
                index,
                raw_value: val.to_string(),
            });
        } else if key.eq_ignore_ascii_case("IconFile") && !val.is_empty() && icon_file.is_none() {
            icon_file = Some((strip_outer_quotes(val).to_string(), val.to_string()));
        } else if key.eq_ignore_ascii_case("IconIndex")
            && icon_index.is_none()
            && let Ok(parsed) = val.parse::<i32>()
        {
            icon_index = Some(parsed);
        }
    }

    if let Some(spec) = icon_resource {
        return Ok(Some(spec));
    }

    if let Some((path, raw_file)) = icon_file {
        let raw_value = match icon_index {
            Some(idx) => format!("{raw_file},{idx}"),
            None => raw_file,
        };
        return Ok(Some(IconSpec {
            path,
            index: Some(icon_index.unwrap_or(0)),
            raw_value,
        }));
    }

    Ok(None)
}

pub fn read_icon_resource(folder: &Path) -> Result<Option<String>> {
    match read_icon_spec(folder)? {
        None => Ok(None),
        Some(spec) => match spec.index {
            Some(idx) if idx != 0 => Ok(Some(format!("{},{}", spec.path, idx))),
            _ => Ok(Some(spec.path)),
        },
    }
}

pub fn has_shell_class_info_entries(folder: &Path) -> Result<bool> {
    let ini_path = folder.join("desktop.ini");
    if !ini_path.exists() {
        return Ok(false);
    }
    let bytes = retry_sharing(|| fs::read(&ini_path))?;
    let content = decode_ini_bytes(&bytes)?;
    let mut in_shell = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_shell = trimmed.eq_ignore_ascii_case("[.ShellClassInfo]");
            continue;
        }
        if in_shell && split_ini_kv(line).is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn capture_folder_snapshot(folder: &Path) -> Result<FolderSnapshot> {
    let folder_attrs = get_folder_attributes(folder)?;
    let ini_path = folder.join("desktop.ini");
    // This is evidence for tracked writes, not the best-effort icon lookup
    // used by the UI. Only a verified missing entry has no saved bytes.
    let (desktop_ini_raw, desktop_ini_attrs) = match fs::symlink_metadata(&ini_path) {
        Ok(metadata) => {
            #[cfg(windows)]
            let (reparse, attrs) = {
                use std::os::windows::fs::MetadataExt;
                let attrs = metadata.file_attributes();
                (attrs & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0, Some(attrs))
            };
            #[cfg(not(windows))]
            let (reparse, attrs) = (false, None);

            if !metadata.is_file() || reparse {
                return Err(Error::new(
                    ErrorKind::InvalidData,
                    format!(
                        "Refusing to snapshot linked or nonregular desktop.ini: {}",
                        ini_path.display()
                    ),
                ));
            }
            // If a file we already observed is unreadable or disappears
            // here, fail rather than recording an absent original.
            (Some(retry_sharing(|| fs::read(&ini_path))?), attrs)
        }
        Err(err) if err.kind() == ErrorKind::NotFound => (None, None),
        Err(err) => return Err(err),
    };
    let spec = match desktop_ini_raw.as_deref() {
        Some(bytes) => icon_spec_from_ini_bytes(bytes)?,
        None => None,
    };
    let (icon_resource, icon_index) = match spec {
        Some(s) => {
            let display = match s.index {
                Some(idx) if idx != 0 => format!("{},{}", s.path, idx),
                _ => s.path,
            };
            (Some(display), s.index)
        }
        None => (None, None),
    };

    Ok(FolderSnapshot {
        desktop_ini_existed: desktop_ini_raw.is_some(),
        desktop_ini_raw,
        desktop_ini_attrs,
        icon_resource,
        icon_index,
        folder_attrs,
    })
}

pub fn restore_folder_snapshot(folder: &Path, snapshot: &FolderSnapshot) -> Result<()> {
    if !folder.exists() {
        return Err(Error::new(
            ErrorKind::NotFound,
            format!("Folder does not exist: {}", folder.display()),
        ));
    }

    let ini_path = folder.join("desktop.ini");
    if snapshot.desktop_ini_existed {
        if let Some(raw_bytes) = &snapshot.desktop_ini_raw {
            atomic_write_ini_bytes(folder, &ini_path, raw_bytes)?;
            #[cfg(windows)]
            if let Some(attrs) = snapshot.desktop_ini_attrs {
                set_ini_attributes(&ini_path, attrs)?;
            }
        } else if let Some(icon_res) = &snapshot.icon_resource {
            write_icon_resource_with_index(folder, icon_res, snapshot.icon_index)?;
        } else {
            let _ = remove_icon_resource(folder)?;
        }
    } else {
        remove_desktop_ini_file(&ini_path)?;
    }

    restore_folder_attributes(folder, snapshot.folder_attrs)?;
    Ok(())
}

#[cfg(windows)]
fn win32_io_error(error: windows::core::Error) -> Error {
    // windows-rs 0.60 returns an HRESULT. Recover the Win32 error rather
    // than losing it in a string, so retry_sharing recognizes 5/32/33.
    let code = error.code().0 as u32;
    if (code & 0xffff_0000) == 0x8007_0000 {
        Error::from_raw_os_error((code & 0xffff) as i32)
    } else {
        Error::other(error.to_string())
    }
}

#[cfg(windows)]
fn read_ini_attributes(path: &Path) -> Result<Option<u32>> {
    use std::os::windows::fs::MetadataExt;

    match retry_sharing(|| fs::metadata(path)) {
        Ok(metadata) if metadata.is_file() => Ok(Some(metadata.file_attributes())),
        Ok(_) => Err(Error::new(
            ErrorKind::InvalidInput,
            "desktop.ini is not a file",
        )),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

#[cfg(windows)]
pub(crate) fn set_ini_attributes(path: &Path, attrs: u32) -> Result<()> {
    // Structural attributes (e.g. compression) are not SetFileAttributesW
    // flags. ReplaceFileW, not this helper, carries those forward.
    const SETTABLE: u32 = FILE_ATTRIBUTE_ARCHIVE.0
        | FILE_ATTRIBUTE_HIDDEN.0
        | FILE_ATTRIBUTE_NOT_CONTENT_INDEXED.0
        | FILE_ATTRIBUTE_OFFLINE.0
        | FILE_ATTRIBUTE_READONLY.0
        | FILE_ATTRIBUTE_SYSTEM.0
        | FILE_ATTRIBUTE_TEMPORARY.0;
    let attrs = match attrs & SETTABLE {
        0 => FILE_ATTRIBUTE_NORMAL,
        bits => FILE_FLAGS_AND_ATTRIBUTES(bits),
    };
    let wide = HSTRING::from(path.as_os_str());
    // SAFETY: wide is a live, NUL-terminated Win32 path; no outputs are borrowed.
    retry_sharing(|| unsafe { SetFileAttributesW(&wide, attrs).map_err(win32_io_error) })
}

#[cfg(windows)]
fn clear_ini_readonly(path: &Path, attrs: u32) -> Result<bool> {
    let readonly = attrs & FILE_ATTRIBUTE_READONLY.0 != 0;
    if readonly {
        set_ini_attributes(path, attrs & !FILE_ATTRIBUTE_READONLY.0)?;
    }
    Ok(readonly)
}

fn remove_desktop_ini_file(ini_path: &Path) -> Result<()> {
    #[cfg(windows)]
    let original = match read_ini_attributes(ini_path)? {
        Some(attrs) => attrs,
        None => return Ok(()),
    };
    #[cfg(windows)]
    let removed_readonly = clear_ini_readonly(ini_path, original)?;

    match retry_sharing(|| fs::remove_file(ini_path)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => {
            #[cfg(windows)]
            if removed_readonly && let Err(rollback) = set_ini_attributes(ini_path, original) {
                return Err(Error::new(
                    error.kind(),
                    format!(
                        "Could not remove desktop.ini: {error}. Restoring attributes failed: {rollback}"
                    ),
                ));
            }
            Err(error)
        }
    }
}

#[cfg(windows)]
fn move_ini_windows(from: &Path, to: &Path, flags: MOVE_FILE_FLAGS) -> Result<()> {
    let source = HSTRING::from(from.as_os_str());
    let target = HSTRING::from(to.as_os_str());
    // SAFETY: paths are live and NUL-terminated. All moves stay on the same volume.
    retry_sharing(|| unsafe { MoveFileExW(&source, &target, flags).map_err(win32_io_error) })
}

#[cfg(windows)]
fn restore_ini_after_replace_failure(
    ini: &Path,
    backup: &Path,
    original_attrs: u32,
    replaced: bool,
    removed_readonly: bool,
) -> Result<()> {
    // ReplaceFileW can report failure after the old file moves to the
    // backup. If the operation itself failed, don't clobber any file that
    // appeared at the original path; retain the backup for recovery.
    if backup.try_exists()? {
        set_ini_attributes(backup, original_attrs)?;
        let flags = if replaced {
            MOVEFILE_REPLACE_EXISTING
        } else {
            MOVE_FILE_FLAGS(0)
        };
        move_ini_windows(backup, ini, flags)
    } else if replaced || !ini.try_exists()? {
        Err(Error::new(
            ErrorKind::NotFound,
            "Missing desktop.ini recovery copy",
        ))
    } else if removed_readonly {
        set_ini_attributes(ini, original_attrs)
    } else {
        Ok(())
    }
}

#[cfg(windows)]
fn replace_ini_windows(folder: &Path, ini: &Path, staged: &Path) -> Result<()> {
    let original_attrs = read_ini_attributes(ini)?;
    let final_attrs =
        original_attrs.unwrap_or_default() | FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0;
    // Set the required shell flags on the staged file before touching the
    // existing file. Keep the staging file writable for ReplaceFileW.
    set_ini_attributes(staged, final_attrs & !FILE_ATTRIBUTE_READONLY.0)?;
    let Some(original_attrs) = original_attrs else {
        // A file that appeared after inspection isn't ours to replace.
        return move_ini_windows(staged, ini, MOVE_FILE_FLAGS(0));
    };

    let recovery = tempfile::Builder::new()
        .prefix(".fp_ini_recovery_")
        .tempdir_in(folder)?;
    let backup = recovery.path().join("original.ini");
    let target_w = HSTRING::from(ini.as_os_str());
    let staged_w = HSTRING::from(staged.as_os_str());
    let backup_w = HSTRING::from(backup.as_os_str());
    let removed_readonly = clear_ini_readonly(ini, original_attrs)?;
    // SAFETY: all three paths are live and NUL-terminated; reserved
    // arguments are NULL. The backup is on the same volume as the original.
    let replaced = retry_sharing(|| unsafe {
        ReplaceFileW(
            &target_w,
            &staged_w,
            &backup_w,
            REPLACE_FILE_FLAGS(0),
            None,
            None,
        )
        .map_err(win32_io_error)
    });
    let replaced_ok = replaced.is_ok();
    let result = replaced.and_then(|()| set_ini_attributes(ini, final_attrs));
    if let Err(error) = result {
        // On some documented ReplaceFileW failures the old file has been
        // renamed to the backup. Never unlink desktop.ini as a fallback.
        let restored = restore_ini_after_replace_failure(
            ini,
            &backup,
            original_attrs,
            replaced_ok,
            removed_readonly,
        );
        if let Err(rollback) = restored {
            // Do not let temporary-directory cleanup discard a recovery copy.
            let _kept = recovery.keep();
            return Err(Error::new(
                error.kind(),
                format!(
                    "Could not update desktop.ini: {error}. Recovery failed: {rollback}. Check the recovery copy at {}.",
                    backup.display()
                ),
            ));
        }
        return Err(error);
    }

    Ok(())
}

fn atomic_write_ini_bytes(folder: &Path, ini_path: &Path, bytes: &[u8]) -> Result<()> {
    let mut tmp = tempfile::Builder::new()
        .prefix(".fp_ini_")
        .suffix(".tmp")
        .tempfile_in(folder)?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;

    #[cfg(windows)]
    {
        // ReplaceFileW opens the staged file exclusively, so close its handle.
        replace_ini_windows(folder, ini_path, &tmp.into_temp_path())
    }
    #[cfg(not(windows))]
    {
        tmp.persist(ini_path).map(|_| ()).map_err(|e| e.error)
    }
}

pub fn write_icon_resource(folder: &Path, icon_path: &str) -> Result<()> {
    let (clean_path, parsed_idx) = parse_icon_entry(icon_path);
    write_icon_resource_with_index(folder, &clean_path, parsed_idx)
}

pub fn write_icon_resource_with_index(
    folder: &Path,
    icon_path: &str,
    index: Option<i32>,
) -> Result<()> {
    let ini_path = folder.join("desktop.ini");

    let existing_lines: Vec<String> = if ini_path.exists() {
        let bytes = retry_sharing(|| fs::read(&ini_path))?;
        decode_ini_bytes(&bytes)?
            .lines()
            .map(|l| l.to_string())
            .collect()
    } else {
        Vec::new()
    };

    let idx_val = index.unwrap_or(0);
    let icon_entry = format!("IconResource={icon_path},{idx_val}");

    let mut out_lines: Vec<String> = Vec::with_capacity(existing_lines.len() + 3);
    let mut in_shell = false;
    let mut saw_shell_section = false;
    let mut wrote_icon_entry = false;

    for line in existing_lines {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if in_shell && !wrote_icon_entry {
                out_lines.push(icon_entry.clone());
                wrote_icon_entry = true;
            }
            in_shell = trimmed.eq_ignore_ascii_case("[.ShellClassInfo]");
            if in_shell {
                saw_shell_section = true;
            }
            out_lines.push(line);
            continue;
        }

        if in_shell && let Some((key, _)) = split_ini_kv(&line) {
            if key.eq_ignore_ascii_case("IconResource") {
                if !wrote_icon_entry {
                    out_lines.push(icon_entry.clone());
                    wrote_icon_entry = true;
                }
                continue;
            }
            if key.eq_ignore_ascii_case("IconFile") || key.eq_ignore_ascii_case("IconIndex") {
                continue;
            }
        }

        out_lines.push(line);
    }

    if in_shell && !wrote_icon_entry {
        out_lines.push(icon_entry.clone());
        wrote_icon_entry = true;
    }

    if !saw_shell_section {
        if !out_lines.is_empty() && !out_lines.last().unwrap().trim().is_empty() {
            out_lines.push(String::new());
        }
        out_lines.push("[.ShellClassInfo]".to_string());
        out_lines.push(icon_entry);
    } else if !wrote_icon_entry {
        out_lines.push(icon_entry);
    }

    let text = out_lines.join("\r\n");
    let utf16_bytes = encode_utf16le_bom(&text);
    atomic_write_ini_bytes(folder, &ini_path, &utf16_bytes)
}

pub fn remove_icon_resource_detailed(folder: &Path) -> Result<RemoveOutcome> {
    let ini_path = folder.join("desktop.ini");
    if !ini_path.exists() {
        return Ok(RemoveOutcome {
            modified: false,
            has_remaining_shell_class_info: false,
        });
    }

    let bytes = retry_sharing(|| fs::read(&ini_path))?;
    let content = decode_ini_bytes(&bytes)?;

    let mut kept_lines: Vec<String> = Vec::new();
    let mut in_shell_class = false;
    let mut modified = false;
    let mut shell_other_kv_count = 0usize;

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_shell_class = trimmed.eq_ignore_ascii_case("[.ShellClassInfo]");
            kept_lines.push(line.to_string());
            continue;
        }

        if in_shell_class && let Some((key, _)) = split_ini_kv(line) {
            if key.eq_ignore_ascii_case("IconResource")
                || key.eq_ignore_ascii_case("IconFile")
                || key.eq_ignore_ascii_case("IconIndex")
            {
                modified = true;
                continue;
            }
            shell_other_kv_count += 1;
        }

        kept_lines.push(line.to_string());
    }

    // If [.ShellClassInfo] has zero remaining keys or comments inside it, strip its orphan header
    let mut cleaned_lines: Vec<String> = Vec::new();
    let mut i = 0;
    while i < kept_lines.len() {
        if kept_lines[i]
            .trim()
            .eq_ignore_ascii_case("[.ShellClassInfo]")
        {
            let mut j = i + 1;
            let mut has_body = false;
            while j < kept_lines.len() {
                let t = kept_lines[j].trim();
                if t.starts_with('[') && t.ends_with(']') {
                    break;
                }
                if !t.is_empty() {
                    has_body = true;
                    break;
                }
                j += 1;
            }
            if !has_body {
                i += 1;
                continue;
            }
        }
        cleaned_lines.push(kept_lines[i].clone());
        i += 1;
    }

    let has_meaningful_content = cleaned_lines.iter().any(|l| !l.trim().is_empty());
    if !has_meaningful_content {
        remove_desktop_ini_file(&ini_path)?;
        return Ok(RemoveOutcome {
            modified,
            has_remaining_shell_class_info: false,
        });
    }

    if modified {
        let text = cleaned_lines.join("\r\n");
        let utf16_bytes = encode_utf16le_bom(&text);
        atomic_write_ini_bytes(folder, &ini_path, &utf16_bytes)?;
    }

    Ok(RemoveOutcome {
        modified,
        has_remaining_shell_class_info: shell_other_kv_count > 0,
    })
}

pub fn remove_icon_resource(folder: &Path) -> Result<bool> {
    Ok(remove_icon_resource_detailed(folder)?.modified)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::attributes::{clear_folder_system, set_folder_system};
    use std::fs;

    #[test]
    fn test_merge_icon_resource_preserves_existing_sections() {
        let tmp = tempfile::tempdir().unwrap();
        let temp_dir = tmp.path().to_path_buf();
        let ini_path = temp_dir.join("desktop.ini");
        fs::write(&ini_path, "[ViewState]\r\nMode=\r\nVid=\r\n").unwrap();

        write_icon_resource(&temp_dir, r"C:\Icons\custom.ico").unwrap();

        let bytes = fs::read(&ini_path).unwrap();
        assert!(bytes.starts_with(&[0xFF, 0xFE]), "must encode UTF-16LE BOM");
        let content = decode_ini_bytes(&bytes).unwrap();
        assert!(content.contains("[ViewState]"));
        assert!(content.contains("[.ShellClassInfo]"));
        assert!(content.contains(r"IconResource=C:\Icons\custom.ico,0"));

        let current = read_icon_resource(&temp_dir).unwrap();
        assert_eq!(current, Some(r"C:\Icons\custom.ico".to_string()));

        let removed = remove_icon_resource(&temp_dir).unwrap();
        assert!(removed);
        let after_removal = decode_ini_bytes(&fs::read(&ini_path).unwrap()).unwrap();
        assert!(after_removal.contains("[ViewState]"));
        assert!(!after_removal.contains("IconResource="));
    }

    #[test]
    fn test_utf16le_comments_commas_and_negative_index_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path().join("日本語, Folder");
        fs::create_dir_all(&folder).unwrap();

        let text = "\
[.ShellClassInfo]\r
; keep this comment\r
LocalizedResourceName=Custom Name\r
IconResource=C:\\My, Icons\\icons.dll,-21\r
[ViewState]\r
Mode=\r
";
        let utf16 = encode_utf16le_bom(text);
        fs::write(folder.join("desktop.ini"), &utf16).unwrap();

        let spec = read_icon_spec(&folder)
            .unwrap()
            .expect("should parse UTF-16LE desktop.ini");
        assert_eq!(spec.path, r"C:\My, Icons\icons.dll");
        assert_eq!(spec.index, Some(-21));
        assert_eq!(
            read_icon_resource(&folder).unwrap(),
            Some(r"C:\My, Icons\icons.dll,-21".to_string())
        );

        let snap = capture_folder_snapshot(&folder).unwrap();
        write_icon_resource(&folder, r"C:\Other, Dir\new.ico").unwrap();

        let updated = decode_ini_bytes(&fs::read(folder.join("desktop.ini")).unwrap()).unwrap();
        assert!(updated.contains("; keep this comment"));
        assert!(updated.contains("LocalizedResourceName=Custom Name"));
        assert!(updated.contains("[ViewState]"));
        assert!(updated.contains(r"IconResource=C:\Other, Dir\new.ico,0"));

        // Removing custom icon keeps LocalizedResourceName and ViewState
        let outcome = remove_icon_resource_detailed(&folder).unwrap();
        assert!(outcome.modified);
        assert!(outcome.has_remaining_shell_class_info);

        // Restoring exact original snapshot recovers exact bytes & -21 index
        restore_folder_snapshot(&folder, &snap).unwrap();
        let restored_spec = read_icon_spec(&folder).unwrap().unwrap();
        assert_eq!(restored_spec.path, r"C:\My, Icons\icons.dll");
        assert_eq!(restored_spec.index, Some(-21));
        assert_eq!(fs::read(folder.join("desktop.ini")).unwrap(), utf16);
    }

    #[test]
    fn test_legacy_icon_file_relative_paths_and_case_insensitive_keys() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path().join("LegacyFolder");
        fs::create_dir_all(&folder).unwrap();

        // Case-insensitive keys + UTF-8 BOM + legacy IconFile/IconIndex + relative path
        let utf8_bom =
            b"\xEF\xBB\xBF[.shellclassinfo]\r\niconfile = icons\\rel.ico\r\niconindex = 3\r\n";
        fs::write(folder.join("desktop.ini"), utf8_bom).unwrap();

        let spec = read_icon_spec(&folder).unwrap().unwrap();
        assert_eq!(spec.path, r"icons\rel.ico");
        assert_eq!(spec.index, Some(3));

        let (resolved_path, resolved_idx) = resolve_icon_reference(&folder, &spec.raw_value);
        assert_eq!(resolved_path, folder.join(r"icons\rel.ico"));
        assert_eq!(resolved_idx, 3);

        // Removing cleans up legacy IconFile/IconIndex and deletes empty desktop.ini
        let removed = remove_icon_resource(&folder).unwrap();
        assert!(removed);
        assert!(!folder.join("desktop.ini").exists());
    }

    #[test]
    fn test_preserve_folder_attributes_when_other_shell_metadata_exists() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path().join("LocalizedFolder");
        fs::create_dir_all(&folder).unwrap();

        let text =
            "[.ShellClassInfo]\r\nLocalizedResourceName=My Label\r\nIconResource=C:\\a.ico,0\r\n";
        fs::write(folder.join("desktop.ini"), encode_utf16le_bom(text)).unwrap();
        set_folder_system(&folder).unwrap();

        let removed = remove_icon_resource(&folder).unwrap();
        assert!(removed);
        clear_folder_system(&folder).unwrap();

        #[cfg(windows)]
        {
            use windows::Win32::Storage::FileSystem::{
                FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_SYSTEM,
            };
            let attrs = get_folder_attributes(&folder).unwrap();
            assert_ne!(
                attrs & (FILE_ATTRIBUTE_READONLY.0 | FILE_ATTRIBUTE_SYSTEM.0),
                0,
                "folder must keep shell metadata attributes when LocalizedResourceName remains"
            );
        }
    }

    // A normal reader can allow metadata access while holding the file
    // open without delete sharing. Work only inside a disposable directory.
    #[cfg(windows)]
    fn check_locked_ini(content: &str, update: impl FnOnce(&Path) -> Result<()>) {
        use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
        use windows::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_READONLY, FILE_SHARE_READ, FILE_SHARE_WRITE,
        };

        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("desktop.ini");
        let bytes = encode_utf16le_bom(content);
        fs::write(&path, &bytes).unwrap();
        let wide = HSTRING::from(path.as_os_str());
        unsafe {
            SetFileAttributesW(
                &wide,
                FILE_FLAGS_AND_ATTRIBUTES(
                    FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0 | FILE_ATTRIBUTE_READONLY.0,
                ),
            )
            .unwrap();
        }
        let before = fs::metadata(&path).unwrap().file_attributes();
        let reader = fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0)
            .open(&path)
            .unwrap();
        let result = update(tmp.path());
        drop(reader);

        let after = fs::metadata(&path).unwrap().file_attributes();
        // Make the disposable file removable before asserting the results.
        unsafe { SetFileAttributesW(&wide, FILE_ATTRIBUTE_NORMAL) }.unwrap();
        assert!(
            result.is_err(),
            "a blocked mutation must not report success"
        );
        assert_eq!(
            fs::read(&path).unwrap(),
            bytes,
            "do not drop other shell metadata"
        );
        assert_eq!(after, before, "do not leave the original's flags altered");
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
    }

    #[cfg(windows)]
    #[test]
    fn locked_ini_write_preserves_original_bytes_and_attributes() {
        check_locked_ini(
            "[ViewState]\r\nMode=1\r\n[.ShellClassInfo]\r\nInfoTip=Keep\r\n",
            |folder| write_icon_resource(folder, r"C:\Icons\test.ico"),
        );
    }

    #[cfg(windows)]
    #[test]
    fn locked_ini_removal_preserves_original_bytes_and_attributes() {
        check_locked_ini(
            "[.ShellClassInfo]\r\nIconResource=test.ico,0\r\n",
            |folder| remove_icon_resource(folder).map(|_| ()),
        );
    }

    #[cfg(windows)]
    #[test]
    fn replacing_readonly_ini_keeps_shell_and_readonly_attributes() {
        use std::os::windows::fs::MetadataExt;

        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("desktop.ini");
        fs::write(&path, "[ViewState]\r\nMode=1\r\n").unwrap();
        let wide = HSTRING::from(path.as_os_str());
        unsafe { SetFileAttributesW(&wide, FILE_ATTRIBUTE_READONLY) }.unwrap();

        let write = write_icon_resource(tmp.path(), r"C:\Icons\test.ico");
        let actual = fs::metadata(&path).unwrap().file_attributes();
        unsafe { SetFileAttributesW(&wide, FILE_ATTRIBUTE_NORMAL) }.unwrap();
        write.unwrap();

        let wanted = FILE_ATTRIBUTE_READONLY.0 | FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0;
        assert_eq!(actual & wanted, wanted);
        assert_eq!(
            read_icon_resource(tmp.path()).unwrap().as_deref(),
            Some(r"C:\Icons\test.ico")
        );
        assert!(
            decode_ini_bytes(&fs::read(&path).unwrap())
                .unwrap()
                .contains("Mode=1")
        );
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
    }

    #[cfg(windows)]
    #[test]
    fn recovery_restores_original_when_replacement_left_only_the_backup() {
        use std::os::windows::fs::MetadataExt;

        let tmp = tempfile::tempdir().unwrap();
        let original = tmp.path().join("desktop.ini");
        let backup = tmp.path().join("original.ini");
        let bytes = b"[ViewState]\r\nMode=1\r\n";
        fs::write(&backup, bytes).unwrap();

        let attrs = FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0 | FILE_ATTRIBUTE_READONLY.0;
        restore_ini_after_replace_failure(&original, &backup, attrs, false, true).unwrap();
        let recovered = fs::metadata(&original).unwrap().file_attributes();
        let wide = HSTRING::from(original.as_os_str());
        unsafe { SetFileAttributesW(&wide, FILE_ATTRIBUTE_NORMAL) }.unwrap();
        assert!(!backup.exists());
        assert_eq!(fs::read(&original).unwrap(), bytes);
        assert_eq!(recovered & attrs, attrs);
    }
}
