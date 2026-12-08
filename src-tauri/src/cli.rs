use crate::commands::color_icons::{generate_color_icon, list_preset_colors};
use crate::commands::context_menu::{register_classic_cli_if_allowed, uninstall_cleanup_cli};
use crate::commands::folder_icon::{apply_icon_tree, get_current_icon, restore_icon_tree};
use crate::commands::undo::UndoManager;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliAction {
    None,
    OpenFolder(String),
    ContextApply {
        preset_id: String,
        folders: Vec<String>,
    },
    ContextRestore {
        folders: Vec<String>,
    },
    ContextRegisterClassic,
    UninstallCleanup,
}

pub fn normalize_cli_folder_arg(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches('"').trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let no_slash = trimmed.trim_end_matches(['\\', '/']);
    if no_slash.len() == 2 && no_slash.ends_with(':') {
        format!("{}\\", no_slash)
    } else if no_slash.is_empty() {
        trimmed.to_string()
    } else {
        no_slash.to_string()
    }
}

pub fn preset_id_from_name(name: &str) -> String {
    let mut result = String::new();
    let mut prev_sep = true;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            result.push(ch.to_ascii_lowercase());
            prev_sep = false;
        } else if !prev_sep {
            result.push('_');
            prev_sep = true;
        }
    }
    while result.ends_with('_') {
        result.pop();
    }
    result
}

pub fn parse_cli_args<I, S>(args: I) -> CliAction
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let raw: Vec<String> = args
        .into_iter()
        .skip(1)
        .map(|s| s.as_ref().to_string())
        .collect();
    if raw.is_empty() {
        return CliAction::None;
    }

    match raw[0].as_str() {
        "--context-apply" => {
            if raw.len() < 3 {
                return CliAction::None;
            }
            let preset_id = raw[1].trim().to_string();
            let folders: Vec<String> = raw[2..]
                .iter()
                .map(|a| normalize_cli_folder_arg(a))
                .filter(|p| !p.is_empty())
                .collect();
            if preset_id.is_empty() || folders.is_empty() {
                CliAction::None
            } else {
                CliAction::ContextApply { preset_id, folders }
            }
        }
        "--context-restore" => {
            let folders: Vec<String> = raw[1..]
                .iter()
                .map(|a| normalize_cli_folder_arg(a))
                .filter(|p| !p.is_empty())
                .collect();
            if folders.is_empty() {
                CliAction::None
            } else {
                CliAction::ContextRestore { folders }
            }
        }
        "--context-register-classic" => CliAction::ContextRegisterClassic,
        "--uninstall-cleanup" => CliAction::UninstallCleanup,
        "--folder" => {
            if let Some(arg) = raw.get(1) {
                let norm = normalize_cli_folder_arg(arg);
                if norm.is_empty() {
                    CliAction::None
                } else {
                    CliAction::OpenFolder(norm)
                }
            } else {
                CliAction::None
            }
        }
        single => {
            if single.starts_with('-') {
                return CliAction::None;
            }
            let norm = normalize_cli_folder_arg(single);
            if !norm.is_empty() && Path::new(&norm).is_dir() {
                CliAction::OpenFolder(norm)
            } else {
                CliAction::None
            }
        }
    }
}

