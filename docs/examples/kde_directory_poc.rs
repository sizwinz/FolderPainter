//! Isolated proof of concept for KDE Dolphin `.directory` custom icon handling.
//!
//! Scope & Limitations:
//! - Demonstrates file-level `.directory` inspection, custom `Icon=` application,
//!   preservation of unrelated KConfig groups/keys/comments, and exact snapshot restoration
//!   using isolated temporary directories.
//! - Not integrated into FolderPainter's production Windows backend (`src-tauri/src`).
//! - Live KDE Plasma/Dolphin UI cache invalidation (`KDirNotify` D-Bus / `kbuildsycoca6`)
//!   cannot be verified on a non-KDE or Windows host.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::Path;

const DIRECTORY_FILENAME: &str = ".directory";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KdeDirectorySnapshot {
    pub file_existed: bool,
    pub raw_bytes: Option<Vec<u8>>,
    pub existing_icon: Option<String>,
}

fn split_kv(line: &str) -> Option<(&str, &str)> {
    let trimmed = line.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('#')
        || trimmed.starts_with(';')
        || (trimmed.starts_with('[') && trimmed.ends_with(']'))
    {
        return None;
    }
    let (k, v) = trimmed.split_once('=')?;
    Some((k.trim(), v.trim()))
}

pub fn read_directory_icon(folder: &Path) -> io::Result<Option<String>> {
    let entry_path = folder.join(DIRECTORY_FILENAME);
    if !entry_path.exists() {
        return Ok(None);
    }

    let raw = fs::read_to_string(&entry_path)?;
    let mut in_desktop_entry = false;

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_desktop_entry = trimmed == "[Desktop Entry]";
            continue;
        }
        if !in_desktop_entry {
            continue;
        }
        if let Some((key, value)) = split_kv(line)
            && key == "Icon"
            && !value.is_empty()
        {
            return Ok(Some(value.to_string()));
        }
    }

    Ok(None)
}

pub fn capture_snapshot(folder: &Path) -> io::Result<KdeDirectorySnapshot> {
    if !folder.is_dir() {
        return Err(io::Error::new(
            ErrorKind::NotFound,
            format!("Folder does not exist: {}", folder.display()),
        ));
    }

    let entry_path = folder.join(DIRECTORY_FILENAME);
    let (file_existed, raw_bytes) = if entry_path.exists() {
        (true, Some(fs::read(&entry_path)?))
    } else {
        (false, None)
    };
    let existing_icon = read_directory_icon(folder)?;

    Ok(KdeDirectorySnapshot {
        file_existed,
        raw_bytes,
        existing_icon,
    })
}

pub fn apply_directory_icon(folder: &Path, icon_value: &str) -> io::Result<()> {
    if !folder.is_dir() {
        return Err(io::Error::new(
            ErrorKind::NotFound,
            format!("Folder does not exist: {}", folder.display()),
        ));
    }
    let trimmed_icon = icon_value.trim();
    if trimmed_icon.is_empty() {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "Icon path or theme name cannot be empty",
        ));
    }

    let entry_path = folder.join(DIRECTORY_FILENAME);
    let existing = if entry_path.exists() {
        fs::read_to_string(&entry_path)?
    } else {
        String::new()
    };

    let mut out_lines: Vec<String> = Vec::new();
    let mut in_desktop_entry = false;
    let mut saw_desktop_entry = false;
    let mut wrote_icon = false;
    let mut has_type = false;

    for raw_line in existing.lines() {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let trimmed = line.trim();

        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if in_desktop_entry {
                if !has_type {
                    out_lines.push("Type=Directory".to_string());
                    has_type = true;
                }
                if !wrote_icon {
                    out_lines.push(format!("Icon={trimmed_icon}"));
                    wrote_icon = true;
                }
            }
            in_desktop_entry = trimmed == "[Desktop Entry]";
            if in_desktop_entry {
                saw_desktop_entry = true;
            }
            out_lines.push(line.to_string());
            continue;
        }

        if in_desktop_entry && let Some((key, _)) = split_kv(line) {
            if key == "Type" {
                has_type = true;
            } else if key == "Icon" {
                if !wrote_icon {
                    out_lines.push(format!("Icon={trimmed_icon}"));
                    wrote_icon = true;
                }
                continue;
            }
        }

        out_lines.push(line.to_string());
    }

    if in_desktop_entry {
        if !has_type {
            out_lines.push("Type=Directory".to_string());
        }
        if !wrote_icon {
            out_lines.push(format!("Icon={trimmed_icon}"));
        }
    } else if !saw_desktop_entry {
        if !out_lines.is_empty() && !out_lines.last().is_some_and(|l| l.is_empty()) {
            out_lines.push(String::new());
        }
        out_lines.push("[Desktop Entry]".to_string());
        out_lines.push("Type=Directory".to_string());
        out_lines.push(format!("Icon={trimmed_icon}"));
    }

    let mut rendered = out_lines.join("\n");
    if !rendered.ends_with('\n') {
        rendered.push('\n');
    }

    write_atomic(&entry_path, rendered.as_bytes())
}

