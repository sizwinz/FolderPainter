use crate::shell::attributes::{
    get_file_attributes_opt, get_folder_attributes, restore_folder_attributes, retry_sharing,
};
use std::fs;
use std::io::{Error, ErrorKind, Result, Write};
use std::path::{Path, PathBuf};

#[cfg(windows)]
use windows::Win32::Globalization::{CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};
#[cfg(windows)]
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_SYSTEM, FILE_FLAGS_AND_ATTRIBUTES,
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
            .chunks_exact(2)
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
            .chunks_exact(2)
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
                .chunks_exact(2)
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
    let content = decode_ini_bytes(&bytes)?;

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
    let (desktop_ini_existed, desktop_ini_raw) = if ini_path.exists() {
        (true, Some(retry_sharing(|| fs::read(&ini_path))?))
    } else {
        (false, None)
    };
    let spec = read_icon_spec(folder)?;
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
        desktop_ini_existed,
        desktop_ini_raw,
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
            atomic_write_ini_bytes(folder, &ini_path, raw_bytes, None)?;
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

fn prepare_file_for_replace(path: &Path) {
    if !path.exists() {
        return;
    }
    #[cfg(windows)]
    {
        let wide = HSTRING::from(path.as_os_str());
        let _ = retry_sharing(|| unsafe {
            SetFileAttributesW(&wide, FILE_ATTRIBUTE_NORMAL)
                .map_err(|e| Error::new(ErrorKind::PermissionDenied, e.to_string()))
        });
    }
}

fn apply_desktop_ini_attributes(path: &Path, preserve_existing_attrs: Option<u32>) {
    #[cfg(windows)]
    {
        let wide = HSTRING::from(path.as_os_str());
        let base = preserve_existing_attrs.unwrap_or(0) & !FILE_ATTRIBUTE_NORMAL.0;
        let attrs =
            FILE_FLAGS_AND_ATTRIBUTES(base | FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0);
        let _ = retry_sharing(|| unsafe {
            SetFileAttributesW(&wide, attrs)
                .map_err(|e| Error::new(ErrorKind::PermissionDenied, e.to_string()))
        });
    }
    #[cfg(not(windows))]
    {
        let _ = (path, preserve_existing_attrs);
    }
}

fn remove_desktop_ini_file(ini_path: &Path) -> Result<()> {
    if !ini_path.exists() {
        return Ok(());
    }
    prepare_file_for_replace(ini_path);
    retry_sharing(|| fs::remove_file(ini_path))
}

fn atomic_write_ini_bytes(
    folder: &Path,
    ini_path: &Path,
    bytes: &[u8],
    preserve_attrs: Option<u32>,
) -> Result<()> {
    let existing_attrs = preserve_attrs.or_else(|| get_file_attributes_opt(ini_path));
    prepare_file_for_replace(ini_path);

    let mut tmp = tempfile::Builder::new()
        .prefix(".fp_ini_")
        .suffix(".tmp")
        .tempfile_in(folder)?;
    tmp.write_all(bytes)?;
    tmp.flush()?;

    if ini_path.exists() {
        let temp_path = tmp.into_temp_path();
        #[cfg(windows)]
        {
            let target_w = HSTRING::from(ini_path.as_os_str());
            let source_w = HSTRING::from(temp_path.as_os_str());
            let replace_res = retry_sharing(|| unsafe {
                ReplaceFileW(
                    &target_w,
                    &source_w,
                    None,
                    REPLACE_FILE_FLAGS(0),
                    None,
                    None,
                )
                .map_err(|e| Error::other(e.to_string()))
            });
            if replace_res.is_err() {
                prepare_file_for_replace(ini_path);
                let _ = retry_sharing(|| fs::remove_file(ini_path));
                temp_path.persist(ini_path).map_err(|e| e.error)?;
            }
        }
        #[cfg(not(windows))]
        {
            temp_path.persist(ini_path).map_err(|e| e.error)?;
        }
    } else {
        tmp.persist(ini_path).map_err(|e| e.error)?;
    }

    apply_desktop_ini_attributes(ini_path, existing_attrs);
    Ok(())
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
    let existing_attrs = get_file_attributes_opt(&ini_path);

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
    atomic_write_ini_bytes(folder, &ini_path, &utf16_bytes, existing_attrs)
}

pub fn remove_icon_resource_detailed(folder: &Path) -> Result<RemoveOutcome> {
    let ini_path = folder.join("desktop.ini");
    if !ini_path.exists() {
        return Ok(RemoveOutcome {
            modified: false,
            has_remaining_shell_class_info: false,
        });
    }

    let existing_attrs = get_file_attributes_opt(&ini_path);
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
        atomic_write_ini_bytes(folder, &ini_path, &utf16_bytes, existing_attrs)?;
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
}