pub fn execute_headless_action(action: &CliAction) -> Result<bool, String> {
    match action {
        CliAction::ContextApply { preset_id, folders } => {
            let preset = list_preset_colors()
                .into_iter()
                .find(|p| preset_id_from_name(&p.name) == *preset_id)
                .ok_or_else(|| format!("Unknown context preset id: {}", preset_id))?;

            let generated = generate_color_icon(preset.hue, preset.saturation, preset.lightness)?;
            let mut manager = UndoManager::new();

            for folder_str in folders {
                let folder = Path::new(folder_str);
                if !folder.exists() || !folder.is_dir() {
                    continue;
                }
                let prev = get_current_icon(folder_str.clone()).ok().flatten();
                if apply_icon_tree(folder, &generated.icon_path, false).is_ok() {
                    manager.push_action(
                        folder_str.clone(),
                        prev,
                        Some(generated.icon_path.clone()),
                        false,
                    );
                }
            }
            Ok(true)
        }
        CliAction::ContextRestore { folders } => {
            let mut manager = UndoManager::new();
            for folder_str in folders {
                let folder = Path::new(folder_str);
                if !folder.exists() || !folder.is_dir() {
                    continue;
                }
                let prev = get_current_icon(folder_str.clone()).ok().flatten();
                if restore_icon_tree(folder, false).is_ok() {
                    manager.push_action(folder_str.clone(), prev, None, false);
                }
            }
            Ok(true)
        }
        CliAction::ContextRegisterClassic => {
            register_classic_cli_if_allowed()?;
            Ok(true)
        }
        CliAction::UninstallCleanup => {
            uninstall_cleanup_cli()?;
            Ok(true)
        }
        CliAction::None | CliAction::OpenFolder(_) => Ok(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_preset_id_from_name() {
        assert_eq!(preset_id_from_name("Default (Windows)"), "default_windows");
        assert_eq!(preset_id_from_name("Crimson Red"), "crimson_red");
        assert_eq!(preset_id_from_name("Sky Azure"), "sky_azure");
    }

    #[test]
    fn test_parse_cli_args_actions() {
        let apply = parse_cli_args([
            "fp.exe",
            "--context-apply",
            "crimson_red",
            r"C:\My Folder\",
            r"D:\Second",
        ]);
        assert_eq!(
            apply,
            CliAction::ContextApply {
                preset_id: "crimson_red".to_string(),
                folders: vec![r"C:\My Folder".to_string(), r"D:\Second".to_string()],
            }
        );

        let restore = parse_cli_args(["fp.exe", "--context-restore", r"C:\Test Folder"]);
        assert_eq!(
            restore,
            CliAction::ContextRestore {
                folders: vec![r"C:\Test Folder".to_string()]
            }
        );

        let reg = parse_cli_args(["fp.exe", "--context-register-classic"]);
        assert_eq!(reg, CliAction::ContextRegisterClassic);

        let cleanup = parse_cli_args(["fp.exe", "--uninstall-cleanup"]);
        assert_eq!(cleanup, CliAction::UninstallCleanup);

        let open = parse_cli_args(["fp.exe", "--folder", r"C:\Folder With Spaces\"]);
        assert_eq!(
            open,
            CliAction::OpenFolder(r"C:\Folder With Spaces".to_string())
        );

        let unicode_open = parse_cli_args(["fp.exe", "--folder", r"D:\Проекты\Drive C\"]);
        assert_eq!(
            unicode_open,
            CliAction::OpenFolder(r"D:\Проекты\Drive C".to_string())
        );

        let drive_root = parse_cli_args(["fp.exe", "--folder", r"D:\"]);
        assert_eq!(drive_root, CliAction::OpenFolder(r"D:\".to_string()));
    }

    #[test]
    fn test_parse_bare_existing_directory_opens_folder() {
        let dir = std::env::temp_dir();
        let dir_str = dir.to_string_lossy().to_string();
        let expected = dir_str.trim_end_matches(['\\', '/']).to_string();
        let expected = if expected.ends_with(':') {
            format!("{}\\", expected)
        } else {
            expected
        };
        let action = parse_cli_args(["fp.exe", &dir_str]);
        assert_eq!(action, CliAction::OpenFolder(expected));
        assert!(Path::new(&dir_str).is_dir());
    }

    #[test]
    fn test_execute_headless_apply_and_restore_modifies_folder() {
        let temp_dir = std::env::temp_dir().join(format!(
            "fp_cli_exec_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let dir_str = temp_dir.to_string_lossy().to_string();

        let applied = execute_headless_action(&CliAction::ContextApply {
            preset_id: "crimson_red".to_string(),
            folders: vec![dir_str.clone()],
        })
        .unwrap();
        assert!(applied);
        assert!(get_current_icon(dir_str.clone()).unwrap().is_some());

        let restored = execute_headless_action(&CliAction::ContextRestore {
            folders: vec![dir_str.clone()],
        })
        .unwrap();
        assert!(restored);
        assert_eq!(get_current_icon(dir_str).unwrap(), None);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
