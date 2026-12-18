use crate::commands::color_icons::{
    PresetColor, color_design_json, ensure_color_icon_file_in_dir, list_preset_colors,
};
use crate::commands::context_menu::{register_classic_cli_if_allowed, uninstall_cleanup_cli};
use crate::commands::icon_convert::{
    prepare_local_icon_payload_from_bytes, read_validated_import_bytes,
};
use crate::commands::packs::{
    PackExportOptions, PackInstallOptions, export_pack_with_store, install_pack_bytes_with_store,
    list_installed_packs_with_store, preview_pack_file_with_store, sanitize_slug,
};
use crate::commands::undo::{
    BatchOperationResult, StorageService, execute_tracked_apply_with_design_and_store,
    execute_tracked_restore_with_store,
};
use crate::shell::desktop_ini::{read_icon_spec, resolve_icon_reference};
use crate::storage::db::StorageStore;
use crate::storage::library::{LibraryQuery, sha256_hex};
use crate::storage::paths::AppPaths;
use crate::storage::profile_writer::ProfileWriter;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliAction {
    None,
    OpenFolder(String),
    ImportFolder {
        folder: Option<String>,
    },
    ContextApply {
        preset_id: String,
        folders: Vec<String>,
    },
    ContextRestore {
        folders: Vec<String>,
    },
    ListFavorites,
    ListFavoritesJson,
    ApplyFavorite {
        query: String,
        folders: Vec<String>,
    },
    ApplyIcon {
        icon_id: String,
        folders: Vec<String>,
        recursive: bool,
        portable: bool,
        json: bool,
    },
    ApplyFile {
        file_path: String,
        folders: Vec<String>,
        recursive: bool,
        portable: bool,
        json: bool,
    },
    ApplyPreset {
        preset: String,
        folders: Vec<String>,
        recursive: bool,
        portable: bool,
        json: bool,
    },
    Restore {
        folders: Vec<String>,
        recursive: bool,
        json: bool,
    },
    ListIcons {
        json: bool,
    },
    ListCollections {
        json: bool,
    },
    GetCurrentIcon {
        folder: String,
        json: bool,
    },
    ValidatePack {
        archive_path: String,
        json: bool,
    },
    ImportPack {
        archive_path: String,
        json: bool,
    },
    ListPacks {
        json: bool,
    },
    ExportPack {
        collection: String,
        output_path: String,
        pack_id: Option<String>,
        pack_name: Option<String>,
        author: Option<String>,
        license: Option<String>,
        version: Option<String>,
        ack_license: bool,
        json: bool,
    },
    ContextRegisterClassic,
    UninstallCleanup,
    Help,
    Version {
        json: bool,
    },
    Invalid {
        message: String,
        json: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliExecutionOutput {
    pub handled_headless: bool,
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
}

impl CliExecutionOutput {
    fn gui_passthrough() -> Self {
        Self {
            handled_headless: false,
            stdout: String::new(),
            stderr: String::new(),
            exit_code: 0,
        }
    }

    fn ok(stdout: String) -> Self {
        Self {
            handled_headless: true,
            stdout,
            stderr: String::new(),
            exit_code: 0,
        }
    }

    fn error(message: String, exit_code: i32, json: bool) -> Self {
        let stderr = if json {
            serde_json::json!({ "ok": false, "code": exit_code, "error": message }).to_string()
        } else {
            format!("FolderPainter CLI error: {message}")
        };
        Self {
            handled_headless: true,
            stdout: String::new(),
            stderr,
            exit_code,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
struct CliIconSummary {
    id: String,
    display_name: String,
    source_type: String,
    provider_id: String,
    is_favorite: bool,
    pinned_order: Option<i32>,
    file_path: String,
    asset_exists: bool,
    variant_count: u32,
    max_dimension: u32,
    use_count: u32,
    collection_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
struct CliFolderOutcome {
    folder: String,
    status: String,
    succeeded: u32,
    failed: u32,
    skipped: u32,
    rolled_back: u32,
    operation_id: String,
    error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
struct CliBatchReport {
    action: String,
    recursive: bool,
    portable: bool,
    succeeded_folders: usize,
    failed_folders: usize,
    results: Vec<CliFolderOutcome>,
}

#[derive(Debug, Clone, Serialize)]
struct CliCurrentIconInfo {
    folder: String,
    has_custom_icon: bool,
    icon_resource: Option<String>,
    icon_index: Option<i32>,
    resolved_path: Option<String>,
    resolved_exists: bool,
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

pub fn resolve_preset_color(query: &str) -> Result<PresetColor, String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Err("Preset identifier cannot be empty".to_string());
    }
    let presets = list_preset_colors();
    let normalized = preset_id_from_name(trimmed);

    if let Some(exact_id) = presets
        .iter()
        .find(|p| preset_id_from_name(&p.name) == normalized)
    {
        return Ok(exact_id.clone());
    }
    if let Some(exact_name) = presets
        .iter()
        .find(|p| p.name.eq_ignore_ascii_case(trimmed))
    {
        return Ok(exact_name.clone());
    }

    let alias_id = match normalized.as_str() {
        "default" | "windows" | "classic" => Some("default_windows"),
        "red" | "crimson" => Some("crimson_red"),
        "orange" | "amber" => Some("amber_orange"),
        "green" | "emerald" => Some("emerald_green"),
        "teal" | "mint" => Some("teal_mint"),
        "sky" | "azure" | "cyan" => Some("sky_azure"),
        "blue" | "cobalt" => Some("cobalt_blue"),
        "indigo" | "royal" => Some("royal_indigo"),
        "violet" | "purple" => Some("vibrant_violet"),
        "pink" | "rose" => Some("rose_pink"),
        "brown" | "warm_brown" => Some("warm_brown"),
        "gray" | "grey" | "slate" => Some("slate_gray"),
        "black" | "graphite" => Some("graphite_black"),
        _ => None,
    };
    if let Some(id) = alias_id
        && let Some(found) = presets.iter().find(|p| preset_id_from_name(&p.name) == id)
    {
        return Ok(found.clone());
    }

    let token_matches: Vec<_> = presets
        .iter()
        .filter(|p| {
            preset_id_from_name(&p.name)
                .split('_')
                .any(|tok| tok == normalized)
        })
        .collect();
    if token_matches.len() == 1 {
        return Ok(token_matches[0].clone());
    }

    let available: Vec<String> = presets
        .iter()
        .map(|p| preset_id_from_name(&p.name))
        .collect();
    Err(format!(
        "Unknown preset '{trimmed}'. Available presets: {}",
        available.join(", ")
    ))
}

fn collect_normalized_folders(items: &[String]) -> Vec<String> {
    items
        .iter()
        .map(|a| normalize_cli_folder_arg(a))
        .filter(|p| !p.is_empty())
        .collect()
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

    let mut json = false;
    let mut recursive = false;
    let mut portable = false;
    let mut ack_license = false;
    let mut pack_id_opt: Option<String> = None;
    let mut pack_name_opt: Option<String> = None;
    let mut pack_author_opt: Option<String> = None;
    let mut pack_license_opt: Option<String> = None;
    let mut pack_version_opt: Option<String> = None;
    let mut cmd: Option<&str> = None;
    let mut positionals: Vec<String> = Vec::new();
    let mut after_double_dash = false;

    let mut idx = 0usize;
    while idx < raw.len() {
        let arg = &raw[idx];
        if !after_double_dash && arg == "--" {
            after_double_dash = true;
            idx += 1;
            continue;
        }
        if !after_double_dash && arg.starts_with('-') {
            match arg.as_str() {
                "--json" => json = true,
                "--recursive" | "-r" => recursive = true,
                "--portable" => portable = true,
                "--ack-license" => ack_license = true,
                "--pack-id" | "--pack-name" | "--pack-author" | "--pack-license"
                | "--pack-version" => {
                    let Some(val) = raw.get(idx + 1) else {
                        return CliAction::Invalid {
                            message: format!("{arg} requires a value"),
                            json,
                        };
                    };
                    match arg.as_str() {
                        "--pack-id" => pack_id_opt = Some(val.clone()),
                        "--pack-name" => pack_name_opt = Some(val.clone()),
                        "--pack-author" => pack_author_opt = Some(val.clone()),
                        "--pack-license" => pack_license_opt = Some(val.clone()),
                        "--pack-version" => pack_version_opt = Some(val.clone()),
                        _ => unreachable!(),
                    }
                    idx += 2;
                    continue;
                }
                "--help" | "-h" => {
                    if cmd.is_none() {
                        cmd = Some("--help");
                    }
                }
                "--version" | "-V" | "-v" => {
                    if let Some(prev) = cmd
                        && prev != "--version"
                    {
                        return CliAction::Invalid {
                            message: format!("Conflicting commands: {prev} and {arg}"),
                            json,
                        };
                    }
                    cmd = Some("--version");
                }
                "--apply-icon"
                | "--apply-file"
                | "--apply-preset"
                | "--restore"
                | "--list-icons"
                | "--list-favorites"
                | "--list-collections"
                | "--get-current-icon"
                | "--import-folder"
                | "--validate-pack"
                | "--inspect-pack"
                | "--import-pack"
                | "--list-packs"
                | "--export-pack"
                | "--context-apply"
                | "--context-restore"
                | "--apply-favorite"
                | "--context-register-classic"
                | "--uninstall-cleanup"
                | "--folder" => {
                    if let Some(prev) = cmd {
                        return CliAction::Invalid {
                            message: format!("Conflicting commands: {prev} and {arg}"),
                            json,
                        };
                    }
                    cmd = Some(match arg.as_str() {
                        "--apply-icon" => "--apply-icon",
                        "--apply-file" => "--apply-file",
                        "--apply-preset" => "--apply-preset",
                        "--restore" => "--restore",
                        "--list-icons" => "--list-icons",
                        "--list-favorites" => "--list-favorites",
                        "--list-collections" => "--list-collections",
                        "--get-current-icon" => "--get-current-icon",
                        "--import-folder" => "--import-folder",
                        "--validate-pack" | "--inspect-pack" => "--validate-pack",
                        "--import-pack" => "--import-pack",
                        "--list-packs" => "--list-packs",
                        "--export-pack" => "--export-pack",
                        "--context-apply" => "--context-apply",
                        "--context-restore" => "--context-restore",
                        "--apply-favorite" => "--apply-favorite",
                        "--context-register-classic" => "--context-register-classic",
                        "--uninstall-cleanup" => "--uninstall-cleanup",
                        "--folder" => "--folder",
                        _ => unreachable!(),
                    });
                }
                unknown => {
                    return CliAction::Invalid {
                        message: format!("Unknown option: {unknown}. Run --help for usage."),
                        json,
                    };
                }
            }
        } else {
            positionals.push(arg.clone());
        }
        idx += 1;
    }

    match cmd {
        Some("--help") => CliAction::Help,
        Some("--version") => CliAction::Version { json },
        Some("--list-icons") => {
            if !positionals.is_empty() {
                CliAction::Invalid {
                    message: "--list-icons does not accept positional arguments".to_string(),
                    json,
                }
            } else {
                CliAction::ListIcons { json }
            }
        }
        Some("--list-favorites") => {
            if !positionals.is_empty() {
                CliAction::Invalid {
                    message: "--list-favorites does not accept positional arguments".to_string(),
                    json,
                }
            } else if json {
                CliAction::ListFavoritesJson
            } else {
                CliAction::ListFavorites
            }
        }
        Some("--list-collections") => {
            if !positionals.is_empty() {
                CliAction::Invalid {
                    message: "--list-collections does not accept positional arguments".to_string(),
                    json,
                }
            } else {
                CliAction::ListCollections { json }
            }
        }
        Some("--get-current-icon") => {
            if positionals.len() != 1 {
                return CliAction::Invalid {
                    message: "--get-current-icon requires exactly one folder path".to_string(),
                    json,
                };
            }
            let folder = normalize_cli_folder_arg(&positionals[0]);
            if folder.is_empty() {
                CliAction::Invalid {
                    message: "Target folder path cannot be empty".to_string(),
                    json,
                }
            } else {
                CliAction::GetCurrentIcon { folder, json }
            }
        }
        Some("--import-folder") => {
            if positionals.len() > 1 {
                return CliAction::Invalid {
                    message: "--import-folder accepts at most one folder path".to_string(),
                    json,
                };
            }
            let folder = positionals
                .first()
                .map(|p| normalize_cli_folder_arg(p))
                .filter(|p| !p.is_empty());
            CliAction::ImportFolder { folder }
        }
        Some("--apply-icon") => {
            if positionals.len() < 2 {
                return CliAction::Invalid {
                    message: "Usage: --apply-icon <icon-id> <folder...> [--recursive] [--portable] [--json]".to_string(),
                    json,
                };
            }
            let icon_id = positionals[0].trim().to_string();
            let folders = collect_normalized_folders(&positionals[1..]);
            if icon_id.is_empty() || folders.is_empty() {
                CliAction::Invalid {
                    message: "--apply-icon requires a valid icon ID and at least one folder"
                        .to_string(),
                    json,
                }
            } else {
                CliAction::ApplyIcon {
                    icon_id,
                    folders,
                    recursive,
                    portable,
                    json,
                }
            }
        }
        Some("--apply-file") => {
            if positionals.len() < 2 {
                return CliAction::Invalid {
                    message: "Usage: --apply-file <icon-or-image-path> <folder...> [--recursive] [--portable] [--json]".to_string(),
                    json,
                };
            }
            let file_path = positionals[0].trim().trim_matches('"').to_string();
            let folders = collect_normalized_folders(&positionals[1..]);
            if file_path.is_empty() || folders.is_empty() {
                CliAction::Invalid {
                    message: "--apply-file requires a valid file path and at least one folder"
                        .to_string(),
                    json,
                }
            } else {
                CliAction::ApplyFile {
                    file_path,
                    folders,
                    recursive,
                    portable,
                    json,
                }
            }
        }
        Some("--apply-preset") => {
            if positionals.len() < 2 {
                return CliAction::Invalid {
                    message: "Usage: --apply-preset <preset-name-or-id> <folder...> [--recursive] [--portable] [--json]".to_string(),
                    json,
                };
            }
            let preset = positionals[0].trim().to_string();
            let folders = collect_normalized_folders(&positionals[1..]);
            if preset.is_empty() || folders.is_empty() {
                CliAction::Invalid {
                    message: "--apply-preset requires a preset name/id and at least one folder"
                        .to_string(),
                    json,
                }
            } else {
                CliAction::ApplyPreset {
                    preset,
                    folders,
                    recursive,
                    portable,
                    json,
                }
            }
        }
        Some("--restore") => {
            let folders = collect_normalized_folders(&positionals);
            if folders.is_empty() {
                CliAction::Invalid {
                    message: "Usage: --restore <folder...> [--recursive] [--json]".to_string(),
                    json,
                }
            } else {
                CliAction::Restore {
                    folders,
                    recursive,
                    json,
                }
            }
        }
        Some("--context-apply") => {
            if positionals.len() < 2 {
                return CliAction::Invalid {
                    message: "Usage: --context-apply <preset-id> <folder...>".to_string(),
                    json,
                };
            }
            let preset_id = positionals[0].trim().to_string();
            let folders = collect_normalized_folders(&positionals[1..]);
            if preset_id.is_empty() || folders.is_empty() {
                return CliAction::Invalid {
                    message: "--context-apply requires a preset ID and at least one folder"
                        .to_string(),
                    json,
                };
            }
            if !recursive && !portable && !json {
                CliAction::ContextApply { preset_id, folders }
            } else if let Some(icon_id) = preset_id
                .strip_prefix("lib:")
                .or_else(|| preset_id.strip_prefix("lib_"))
            {
                CliAction::ApplyIcon {
                    icon_id: icon_id.to_string(),
                    folders,
                    recursive,
                    portable,
                    json,
                }
            } else {
                CliAction::ApplyPreset {
                    preset: preset_id,
                    folders,
                    recursive,
                    portable,
                    json,
                }
            }
        }
        Some("--context-restore") => {
            let folders = collect_normalized_folders(&positionals);
            if folders.is_empty() {
                return CliAction::Invalid {
                    message: "Usage: --context-restore <folder...>".to_string(),
                    json,
                };
            }
            if !recursive && !json {
                CliAction::ContextRestore { folders }
            } else {
                CliAction::Restore {
                    folders,
                    recursive,
                    json,
                }
            }
        }
        Some("--apply-favorite") => {
            if positionals.len() < 2 {
                return CliAction::Invalid {
                    message: "Usage: --apply-favorite <icon-id-or-name> <folder...>".to_string(),
                    json,
                };
            }
            let query = positionals[0].trim().to_string();
            let folders = collect_normalized_folders(&positionals[1..]);
            if query.is_empty() || folders.is_empty() {
                CliAction::Invalid {
                    message: "--apply-favorite requires an icon query and at least one folder"
                        .to_string(),
                    json,
                }
            } else {
                CliAction::ApplyFavorite { query, folders }
            }
        }
        Some("--context-register-classic") => CliAction::ContextRegisterClassic,
        Some("--validate-pack") => {
            if positionals.len() != 1 {
                CliAction::Invalid {
                    message: "Usage: --validate-pack <file.folderpack> [--json]".to_string(),
                    json,
                }
            } else {
                let path = positionals[0].trim().trim_matches('"').to_string();
                CliAction::ValidatePack {
                    archive_path: path,
                    json,
                }
            }
        }
        Some("--import-pack") => {
            if positionals.len() != 1 {
                CliAction::Invalid {
                    message: "Usage: --import-pack <file.folderpack> [--json]".to_string(),
                    json,
                }
            } else {
                let path = positionals[0].trim().trim_matches('"').to_string();
                CliAction::ImportPack {
                    archive_path: path,
                    json,
                }
            }
        }
        Some("--list-packs") => {
            if !positionals.is_empty() {
                CliAction::Invalid {
                    message: "--list-packs does not accept positional arguments".to_string(),
                    json,
                }
            } else {
                CliAction::ListPacks { json }
            }
        }
        Some("--export-pack") => {
            if positionals.len() != 2 {
                CliAction::Invalid {
                    message: "Usage: --export-pack <collection-id-or-name> <out.folderpack> [--pack-name <name>] [--pack-author <author>] [--pack-license <lic>] [--pack-id <id>] [--pack-version <ver>] [--ack-license] [--json]".to_string(),
                    json,
                }
            } else {
                CliAction::ExportPack {
                    collection: positionals[0].trim().to_string(),
                    output_path: positionals[1].trim().trim_matches('"').to_string(),
                    pack_id: pack_id_opt,
                    pack_name: pack_name_opt,
                    author: pack_author_opt,
                    license: pack_license_opt,
                    version: pack_version_opt,
                    ack_license,
                    json,
                }
            }
        }
        Some("--uninstall-cleanup") => CliAction::UninstallCleanup,
        Some("--folder") => {
            if let Some(arg) = positionals.first() {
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
        Some(_) => unreachable!(),
        None => {
            if json || recursive {
                return CliAction::Invalid {
                    message: "Modifier flags require a command. Run --help for usage.".to_string(),
                    json,
                };
            }
            if positionals.len() == 1 {
                let norm = normalize_cli_folder_arg(&positionals[0]);
                if !norm.is_empty() && Path::new(&norm).is_dir() {
                    CliAction::OpenFolder(norm)
                } else {
                    CliAction::None
                }
            } else {
                CliAction::None
            }
        }
    }
}

fn outcome_from_batch(folder: &str, res: Result<BatchOperationResult, String>) -> CliFolderOutcome {
    match res {
        Ok(batch) => {
            let failed_zero = batch.status == "completed" && batch.failed == 0;
            let error = if failed_zero {
                None
            } else {
                Some(
                    batch
                        .error_summary
                        .or_else(|| batch.errors.first().cloned())
                        .unwrap_or_else(|| {
                            format!("Operation ended with status '{}'", batch.status)
                        }),
                )
            };
            CliFolderOutcome {
                folder: folder.to_string(),
                status: batch.status,
                succeeded: batch.succeeded,
                failed: batch.failed,
                skipped: batch.skipped,
                rolled_back: batch.rolled_back,
                operation_id: batch.operation_id,
                error,
            }
        }
        Err(err) => CliFolderOutcome {
            folder: folder.to_string(),
            status: "failed".to_string(),
            succeeded: 0,
            failed: 1,
            skipped: 0,
            rolled_back: 0,
            operation_id: String::new(),
            error: Some(err),
        },
    }
}

fn resolve_preset_ico_for_cli(
    store: &StorageStore,
    preset_query: &str,
) -> Result<(String, String), String> {
    let resolved = resolve_preset_color(preset_query)?;
    let preset_id = preset_id_from_name(&resolved.name);
    let menu_hint = store
        .paths
        .context_menu_dir()
        .join("icons")
        .join(format!("{preset_id}.ico"));
    let icon_path = ensure_color_icon_file_in_dir(
        &store.paths.icons_dir(),
        resolved.hue,
        resolved.saturation,
        resolved.lightness,
        Some(&menu_hint),
    )?;
    let design_json = color_design_json(resolved.hue, resolved.saturation, resolved.lightness);
    Ok((icon_path.to_string_lossy().into_owned(), design_json))
}

fn format_batch_output(
    action: &str,
    outcomes: Vec<CliFolderOutcome>,
    recursive: bool,
    portable: bool,
    json: bool,
) -> CliExecutionOutput {
    let succeeded_folders = outcomes.iter().filter(|o| o.error.is_none()).count();
    let failed_folders = outcomes.len().saturating_sub(succeeded_folders);
    let errs: Vec<String> = outcomes
        .iter()
        .filter_map(|o| o.error.as_ref().map(|e| format!("{}: {e}", o.folder)))
        .collect();
    let exit_code = if failed_folders == 0 { 0 } else { 1 };

    if json {
        let report = CliBatchReport {
            action: action.to_string(),
            recursive,
            portable,
            succeeded_folders,
            failed_folders,
            results: outcomes,
        };
        let stdout = serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".to_string());
        let stderr = if errs.is_empty() {
            String::new()
        } else {
            errs.join("; ")
        };
        return CliExecutionOutput {
            handled_headless: true,
            stdout,
            stderr,
            exit_code,
        };
    }

    let stdout = if succeeded_folders > 0 {
        format!(
            "{action} completed for {succeeded_folders}/{} folder(s).",
            outcomes.len()
        )
    } else {
        String::new()
    };
    let stderr = if errs.is_empty() {
        String::new()
    } else {
        format!("FolderPainter CLI error: {}", errs.join("; "))
    };
    CliExecutionOutput {
        handled_headless: true,
        stdout,
        stderr,
        exit_code,
    }
}

#[allow(clippy::too_many_arguments)]
fn run_apply_icon_path(
    store: &StorageStore,
    action_label: &str,
    icon_path: &str,
    folders: &[String],
    recursive: bool,
    portable: bool,
    json: bool,
    design_json: Option<&str>,
    source_icon_id: Option<&str>,
    cancel: &AtomicBool,
) -> CliExecutionOutput {
    if !Path::new(icon_path).is_file() {
        return CliExecutionOutput::error(
            format!("Icon file does not exist: {icon_path}"),
            1,
            json,
        );
    }
    let mut outcomes = Vec::with_capacity(folders.len());
    for folder_str in folders {
        let folder = Path::new(folder_str);
        let res = execute_tracked_apply_with_design_and_store(
            store,
            folder,
            icon_path,
            recursive,
            portable,
            design_json,
            source_icon_id,
            cancel,
            |_| Ok(()),
            |_, _, _| {},
        );
        outcomes.push(outcome_from_batch(folder_str, res));
    }
    format_batch_output(action_label, outcomes, recursive, portable, json)
}

fn run_restore_folders(
    store: &StorageStore,
    folders: &[String],
    recursive: bool,
    json: bool,
    cancel: &AtomicBool,
) -> CliExecutionOutput {
    let mut outcomes = Vec::with_capacity(folders.len());
    for folder_str in folders {
        let folder = Path::new(folder_str);
        let res = execute_tracked_restore_with_store(
            store,
            folder,
            recursive,
            cancel,
            |_| Ok(()),
            |_, _, _| {},
        );
        outcomes.push(outcome_from_batch(folder_str, res));
    }
    format_batch_output("restore", outcomes, recursive, false, json)
}

fn materialize_cli_imported_ico(
    store: &StorageStore,
    source_path: &Path,
) -> Result<PathBuf, String> {
    let raw = read_validated_import_bytes(source_path)?;
    let prepared = prepare_local_icon_payload_from_bytes(&raw)?;
    let ico_hash = sha256_hex(&prepared.ico_bytes);
    let icons_dir = store.paths.icons_dir();
    fs::create_dir_all(&icons_dir)
        .map_err(|e| format!("Failed creating durable icon storage dir: {e}"))?;
    let target = icons_dir.join(format!("cli_import_{}.ico", &ico_hash[..16]));
    if !target.exists() {
        fs::write(&target, &prepared.ico_bytes)
            .map_err(|e| format!("Failed writing durable icon file {}: {e}", target.display()))?;
    }
    Ok(target)
}

pub fn help_text() -> String {
    let version = env!("CARGO_PKG_VERSION");
    [
        format!("FolderPainter {version} - Windows Folder Icon Utility & Automation CLI"),
        String::new(),
        "USAGE:".to_string(),
        "  folderpainter-cli.exe <command> [options]".to_string(),
        "  FolderPainter.exe <command> [options]".to_string(),
        String::new(),
        "COMMANDS:".to_string(),
        "  --apply-icon <icon-id> <folder...>       Apply a saved My Library icon by stable ID".to_string(),
        "  --apply-file <file> <folder...>          Validate/convert an .ico/.png/.jpg/.webp/.bmp file and apply".to_string(),
        "  --apply-preset <preset> <folder...>      Apply a built-in color preset (e.g. blue, crimson_red)".to_string(),
        "  --restore <folder...>                    Restore default Windows icon(s)".to_string(),
        "  --list-icons                             List icons saved in My Library".to_string(),
        "  --list-favorites                         List favorited My Library icons".to_string(),
        "  --list-collections                       List user collections".to_string(),
        "  --get-current-icon <folder>              Inspect current desktop.ini icon assignment".to_string(),
        "  --import-folder [folder]                 Launch GUI directly into My Library importer".to_string(),
        "  --validate-pack <pack.folderpack>        Validate a .folderpack archive and manifest".to_string(),
        "  --import-pack <pack.folderpack>          Validate and install a .folderpack archive".to_string(),
        "  --list-packs                             List installed icon packs".to_string(),
        "  --export-pack <col> <out.folderpack>     Export a library collection as .folderpack".to_string(),
        "  --folder <folder>                        Open GUI focused on <folder>".to_string(),
        "  --help, -h                               Show this help text".to_string(),
        "  --version, -V                            Print application version".to_string(),
        String::new(),
        "OPTIONS:".to_string(),
        "  --recursive, -r                          Apply or restore recursively across safe subfolders".to_string(),
        "  --portable                               Store folder-local .folderpainter.ico with relative desktop.ini path".to_string(),
        "  --json                                   Emit structured machine-readable JSON output".to_string(),
        String::new(),
        "EXIT CODES:".to_string(),
        "  0  All folders/commands succeeded".to_string(),
        "  1  Operational failure or partial multi-folder failure".to_string(),
        "  2  Invalid arguments or unknown option".to_string(),
    ]
    .join("\n")
}

const CLI_WRITER_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

#[derive(Clone, Copy, PartialEq, Eq)]
enum ProfileUse {
    Read,
    LibraryWrite,
    FolderWrite,
    InstallerHook,
}

impl ProfileUse {
    fn needs_writer(self) -> bool {
        matches!(self, Self::LibraryWrite | Self::FolderWrite)
    }
}

fn profile_use(action: &CliAction) -> ProfileUse {
    match action {
        CliAction::ApplyIcon { .. }
        | CliAction::ApplyFile { .. }
        | CliAction::ApplyPreset { .. }
        | CliAction::ApplyFavorite { .. }
        | CliAction::ContextApply { .. }
        | CliAction::ContextRestore { .. }
        | CliAction::Restore { .. } => ProfileUse::FolderWrite,
        CliAction::ImportPack { .. } | CliAction::ExportPack { .. } => ProfileUse::LibraryWrite,
        // Installer hooks use a separate admitted path and registry contract.
        CliAction::ContextRegisterClassic | CliAction::UninstallCleanup => {
            ProfileUse::InstallerHook
        }
        CliAction::None
        | CliAction::OpenFolder(_)
        | CliAction::ImportFolder { .. }
        | CliAction::ListFavorites
        | CliAction::ListFavoritesJson
        | CliAction::ListIcons { .. }
        | CliAction::ListCollections { .. }
        | CliAction::GetCurrentIcon { .. }
        | CliAction::ValidatePack { .. }
        | CliAction::ListPacks { .. }
        | CliAction::Help
        | CliAction::Version { .. }
        | CliAction::Invalid { .. } => ProfileUse::Read,
    }
}

fn cli_json(action: &CliAction) -> bool {
    match action {
        CliAction::ApplyIcon { json, .. }
        | CliAction::ApplyFile { json, .. }
        | CliAction::ApplyPreset { json, .. }
        | CliAction::Restore { json, .. }
        | CliAction::ListIcons { json }
        | CliAction::ListCollections { json }
        | CliAction::GetCurrentIcon { json, .. }
        | CliAction::ValidatePack { json, .. }
        | CliAction::ImportPack { json, .. }
        | CliAction::ListPacks { json }
        | CliAction::ExportPack { json, .. }
        | CliAction::Version { json }
        | CliAction::Invalid { json, .. } => *json,
        CliAction::ListFavoritesJson => true,
        _ => false,
    }
}

/// Only synchronous CLI callers wait. Do not dispatch this from the GPUI thread.
fn wait_for_profile_writer(root: &Path) -> Result<ProfileWriter, String> {
    use std::time::{Duration, Instant};
    let start = Instant::now();
    loop {
        if let Some(guard) = ProfileWriter::try_acquire(root)? {
            return Ok(guard);
        }
        let remaining = CLI_WRITER_WAIT.saturating_sub(start.elapsed());
        if remaining.is_zero() {
            return Err("Another change is in progress. Wait for it to finish.".into());
        }
        std::thread::sleep(remaining.min(Duration::from_millis(25)));
    }
}

pub fn execute_cli_with_store(action: &CliAction, store: &StorageStore) -> CliExecutionOutput {
    let profile_use = profile_use(action);
    let _writer = if profile_use.needs_writer() {
        match wait_for_profile_writer(&store.paths.data_root) {
            Ok(writer) => Some(writer),
            Err(err) => return CliExecutionOutput::error(err, 1, cli_json(action)),
        }
    } else {
        None
    };
    execute_cli_after_profile_check(action, store, profile_use)
}

fn execute_cli_after_profile_check(
    action: &CliAction,
    store: &StorageStore,
    profile_use: ProfileUse,
) -> CliExecutionOutput {
    if profile_use == ProfileUse::FolderWrite {
        match store.list_interrupted_operations() {
            Ok(items) if items.is_empty() => {}
            Ok(_) => {
                return CliExecutionOutput::error(
                    "Check History for an interrupted operation before changing more folders."
                        .into(),
                    1,
                    cli_json(action),
                );
            }
            Err(err) => return CliExecutionOutput::error(err, 1, cli_json(action)),
        }
    }
    let cancel = AtomicBool::new(false);
    match action {
        CliAction::None | CliAction::OpenFolder(_) | CliAction::ImportFolder { .. } => {
            CliExecutionOutput::gui_passthrough()
        }
        CliAction::Invalid { message, json } => {
            CliExecutionOutput::error(message.clone(), 2, *json)
        }
        CliAction::Help => CliExecutionOutput::ok(help_text()),
        CliAction::Version { json } => {
            let version = env!("CARGO_PKG_VERSION");
            if *json {
                CliExecutionOutput::ok(
                    serde_json::json!({ "name": "FolderPainter", "version": version }).to_string(),
                )
            } else {
                CliExecutionOutput::ok(format!("FolderPainter {version}"))
            }
        }
        CliAction::ListIcons { json } => {
            let icons = match store.query_library_icons(&LibraryQuery {
                sort_by: Some("name".to_string()),
                ..Default::default()
            }) {
                Ok(list) => list,
                Err(e) => return CliExecutionOutput::error(e, 1, *json),
            };
            if *json {
                let summaries: Vec<CliIconSummary> = icons
                    .into_iter()
                    .map(|icon| {
                        let asset_exists = Path::new(&icon.file_path).is_file();
                        CliIconSummary {
                            id: icon.id,
                            display_name: icon.display_name,
                            source_type: icon.source_type,
                            provider_id: icon.provider_id,
                            is_favorite: icon.is_favorite,
                            pinned_order: icon.pinned_order,
                            file_path: icon.file_path,
                            asset_exists,
                            variant_count: icon.variant_count,
                            max_dimension: icon.max_dimension,
                            use_count: icon.use_count,
                            collection_ids: icon.collection_ids,
                        }
                    })
                    .collect();
                let out =
                    serde_json::to_string_pretty(&summaries).unwrap_or_else(|_| "[]".to_string());
                CliExecutionOutput::ok(out)
            } else {
                let lines: Vec<String> = icons
                    .into_iter()
                    .map(|i| {
                        let fav = if i.is_favorite { "fav" } else { "-" };
                        format!("{}\t{}\t{}\t{}", i.id, i.display_name, fav, i.file_path)
                    })
                    .collect();
                CliExecutionOutput::ok(lines.join("\n"))
            }
        }
        CliAction::ListFavorites => {
            let favorites = match store.query_library_icons(&LibraryQuery {
                favorites_only: true,
                sort_by: Some("name".to_string()),
                ..Default::default()
            }) {
                Ok(list) => list,
                Err(e) => return CliExecutionOutput::error(e, 1, false),
            };
            let lines: Vec<String> = favorites
                .into_iter()
                .map(|icon| format!("{}\t{}\t{}", icon.id, icon.display_name, icon.file_path))
                .collect();
            CliExecutionOutput::ok(lines.join("\n"))
        }
        CliAction::ListFavoritesJson => {
            let favorites = match store.query_library_icons(&LibraryQuery {
                favorites_only: true,
                sort_by: Some("name".to_string()),
                ..Default::default()
            }) {
                Ok(list) => list,
                Err(e) => return CliExecutionOutput::error(e, 1, true),
            };
            let summaries: Vec<CliIconSummary> = favorites
                .into_iter()
                .map(|icon| {
                    let asset_exists = Path::new(&icon.file_path).is_file();
                    CliIconSummary {
                        id: icon.id,
                        display_name: icon.display_name,
                        source_type: icon.source_type,
                        provider_id: icon.provider_id,
                        is_favorite: icon.is_favorite,
                        pinned_order: icon.pinned_order,
                        file_path: icon.file_path,
                        asset_exists,
                        variant_count: icon.variant_count,
                        max_dimension: icon.max_dimension,
                        use_count: icon.use_count,
                        collection_ids: icon.collection_ids,
                    }
                })
                .collect();
            let out = serde_json::to_string_pretty(&summaries).unwrap_or_else(|_| "[]".to_string());
            CliExecutionOutput::ok(out)
        }
        CliAction::ListCollections { json } => {
            let cols = match store.list_collections() {
                Ok(list) => list,
                Err(e) => return CliExecutionOutput::error(e, 1, *json),
            };
            if *json {
                let out = serde_json::to_string_pretty(&cols).unwrap_or_else(|_| "[]".to_string());
                CliExecutionOutput::ok(out)
            } else {
                let lines: Vec<String> = cols
                    .into_iter()
                    .map(|c| format!("{}\t{}\t{}", c.id, c.name, c.icon_count))
                    .collect();
                CliExecutionOutput::ok(lines.join("\n"))
            }
        }
        CliAction::GetCurrentIcon { folder, json } => {
            let folder_path = Path::new(folder);
            if !folder_path.exists() || !folder_path.is_dir() {
                return CliExecutionOutput::error(
                    format!("Folder does not exist: {folder}"),
                    1,
                    *json,
                );
            }
            let spec = match read_icon_spec(folder_path) {
                Ok(s) => s,
                Err(e) => return CliExecutionOutput::error(e.to_string(), 1, *json),
            };
            if *json {
                let info = if let Some(s) = spec {
                    let (resolved, idx) = resolve_icon_reference(folder_path, &s.raw_value);
                    CliCurrentIconInfo {
                        folder: folder.clone(),
                        has_custom_icon: true,
                        icon_resource: Some(s.raw_value),
                        icon_index: Some(s.index.unwrap_or(idx)),
                        resolved_exists: resolved.exists(),
                        resolved_path: Some(resolved.to_string_lossy().into_owned()),
                    }
                } else {
                    CliCurrentIconInfo {
                        folder: folder.clone(),
                        has_custom_icon: false,
                        icon_resource: None,
                        icon_index: None,
                        resolved_path: None,
                        resolved_exists: false,
                    }
                };
                let out = serde_json::to_string_pretty(&info).unwrap_or_else(|_| "{}".to_string());
                CliExecutionOutput::ok(out)
            } else if let Some(s) = spec {
                CliExecutionOutput::ok(s.raw_value)
            } else {
                CliExecutionOutput::ok("(default)".to_string())
            }
        }
        CliAction::ApplyIcon {
            icon_id,
            folders,
            recursive,
            portable,
            json,
        } => {
            let lookup_id = icon_id
                .strip_prefix("lib:")
                .or_else(|| icon_id.strip_prefix("lib_"))
                .unwrap_or(icon_id);
            let icon = match store.get_library_icon(lookup_id) {
                Ok(Some(found)) => found,
                Ok(None) => {
                    return CliExecutionOutput::error(
                        format!("Unknown library icon ID: {lookup_id}"),
                        1,
                        *json,
                    );
                }
                Err(e) => return CliExecutionOutput::error(e, 1, *json),
            };
            run_apply_icon_path(
                store,
                "apply-icon",
                &icon.file_path,
                folders,
                *recursive,
                *portable,
                *json,
                icon.design_json.as_deref(),
                Some(&icon.id),
                &cancel,
            )
        }
        CliAction::ApplyFile {
            file_path,
            folders,
            recursive,
            portable,
            json,
        } => {
            let durable_ico = match materialize_cli_imported_ico(store, Path::new(file_path)) {
                Ok(p) => p,
                Err(e) => return CliExecutionOutput::error(e, 1, *json),
            };
            run_apply_icon_path(
                store,
                "apply-file",
                &durable_ico.to_string_lossy(),
                folders,
                *recursive,
                *portable,
                *json,
                None,
                None,
                &cancel,
            )
        }
        CliAction::ApplyPreset {
            preset,
            folders,
            recursive,
            portable,
            json,
        } => {
            let (icon_path, preset_design_json) = match resolve_preset_ico_for_cli(store, preset) {
                Ok(p) => p,
                Err(e) => return CliExecutionOutput::error(e, 1, *json),
            };
            run_apply_icon_path(
                store,
                "apply-preset",
                &icon_path,
                folders,
                *recursive,
                *portable,
                *json,
                Some(&preset_design_json),
                None,
                &cancel,
            )
        }
        CliAction::Restore {
            folders,
            recursive,
            json,
        } => run_restore_folders(store, folders, *recursive, *json, &cancel),
        CliAction::ContextApply { preset_id, folders } => {
            if let Some(icon_id) = preset_id
                .strip_prefix("lib:")
                .or_else(|| preset_id.strip_prefix("lib_"))
            {
                let icon = match store.get_library_icon(icon_id) {
                    Ok(Some(found)) => found,
                    Ok(None) => {
                        return CliExecutionOutput::error(
                            format!("Unknown library icon id: {icon_id}"),
                            1,
                            false,
                        );
                    }
                    Err(e) => return CliExecutionOutput::error(e, 1, false),
                };
                return run_apply_icon_path(
                    store,
                    "context-apply",
                    &icon.file_path,
                    folders,
                    false,
                    false,
                    false,
                    icon.design_json.as_deref(),
                    Some(&icon.id),
                    &cancel,
                );
            }

            let (icon_path, preset_design_json) = match resolve_preset_ico_for_cli(store, preset_id)
            {
                Ok(p) => p,
                Err(e) => return CliExecutionOutput::error(e, 1, false),
            };
            run_apply_icon_path(
                store,
                "context-apply",
                &icon_path,
                folders,
                false,
                false,
                false,
                Some(&preset_design_json),
                None,
                &cancel,
            )
        }
        CliAction::ApplyFavorite { query, folders } => {
            let favorites = match store.query_library_icons(&LibraryQuery {
                favorites_only: true,
                ..Default::default()
            }) {
                Ok(list) => list,
                Err(e) => return CliExecutionOutput::error(e, 1, false),
            };
            let matches: Vec<_> = favorites
                .into_iter()
                .filter(|icon| icon.id == *query || icon.display_name.eq_ignore_ascii_case(query))
                .collect();
            let icon = match matches.len() {
                0 => {
                    return CliExecutionOutput::error(
                        format!("No favorite icon matches '{query}'"),
                        1,
                        false,
                    );
                }
                1 => &matches[0],
                _ => {
                    return CliExecutionOutput::error(
                        format!(
                            "Multiple favorite icons match '{query}'; pass exact icon ID instead"
                        ),
                        1,
                        false,
                    );
                }
            };
            run_apply_icon_path(
                store,
                "apply-favorite",
                &icon.file_path,
                folders,
                false,
                false,
                false,
                icon.design_json.as_deref(),
                Some(&icon.id),
                &cancel,
            )
        }
        CliAction::ContextRestore { folders } => {
            run_restore_folders(store, folders, false, false, &cancel)
        }
        CliAction::ContextRegisterClassic => match register_classic_cli_if_allowed() {
            Ok(()) => CliExecutionOutput::ok("Classic context menu synchronized.".to_string()),
            Err(e) => CliExecutionOutput::error(e, 1, false),
        },
        CliAction::UninstallCleanup => match uninstall_cleanup_cli() {
            Ok(()) => CliExecutionOutput::ok("Context menu registrations cleaned up.".to_string()),
            Err(e) => CliExecutionOutput::error(e, 1, false),
        },
        CliAction::ValidatePack { archive_path, json } => {
            let preview = match preview_pack_file_with_store(store, Path::new(archive_path)) {
                Ok(p) => p,
                Err(e) => return CliExecutionOutput::error(e, 1, *json),
            };
            if *json {
                let out =
                    serde_json::to_string_pretty(&preview).unwrap_or_else(|_| "{}".to_string());
                CliExecutionOutput::ok(out)
            } else {
                CliExecutionOutput::ok(format!(
                    "VALID pack '{}' v{} ({}) - {} icon(s), license {}, {} warnings",
                    preview.manifest.name,
                    preview.manifest.version,
                    preview.manifest.id,
                    preview.icon_count,
                    preview.manifest.license.id,
                    preview.warnings.len()
                ))
            }
        }
        CliAction::ImportPack { archive_path, json } => {
            let path = Path::new(archive_path);
            let bytes = match fs::read(path) {
                Ok(b) => b,
                Err(e) => {
                    return CliExecutionOutput::error(
                        format!("Failed reading {}: {e}", path.display()),
                        1,
                        *json,
                    );
                }
            };
            let report = match install_pack_bytes_with_store(
                store,
                &bytes,
                &PackInstallOptions {
                    archive_path: archive_path.clone(),
                    destination_mode: "pack_collections".to_string(),
                    target_collection_id: None,
                    conflict_strategy: "update".to_string(),
                    skip_duplicates: true,
                    mark_favorites: false,
                },
                "file_import",
                None,
                false,
                &cancel,
                |_, _, _| {},
            ) {
                Ok(r) => r,
                Err(e) => return CliExecutionOutput::error(e, 1, *json),
            };
            if *json {
                let out =
                    serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".to_string());
                CliExecutionOutput::ok(out)
            } else {
                CliExecutionOutput::ok(format!(
                    "Pack '{}' v{} {}: {} imported, {} updated, {} skipped.",
                    report.pack_id,
                    report.version,
                    report.status,
                    report.imported_count,
                    report.updated_count,
                    report.skipped_count
                ))
            }
        }
        CliAction::ListPacks { json } => {
            let packs = match list_installed_packs_with_store(store) {
                Ok(list) => list,
                Err(e) => return CliExecutionOutput::error(e, 1, *json),
            };
            if *json {
                let out = serde_json::to_string_pretty(&packs).unwrap_or_else(|_| "[]".to_string());
                CliExecutionOutput::ok(out)
            } else {
                let lines: Vec<String> = packs
                    .into_iter()
                    .map(|p| {
                        format!(
                            "{}\t{}\t{}\t{}\ticons={}\tenabled={}",
                            p.pack_id,
                            p.version,
                            p.name,
                            p.license_id,
                            p.installed_icon_count,
                            p.enabled
                        )
                    })
                    .collect();
                CliExecutionOutput::ok(lines.join("\n"))
            }
        }
        CliAction::ExportPack {
            collection,
            output_path,
            pack_id,
            pack_name,
            author,
            license,
            version,
            ack_license,
            json,
        } => {
            let cols = match store.list_collections() {
                Ok(c) => c,
                Err(e) => return CliExecutionOutput::error(e, 1, *json),
            };
            let resolved_col = cols
                .iter()
                .find(|c| c.id == *collection || c.name.eq_ignore_ascii_case(collection));
            let Some(col) = resolved_col else {
                return CliExecutionOutput::error(
                    format!("Unknown collection '{collection}'"),
                    1,
                    *json,
                );
            };
            let name = pack_name.clone().unwrap_or_else(|| col.name.clone());
            let pid = pack_id.clone().unwrap_or_else(|| sanitize_slug(&name));
            let auth = author
                .clone()
                .unwrap_or_else(|| "FolderPainter User".to_string());
            let lic = license
                .clone()
                .unwrap_or_else(|| "All Rights Reserved".to_string());
            let ver = version.clone().unwrap_or_else(|| "1.0.0".to_string());
            let report = match export_pack_with_store(
                store,
                &PackExportOptions {
                    collection_id: Some(col.id.clone()),
                    icon_ids: Vec::new(),
                    include_entire_library: false,
                    output_path: output_path.clone(),
                    pack_id: pid,
                    name,
                    description: col.description.clone().unwrap_or_default(),
                    version: ver,
                    author_name: auth.clone(),
                    author_url: None,
                    license_id: lic.clone(),
                    attribution: format!("{lic} ({auth})"),
                    homepage: None,
                    tags: Vec::new(),
                    acknowledge_license_responsibility: *ack_license,
                },
            ) {
                Ok(r) => r,
                Err(e) => return CliExecutionOutput::error(e, 1, *json),
            };
            if *json {
                let out =
                    serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".to_string());
                CliExecutionOutput::ok(out)
            } else {
                CliExecutionOutput::ok(format!(
                    "Exported pack '{}' v{} ({} icons, {} bytes) -> {}",
                    report.pack_id,
                    report.version,
                    report.icon_count,
                    report.byte_size,
                    report.output_path
                ))
            }
        }
    }
}

pub fn execute_headless_action_with_store(
    action: &CliAction,
    store: &StorageStore,
) -> Result<bool, String> {
    let out = execute_cli_with_store(action, store);
    if !out.handled_headless {
        return Ok(false);
    }
    if out.exit_code == 0 {
        if !out.stdout.is_empty() {
            println!("{}", out.stdout);
        }
        Ok(true)
    } else {
        Err(if out.stderr.is_empty() {
            "Command failed".to_string()
        } else {
            out.stderr
        })
    }
}

#[cfg(windows)]
pub fn attach_parent_console_if_needed() {
    use windows::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows::Win32::System::Console::{
        ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE,
    };
    unsafe {
        let out_missing = GetStdHandle(STD_OUTPUT_HANDLE)
            .map(|h| h.is_invalid() || h == INVALID_HANDLE_VALUE || h.0.is_null())
            .unwrap_or(true);
        let err_missing = GetStdHandle(STD_ERROR_HANDLE)
            .map(|h| h.is_invalid() || h == INVALID_HANDLE_VALUE || h.0.is_null())
            .unwrap_or(true);
        if out_missing && err_missing {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

#[cfg(not(windows))]
pub fn attach_parent_console_if_needed() {}

/// Native dispatch calls this only after profile admission. Never resolve an
/// ambient path again or fall back to a different profile on failure.
pub fn execute_cli_for_admitted_profile(action: &CliAction, paths: AppPaths) -> CliExecutionOutput {
    if matches!(
        action,
        CliAction::ContextRegisterClassic | CliAction::UninstallCleanup
    ) {
        return CliExecutionOutput::error(
            "Installer hooks require the native installer dispatcher.".into(),
            2,
            false,
        );
    }
    execute_cli_from_profile(action, paths, true)
}

fn execute_cli_from_profile(
    action: &CliAction,
    paths: AppPaths,
    strict_migration: bool,
) -> CliExecutionOutput {
    // Opening can initialize SQLite and portable settings even for nominally
    // read-only commands. Claim the lease before that bootstrap.
    let _writer = match wait_for_profile_writer(&paths.data_root) {
        Ok(writer) => writer,
        Err(err) => return CliExecutionOutput::error(err, 1, cli_json(action)),
    };
    let store = match StorageStore::open(paths) {
        Ok(store) => store,
        Err(err) => return CliExecutionOutput::error(err, 1, cli_json(action)),
    };
    let migration = store
        .migrate_legacy_history()
        .and_then(|_| store.get_meta("last_migration_error"));
    let warning = match migration {
        Ok(warning) => warning.filter(|w| !w.trim().is_empty()),
        Err(err) => Some(err),
    };
    if let Some(warning) = warning {
        if strict_migration {
            return CliExecutionOutput::error(
                format!("Resolve the profile migration before continuing: {warning}"),
                1,
                cli_json(action),
            );
        }
        eprintln!("FolderPainter storage warning: {warning}");
    }
    execute_cli_after_profile_check(action, &store, profile_use(action))
}

pub fn execute_cli_from_env(action: &CliAction) -> CliExecutionOutput {
    if profile_use(action).needs_writer() {
        // Claim before bootstrap; do not write into an implicit fallback.
        let paths = match AppPaths::default_local() {
            Ok(paths) => paths,
            Err(err) => return CliExecutionOutput::error(err, 1, cli_json(action)),
        };
        return execute_cli_from_profile(action, paths, false);
    }

    match action {
        CliAction::None | CliAction::OpenFolder(_) | CliAction::ImportFolder { .. } => {
            CliExecutionOutput::gui_passthrough()
        }
        CliAction::Help => CliExecutionOutput::ok(help_text()),
        CliAction::Version { json } => {
            let version = env!("CARGO_PKG_VERSION");
            if *json {
                CliExecutionOutput::ok(
                    serde_json::json!({ "name": "FolderPainter", "version": version }).to_string(),
                )
            } else {
                CliExecutionOutput::ok(format!("FolderPainter {version}"))
            }
        }
        CliAction::Invalid { message, json } => {
            CliExecutionOutput::error(message.clone(), 2, *json)
        }
        CliAction::ContextRegisterClassic | CliAction::UninstallCleanup => {
            let paths = match AppPaths::default_local() {
                Ok(p) => p,
                Err(e) => return CliExecutionOutput::error(e, 1, false),
            };
            let temp_store = match StorageStore::open(paths) {
                Ok(s) => s,
                Err(e) => return CliExecutionOutput::error(e, 1, false),
            };
            execute_cli_with_store(action, &temp_store)
        }
        _ => {
            let service = StorageService::open_default();
            if let Some(ref w) = service.startup_warning {
                eprintln!("FolderPainter storage warning: {w}");
            }
            execute_cli_with_store(action, &service.store)
        }
    }
}

pub fn run_gui_headless_dispatch(action: &CliAction) -> Option<i32> {
    let out = execute_cli_from_env(action);
    if !out.handled_headless {
        return None;
    }
    attach_parent_console_if_needed();
    if !out.stdout.is_empty() {
        println!("{}", out.stdout);
    }
    if !out.stderr.is_empty() {
        eprintln!("{}", out.stderr);
    }
    Some(out.exit_code)
}

pub fn run_dedicated_cli(args: &[String]) -> i32 {
    if args.len() <= 1 {
        println!("{}", help_text());
        return 0;
    }
    let action = parse_cli_args(args);
    match &action {
        CliAction::OpenFolder(_) | CliAction::ImportFolder { .. } | CliAction::None => {
            eprintln!(
                "This subcommand opens the GUI window. Invoke FolderPainter.exe directly or run --help for headless commands."
            );
            2
        }
        _ => {
            let out = execute_cli_from_env(&action);
            if !out.stdout.is_empty() {
                println!("{}", out.stdout);
            }
            if !out.stderr.is_empty() {
                eprintln!("{}", out.stderr);
            }
            out.exit_code
        }
    }
}

pub fn execute_headless_action(action: &CliAction) -> Result<bool, String> {
    let out = execute_cli_from_env(action);
    if !out.handled_headless {
        return Ok(false);
    }
    if out.exit_code == 0 {
        if !out.stdout.is_empty() {
            println!("{}", out.stdout);
        }
        Ok(true)
    } else {
        Err(if out.stderr.is_empty() {
            "Command failed".to_string()
        } else {
            out.stderr
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::folder_icon::get_current_icon;
    use crate::commands::undo::{execute_tracked_apply_with_store, execute_undo_op_with_store};

    #[test]
    fn test_profile_writer_contention_blocks_cli_mutation_but_not_reads() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
        let store = StorageStore::open(paths.clone()).unwrap();
        let folder = tmp.path().join("paint-target");
        fs::create_dir(&folder).unwrap();
        let held_by_another_writer =
            fs::File::create(paths.data_root.join(".folderpainter-writer.lock")).unwrap();
        held_by_another_writer.try_lock().unwrap();
        let write = CliAction::ApplyPreset {
            preset: "crimson_red".into(),
            folders: vec![folder.to_str().unwrap().into()],
            recursive: false,
            portable: false,
            json: true,
        };

        let read = execute_cli_with_store(&CliAction::ListIcons { json: true }, &store);
        assert_eq!(read.exit_code, 0, "{}", read.stderr);
        let blocked = execute_cli_with_store(&write, &store);
        assert_eq!(blocked.exit_code, 1, "{blocked:?}");
        let json: serde_json::Value = serde_json::from_str(&blocked.stderr).unwrap();
        assert_eq!(json["ok"], false);
        assert!(!folder.join("desktop.ini").exists());
        assert_eq!(fs::read_dir(paths.icons_dir()).unwrap().count(), 0);
        assert!(store.list_interrupted_operations().unwrap().is_empty());

        drop(held_by_another_writer);
        let allowed = execute_cli_with_store(&write, &store);
        assert_eq!(allowed.exit_code, 0, "{}", allowed.stderr);
        assert!(folder.join("desktop.ini").is_file());
    }

    #[test]
    fn test_profile_writer_cli_refuses_new_write_when_a_journal_needs_review() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
        let store = StorageStore::open(paths.clone()).unwrap();
        let folder = tmp.path().join("paint-target");
        fs::create_dir(&folder).unwrap();
        store
            .begin_operation(
                "apply",
                folder.to_str().unwrap(),
                "fixture",
                None,
                false,
                None,
                &[],
            )
            .unwrap();

        let result = execute_cli_with_store(
            &CliAction::ApplyPreset {
                preset: "crimson_red".into(),
                folders: vec![folder.to_str().unwrap().into()],
                recursive: false,
                portable: false,
                json: true,
            },
            &store,
        );
        assert_eq!(result.exit_code, 1, "{result:?}");
        let json: serde_json::Value = serde_json::from_str(&result.stderr).unwrap();
        assert!(json["error"].as_str().unwrap().contains("interrupted"));
        assert!(!folder.join("desktop.ini").exists());
        assert_eq!(fs::read_dir(paths.icons_dir()).unwrap().count(), 0);
        assert_eq!(store.list_interrupted_operations().unwrap().len(), 1);
    }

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
    fn test_parse_cli_args_portable_launches_gui() {
        assert_eq!(parse_cli_args(["fp.exe", "--portable"]), CliAction::None);

        let dir = std::env::temp_dir();
        let dir_str = dir.to_string_lossy().to_string();
        let expected = normalize_cli_folder_arg(&dir_str);
        assert_eq!(
            parse_cli_args(["fp.exe", "--portable", &dir_str]),
            CliAction::OpenFolder(expected)
        );
    }

    #[test]
    fn test_execute_headless_apply_and_restore_modifies_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let target_dir = tmp.path().join("CliFolder");
        std::fs::create_dir_all(&target_dir).unwrap();
        let dir_str = target_dir.to_string_lossy().to_string();

        let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
        let cli_store = StorageStore::open(paths.clone()).unwrap();

        let icon_file = tmp.path().join("cli_test.ico");
        std::fs::write(&icon_file, b"ico").unwrap();

        // Direct apply via shared SQLite store verifies CLI <-> GUI DB consistency
        let apply_res = execute_tracked_apply_with_store(
            &cli_store,
            &target_dir,
            icon_file.to_str().unwrap(),
            false,
            &AtomicBool::new(false),
            |_| Ok(()),
            |_, _, _| {},
        )
        .unwrap();
        assert_eq!(apply_res.status, "completed");
        assert!(get_current_icon(dir_str.clone()).unwrap().is_some());

        // Separate StorageStore handle (simulating GUI reading SQLite WAL) sees CLI op and can undo it
        let gui_store = StorageStore::open(paths).unwrap();
        assert_eq!(gui_store.list_operations_by_stack("undo").unwrap().len(), 1);
        let undo_res = execute_undo_op_with_store(&gui_store, None, false).unwrap();
        assert_eq!(undo_res.status, "completed");
        assert_eq!(get_current_icon(dir_str.clone()).unwrap(), None);

        // Missing folder error must surface cleanly instead of silently succeeding
        let missing = tmp.path().join("MissingDir");
        let missing_err = execute_headless_action_with_store(
            &CliAction::ContextRestore {
                folders: vec![missing.to_string_lossy().into_owned()],
            },
            &cli_store,
        );
        assert!(missing_err.is_err());

        // Headless apply & restore on existing temp dir via store works end-to-end
        let applied = execute_headless_action_with_store(
            &CliAction::ContextApply {
                preset_id: "crimson_red".to_string(),
                folders: vec![dir_str.clone()],
            },
            &cli_store,
        )
        .unwrap();
        assert!(applied);
        assert!(get_current_icon(dir_str.clone()).unwrap().is_some());

        let restored = execute_headless_action_with_store(
            &CliAction::ContextRestore {
                folders: vec![dir_str.clone()],
            },
            &cli_store,
        )
        .unwrap();
        assert!(restored);
        assert_eq!(get_current_icon(dir_str).unwrap(), None);
    }

    #[test]
    fn test_cli_library_apply_and_favorites_usage_tracking() {
        use crate::storage::library::SaveIconInput;

        let list_favs = parse_cli_args(["fp.exe", "--list-favorites"]);
        assert_eq!(list_favs, CliAction::ListFavorites);

        let apply_fav = parse_cli_args(["fp.exe", "--apply-favorite", "Ruby Folder", r"C:\Work\"]);
        assert_eq!(
            apply_fav,
            CliAction::ApplyFavorite {
                query: "Ruby Folder".to_string(),
                folders: vec![r"C:\Work".to_string()],
            }
        );

        let tmp = tempfile::tempdir().unwrap();
        let folder1 = tmp.path().join("CliPinTarget");
        let folder2 = tmp.path().join("CliFavTarget");
        std::fs::create_dir_all(&folder1).unwrap();
        std::fs::create_dir_all(&folder2).unwrap();

        let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
        let store = StorageStore::open(paths).unwrap();
        let saved = store
            .save_icon_to_library(SaveIconInput {
                display_name: "Ruby Folder".to_string(),
                ico_bytes: b"\x00\x00\x01\x00\x01\x00demo-ico-payload".to_vec(),
                legacy_preserved_path: None,
                source_type: "imported_ico".to_string(),
                provider_id: "local-library".to_string(),
                source_sha256: None,
                original_filename: Some("ruby.ico".to_string()),
                attribution: None,
                preview_data_url: None,
                variant_count: 1,
                max_dimension: 16,
                preserved_original_ico: true,
                source_format: "ico".to_string(),
                collection_id: None,
                skip_if_duplicate: false,
                design_json: None,
            })
            .unwrap();

        // Pin without favoriting: favorites and Explorer pins stay independent
        store.set_icon_pinned(&saved.icon.id, true).unwrap();

        // --apply-favorite must reject non-favorite icon
        let non_fav_err = execute_headless_action_with_store(
            &CliAction::ApplyFavorite {
                query: "Ruby Folder".to_string(),
                folders: vec![folder2.to_string_lossy().into_owned()],
            },
            &store,
        );
        assert!(non_fav_err.is_err());

        // --context-apply lib_<id> applies pinned library icon and records usage
        let ok_pinned = execute_headless_action_with_store(
            &CliAction::ContextApply {
                preset_id: format!("lib_{}", saved.icon.id),
                folders: vec![folder1.to_string_lossy().into_owned()],
            },
            &store,
        )
        .unwrap();
        assert!(ok_pinned);
        assert!(
            get_current_icon(folder1.to_string_lossy().into_owned())
                .unwrap()
                .is_some()
        );

        let after_pin = store.get_library_icon(&saved.icon.id).unwrap().unwrap();
        assert_eq!(after_pin.use_count, 1);
        assert!(after_pin.pinned_order.is_some());
        assert!(!after_pin.is_favorite);

        // Favorite icon and apply via --apply-favorite
        store
            .set_icons_favorite(std::slice::from_ref(&saved.icon.id), true)
            .unwrap();
        let ok_fav = execute_headless_action_with_store(
            &CliAction::ApplyFavorite {
                query: "ruby folder".to_string(),
                folders: vec![folder2.to_string_lossy().into_owned()],
            },
            &store,
        )
        .unwrap();
        assert!(ok_fav);
        let after_fav = store.get_library_icon(&saved.icon.id).unwrap().unwrap();
        assert_eq!(after_fav.use_count, 2);
        assert!(after_fav.last_used_at.is_some());
    }

    #[test]
    fn test_public_cli_parse_json_apply_file_preset_multi_folder_and_errors() {
        use crate::storage::library::SaveIconInput;

        assert_eq!(parse_cli_args(["fp.exe", "--help"]), CliAction::Help);
        assert_eq!(parse_cli_args(["fp.exe", "-h"]), CliAction::Help);
        assert_eq!(
            parse_cli_args(["fp.exe", "--version"]),
            CliAction::Version { json: false }
        );
        assert_eq!(
            parse_cli_args(["fp.exe", "-V", "--json"]),
            CliAction::Version { json: true }
        );
        assert_eq!(
            parse_cli_args(["fp.exe", "--list-icons", "--json"]),
            CliAction::ListIcons { json: true }
        );
        assert_eq!(
            parse_cli_args(["fp.exe", "--list-favorites", "--json"]),
            CliAction::ListFavoritesJson
        );
        assert_eq!(
            parse_cli_args(["fp.exe", "--list-collections", "--json"]),
            CliAction::ListCollections { json: true }
        );
        assert_eq!(
            parse_cli_args(["fp.exe", "--get-current-icon", r"C:\Work\My App\", "--json"]),
            CliAction::GetCurrentIcon {
                folder: r"C:\Work\My App".to_string(),
                json: true,
            }
        );
        assert_eq!(
            parse_cli_args(["fp.exe", "--import-folder", r"D:\Icons"]),
            CliAction::ImportFolder {
                folder: Some(r"D:\Icons".to_string()),
            }
        );
        assert_eq!(
            parse_cli_args(["fp.exe", "--import-folder"]),
            CliAction::ImportFolder { folder: None }
        );
        assert_eq!(
            parse_cli_args([
                "fp.exe",
                "--apply-icon",
                "icon-123",
                "-r",
                "--portable",
                r"C:\Dir A\",
                r"D:\Юникод\Dir B",
            ]),
            CliAction::ApplyIcon {
                icon_id: "icon-123".to_string(),
                folders: vec![r"C:\Dir A".to_string(), r"D:\Юникод\Dir B".to_string()],
                recursive: true,
                portable: true,
                json: false,
            }
        );
        assert_eq!(
            parse_cli_args(["fp.exe", "--apply-preset", "blue", "--json", r"C:\Projects",]),
            CliAction::ApplyPreset {
                preset: "blue".to_string(),
                folders: vec![r"C:\Projects".to_string()],
                recursive: false,
                portable: false,
                json: true,
            }
        );
        assert_eq!(
            parse_cli_args(["fp.exe", "--restore", "--recursive", r"C:\Projects"]),
            CliAction::Restore {
                folders: vec![r"C:\Projects".to_string()],
                recursive: true,
                json: false,
            }
        );

        assert!(matches!(
            parse_cli_args(["fp.exe", "--bogus-flag"]),
            CliAction::Invalid { .. }
        ));
        assert!(matches!(
            parse_cli_args(["fp.exe", "--apply-icon", "only_id"]),
            CliAction::Invalid { .. }
        ));

        let tmp = tempfile::tempdir().unwrap();
        let valid_dir = tmp.path().join("Valid Target");
        let nested_dir = valid_dir.join("Sub Folder");
        let unicode_dir = tmp.path().join("Папка Юникод");
        let missing_dir = tmp.path().join("DoesNotExist");
        std::fs::create_dir_all(&nested_dir).unwrap();
        std::fs::create_dir_all(&unicode_dir).unwrap();

        let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
        let store = StorageStore::open(paths).unwrap();
        let col = store
            .create_collection("CLI Pack", Some("Test pack"))
            .unwrap();

        let png_src = tmp.path().join("badge.png");
        let img = image::RgbaImage::from_pixel(32, 32, image::Rgba([25, 110, 220, 255]));
        image::DynamicImage::ImageRgba8(img)
            .save_with_format(&png_src, image::ImageFormat::Png)
            .unwrap();

        let corrupt_src = tmp.path().join("corrupt.png");
        std::fs::write(&corrupt_src, b"not-a-real-image").unwrap();

        // Durable --apply-file from PNG survives deleting the original PNG
        let file_apply = parse_cli_args([
            "fp.exe",
            "--apply-file",
            png_src.to_str().unwrap(),
            unicode_dir.to_str().unwrap(),
            "--json",
        ]);
        let file_out = execute_cli_with_store(&file_apply, &store);
        assert_eq!(file_out.exit_code, 0, "stderr: {}", file_out.stderr);
        let parsed_file: serde_json::Value = serde_json::from_str(&file_out.stdout).unwrap();
        assert_eq!(parsed_file["succeeded_folders"], 1);
        std::fs::remove_file(&png_src).unwrap();

        let cur_out = execute_cli_with_store(
            &CliAction::GetCurrentIcon {
                folder: unicode_dir.to_string_lossy().into_owned(),
                json: true,
            },
            &store,
        );
        assert_eq!(cur_out.exit_code, 0);
        let cur_json: serde_json::Value = serde_json::from_str(&cur_out.stdout).unwrap();
        assert_eq!(cur_json["has_custom_icon"], true);
        assert_eq!(cur_json["resolved_exists"], true);

        // Corrupted file returns exit code 1
        let bad_file = execute_cli_with_store(
            &CliAction::ApplyFile {
                file_path: corrupt_src.to_string_lossy().into_owned(),
                folders: vec![valid_dir.to_string_lossy().into_owned()],
                recursive: false,
                portable: false,
                json: true,
            },
            &store,
        );
        assert_eq!(bad_file.exit_code, 1);

        // Save icon, apply portable + recursive via --apply-icon, and verify collection/icon JSON
        let saved = store
            .save_icon_to_library(SaveIconInput {
                display_name: "Custom Badge".to_string(),
                ico_bytes: b"\x00\x00\x01\x00\x01\x00badge-payload".to_vec(),
                legacy_preserved_path: None,
                source_type: "imported_ico".to_string(),
                provider_id: "local-library".to_string(),
                source_sha256: None,
                original_filename: Some("badge.ico".to_string()),
                attribution: None,
                preview_data_url: None,
                variant_count: 1,
                max_dimension: 32,
                preserved_original_ico: true,
                source_format: "ico".to_string(),
                collection_id: Some(col.id.clone()),
                skip_if_duplicate: false,
                design_json: None,
            })
            .unwrap();

        let list_icons = execute_cli_with_store(&CliAction::ListIcons { json: true }, &store);
        assert_eq!(list_icons.exit_code, 0);
        let icons_json: serde_json::Value = serde_json::from_str(&list_icons.stdout).unwrap();
        assert_eq!(icons_json.as_array().unwrap().len(), 1);
        assert_eq!(icons_json[0]["id"], saved.icon.id);

        let list_cols = execute_cli_with_store(&CliAction::ListCollections { json: true }, &store);
        assert_eq!(list_cols.exit_code, 0);
        let cols_json: serde_json::Value = serde_json::from_str(&list_cols.stdout).unwrap();
        assert_eq!(cols_json[0]["name"], "CLI Pack");

        // Multi-folder partial failure: valid_dir succeeds recursively while missing_dir fails cleanly
        let partial = execute_cli_with_store(
            &CliAction::ApplyIcon {
                icon_id: saved.icon.id.clone(),
                folders: vec![
                    valid_dir.to_string_lossy().into_owned(),
                    missing_dir.to_string_lossy().into_owned(),
                ],
                recursive: true,
                portable: true,
                json: true,
            },
            &store,
        );
        assert_eq!(partial.exit_code, 1);
        let partial_json: serde_json::Value = serde_json::from_str(&partial.stdout).unwrap();
        assert_eq!(partial_json["succeeded_folders"], 1);
        assert_eq!(partial_json["failed_folders"], 1);
        assert!(valid_dir.join(".folderpainter.ico").is_file());
        assert!(nested_dir.join(".folderpainter.ico").is_file());

        // Short preset alias ("blue") + recursive --restore
        let preset_out = execute_cli_with_store(
            &CliAction::ApplyPreset {
                preset: "blue".to_string(),
                folders: vec![valid_dir.to_string_lossy().into_owned()],
                recursive: true,
                portable: false,
                json: true,
            },
            &store,
        );
        assert_eq!(preset_out.exit_code, 0);

        let restore_out = execute_cli_with_store(
            &CliAction::Restore {
                folders: vec![valid_dir.to_string_lossy().into_owned()],
                recursive: true,
                json: true,
            },
            &store,
        );
        assert_eq!(restore_out.exit_code, 0);
        assert_eq!(
            get_current_icon(nested_dir.to_string_lossy().into_owned()).unwrap(),
            None
        );

        let help_out = execute_cli_with_store(&CliAction::Help, &store);
        assert_eq!(help_out.exit_code, 0);
        assert!(help_out.stdout.contains("--apply-icon"));

        let invalid_out = execute_cli_with_store(
            &CliAction::Invalid {
                message: "Unknown flag".to_string(),
                json: false,
            },
            &store,
        );
        assert_eq!(invalid_out.exit_code, 2);
        assert!(invalid_out.stderr.contains("Unknown flag"));
    }

    #[test]
    fn test_cli_pack_validate_import_export_and_list() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
        let store = StorageStore::open(paths).unwrap();

        let pack_bytes = crate::commands::builtin_packs::build_builtin_pack_archive_bytes(
            "developer-essentials",
        )
        .unwrap();
        let valid_pack = tmp.path().join("dev.folderpack");
        std::fs::write(&valid_pack, &pack_bytes).unwrap();

        let bad_pack = tmp.path().join("corrupt.folderpack");
        std::fs::write(&bad_pack, b"not-a-zip-pack").unwrap();

        // --validate-pack succeeds on valid pack & fails cleanly on invalid pack
        let val_ok = execute_cli_with_store(
            &parse_cli_args([
                "fp-cli.exe",
                "--validate-pack",
                valid_pack.to_str().unwrap(),
                "--json",
            ]),
            &store,
        );
        assert_eq!(val_ok.exit_code, 0, "stderr: {}", val_ok.stderr);
        let val_json: serde_json::Value = serde_json::from_str(&val_ok.stdout).unwrap();
        assert_eq!(val_json["valid"], true);
        assert_eq!(val_json["manifest"]["id"], "developer-essentials");

        let val_bad = execute_cli_with_store(
            &parse_cli_args([
                "fp-cli.exe",
                "--validate-pack",
                bad_pack.to_str().unwrap(),
                "--json",
            ]),
            &store,
        );
        assert_eq!(val_bad.exit_code, 1);

        // --import-pack installs into SQLite + --list-packs reports installed pack
        let imp_out = execute_cli_with_store(
            &parse_cli_args([
                "fp-cli.exe",
                "--import-pack",
                valid_pack.to_str().unwrap(),
                "--json",
            ]),
            &store,
        );
        assert_eq!(imp_out.exit_code, 0, "stderr: {}", imp_out.stderr);
        let imp_json: serde_json::Value = serde_json::from_str(&imp_out.stdout).unwrap();
        assert_eq!(imp_json["imported_count"], 6);

        let list_out = execute_cli_with_store(
            &parse_cli_args(["fp-cli.exe", "--list-packs", "--json"]),
            &store,
        );
        assert_eq!(list_out.exit_code, 0);
        let list_json: serde_json::Value = serde_json::from_str(&list_out.stdout).unwrap();
        assert_eq!(list_json[0]["pack_id"], "developer-essentials");

        // --export-pack exports collection back into valid .folderpack
        let cols = store.list_collections().unwrap();
        let reexport_file = tmp.path().join("reexport.folderpack");
        let exp_out = execute_cli_with_store(
            &parse_cli_args([
                "fp-cli.exe",
                "--export-pack",
                &cols[0].id,
                reexport_file.to_str().unwrap(),
                "--pack-name",
                "CLI Exported Pack",
                "--pack-author",
                "CLI Tester",
                "--pack-license",
                "MIT",
                "--ack-license",
                "--json",
            ]),
            &store,
        );
        assert_eq!(exp_out.exit_code, 0, "stderr: {}", exp_out.stderr);
        let val_re = execute_cli_with_store(
            &parse_cli_args([
                "fp-cli.exe",
                "--validate-pack",
                reexport_file.to_str().unwrap(),
            ]),
            &store,
        );
        assert_eq!(val_re.exit_code, 0);
    }

    #[test]
    fn test_context_apply_reuses_prestaged_menu_icon_and_resolves_aliases() {
        let tmp = tempfile::tempdir().unwrap();
        let store = StorageStore::open(AppPaths::with_roots(
            tmp.path().join("app"),
            tmp.path().join("legacy"),
        ))
        .unwrap();

        let menu_icons_dir = store.paths.context_menu_dir().join("icons");
        fs::create_dir_all(&menu_icons_dir).unwrap();
        let hint_path = menu_icons_dir.join("rose_pink.ico");
        let valid_hint_ico =
            crate::commands::color_icons::build_preset_ico_bytes(338.0, 0.78, 0.48).unwrap();
        fs::write(&hint_path, &valid_hint_ico).unwrap();

        let folder = tmp.path().join("MenuTarget");
        fs::create_dir_all(&folder).unwrap();

        let out = execute_cli_with_store(
            &CliAction::ContextApply {
                preset_id: "rose_pink".to_string(),
                folders: vec![folder.to_string_lossy().into_owned()],
            },
            &store,
        );
        assert_eq!(out.exit_code, 0, "stderr: {}", out.stderr);

        let expected_ico =
            store
                .paths
                .icons_dir()
                .join(crate::commands::color_icons::color_icon_filename(
                    338.0, 0.78, 0.48,
                ));
        assert!(expected_ico.is_file());
        assert_eq!(fs::read(&expected_ico).unwrap(), valid_hint_ico);

        // Also ensure preset aliases resolve cleanly under --context-apply
        let out_alias = execute_cli_with_store(
            &CliAction::ContextApply {
                preset_id: "blue".to_string(),
                folders: vec![folder.to_string_lossy().into_owned()],
            },
            &store,
        );
        assert_eq!(out_alias.exit_code, 0, "stderr: {}", out_alias.stderr);
    }

    #[test]
    fn test_cli_apply_icon_and_context_preset_persist_editable_design() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = crate::storage::paths::AppPaths::with_roots(
            tmp.path().join("data"),
            tmp.path().join("legacy"),
        );
        let store = StorageStore::open(paths).unwrap();

        let target_preset = tmp.path().join("PresetMenuTarget");
        let target_lib = tmp.path().join("LibraryCliTarget");
        fs::create_dir_all(&target_preset).unwrap();
        fs::create_dir_all(&target_lib).unwrap();

        // 1. Applying a color preset via Explorer Context Menu must record an editable color design.
        let out_preset = execute_cli_with_store(
            &CliAction::ContextApply {
                preset_id: "blue".to_string(),
                folders: vec![target_preset.to_string_lossy().into_owned()],
            },
            &store,
        );
        assert_eq!(out_preset.exit_code, 0, "stderr: {}", out_preset.stderr);

        let resolved_preset = crate::commands::folder_icon::resolve_folder_design_with_store(
            &store,
            target_preset.to_string_lossy().as_ref(),
        )
        .unwrap();
        assert!(
            resolved_preset.has_editable_design,
            "Explorer preset apply should persist editable color design metadata"
        );

        // 2. Applying a designed library icon via --apply-icon / lib:<id> must link source_icon_id too.
        let opts = crate::commands::icon_designer::DesignOptions {
            hue: 165.0,
            saturation: 0.75,
            lightness: 0.45,
            ..Default::default()
        };
        let (ico_bytes, preview) =
            crate::commands::icon_designer::render_designed_icon_bytes(&opts).unwrap();
        let doc_json = r#"{"version":1,"hue":165,"saturation":0.75,"lightness":0.45,"badgeText":"CLI","showBase":true}"#;
        let saved = store
            .save_icon_to_library(crate::storage::library::SaveIconInput {
                display_name: "CLI Custom".into(),
                ico_bytes,
                legacy_preserved_path: None,
                source_type: "designed".into(),
                provider_id: "local-library".into(),
                source_sha256: None,
                original_filename: None,
                attribution: None,
                preview_data_url: Some(preview),
                variant_count: 4,
                max_dimension: 256,
                preserved_original_ico: false,
                source_format: "ico".into(),
                collection_id: None,
                skip_if_duplicate: false,
                design_json: Some(doc_json.to_string()),
            })
            .unwrap();

        let out_lib = execute_cli_with_store(
            &CliAction::ContextApply {
                preset_id: format!("lib:{}", saved.icon.id),
                folders: vec![target_lib.to_string_lossy().into_owned()],
            },
            &store,
        );
        assert_eq!(out_lib.exit_code, 0, "stderr: {}", out_lib.stderr);

        let resolved_lib = crate::commands::folder_icon::resolve_folder_design_with_store(
            &store,
            target_lib.to_string_lossy().as_ref(),
        )
        .unwrap();
        assert!(resolved_lib.has_editable_design);
        assert_eq!(
            resolved_lib.source_icon_id.as_deref(),
            Some(saved.icon.id.as_str())
        );
        assert!(resolved_lib.is_library_icon_current);
    }
}