pub fn restore_snapshot(folder: &Path, snapshot: &KdeDirectorySnapshot) -> io::Result<()> {
    let entry_path = folder.join(DIRECTORY_FILENAME);
    if snapshot.file_existed {
        let bytes = snapshot
            .raw_bytes
            .as_deref()
            .ok_or_else(|| io::Error::new(ErrorKind::InvalidData, "Missing snapshot bytes"))?;
        write_atomic(&entry_path, bytes)?;
    } else if entry_path.exists() {
        fs::remove_file(&entry_path)?;
    }
    Ok(())
}

fn write_atomic(target: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = target
        .parent()
        .ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "Missing parent folder"))?;
    let tmp_path = parent.join(format!(".fp_dir_poc_{}.tmp", std::process::id()));
    fs::write(&tmp_path, bytes)?;
    fs::rename(&tmp_path, target)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TempFolder(PathBuf);

    impl TempFolder {
        fn new(label: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let dir = std::env::temp_dir().join(format!(
                "folderpainter_kde_poc_{label}_{}_{nanos}",
                std::process::id()
            ));
            fs::create_dir_all(&dir).expect("create temp test folder");
            Self(dir)
        }
    }

    impl Drop for TempFolder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn test_kde_directory_apply_preserve_metadata_and_restore_roundtrip() {
        let tmp = TempFolder::new("preserve_and_restore");
        let existing_bytes = concat!(
            "# User Dolphin preferences\n",
            "[Desktop Entry]\n",
            "Icon=folder-documents\n",
            "Type=Directory\n",
            "\n",
            "[Dolphin]\n",
            "SortRole=modificationtime\n",
            "ViewMode=1\n",
        )
        .as_bytes()
        .to_vec();
        fs::write(tmp.0.join(".directory"), &existing_bytes).unwrap();

        let snap = capture_snapshot(&tmp.0).unwrap();
        assert!(snap.file_existed);
        assert_eq!(snap.existing_icon.as_deref(), Some("folder-documents"));

        let custom_png = "/home/user/.local/share/com.folderpainter.app/assets/ab12cd34.png";
        apply_directory_icon(&tmp.0, custom_png).unwrap();

        assert_eq!(
            read_directory_icon(&tmp.0).unwrap().as_deref(),
            Some(custom_png)
        );
        let modified = fs::read_to_string(tmp.0.join(".directory")).unwrap();
        assert!(modified.contains("# User Dolphin preferences"));
        assert!(modified.contains("[Dolphin]"));
        assert!(modified.contains("SortRole=modificationtime"));
        assert!(modified.contains("ViewMode=1"));

        restore_snapshot(&tmp.0, &snap).unwrap();
        assert_eq!(fs::read(tmp.0.join(".directory")).unwrap(), existing_bytes);
        assert_eq!(
            read_directory_icon(&tmp.0).unwrap().as_deref(),
            Some("folder-documents")
        );
    }

    #[test]
    fn test_kde_directory_clean_folder_removes_created_file_on_restore() {
        let tmp = TempFolder::new("clean_restore");
        let snap = capture_snapshot(&tmp.0).unwrap();
        assert!(!snap.file_existed);
        assert_eq!(snap.existing_icon, None);

        apply_directory_icon(&tmp.0, "/tmp/custom_folder.png").unwrap();
        assert!(tmp.0.join(".directory").exists());
        assert_eq!(
            read_directory_icon(&tmp.0).unwrap().as_deref(),
            Some("/tmp/custom_folder.png")
        );

        restore_snapshot(&tmp.0, &snap).unwrap();
        assert!(!tmp.0.join(".directory").exists());
        assert_eq!(read_directory_icon(&tmp.0).unwrap(), None);
    }
}
