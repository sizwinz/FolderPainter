use super::msix::{
    copy_dir_recursive, prune_old_staged_packages, remove_dir_all_long,
    resolve_context_menu_bundle_dir,
};
use super::*;
use crate::cli::preset_id_from_name;
use crate::commands::color_icons::{
    DEFAULT_WINDOWS_FOLDER_PNG, build_preset_ico_bytes, encode_multi_res_ico, list_preset_colors,
};
use crate::storage::db::StorageStore;
use crate::storage::library::{ContextMenuConfig, LibraryIconView, LibraryQuery};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

pub fn pinned_menu_icons_from_store(store: &StorageStore) -> Vec<PinnedMenuIcon> {
    let icons = match store.query_library_icons(&LibraryQuery {
        pinned_only: true,
        ..Default::default()
    }) {
        Ok(list) => list,
        Err(_) => return Vec::new(),
    };
    let mut sorted = icons;
    sorted.sort_by_key(|icon| {
        (
            icon.pinned_order.unwrap_or(i32::MAX),
            icon.display_name.clone(),
        )
    });
    sorted
        .into_iter()
        .take(16)
        .filter_map(|icon| {
            let p = PathBuf::from(&icon.file_path);
            if p.is_file() {
                Some(PinnedMenuIcon {
                    id: icon.id,
                    display_name: icon.display_name,
                    ico_path: p,
                })
            } else {
                None
            }
        })
        .collect()
}

pub(super) fn sanitize_menu_id(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

pub fn should_refresh_cached_icons(icons_dir: &Path, current_version: &str) -> bool {
    let version_marker = icons_dir.join(".version");
    match fs::read_to_string(&version_marker) {
        Ok(existing) => existing.trim() != current_version.trim(),
        Err(_) => true,
    }
}

pub(super) fn write_cached_icons_version(icons_dir: &Path, current_version: &str) {
    let _ = fs::write(icons_dir.join(".version"), current_version.trim());
}

pub(super) fn stage_base_icons_and_pkg(
    base_dir: &Path,
    resource_dir: Option<&Path>,
    app_version: &str,
    prune_old_pkgs: bool,
    refresh_existing_pkg: bool,
) -> Result<(PathBuf, PathBuf, PathBuf), String> {
    let icons_dir = base_dir.join("icons");
    fs::create_dir_all(&icons_dir)
        .map_err(|e| format!("Failed to create context menu icons dir: {}", e))?;

    let refresh_icons = should_refresh_cached_icons(&icons_dir, app_version);

    let app_icon_path = icons_dir.join("app.ico");
    if refresh_icons || !app_icon_path.exists() {
        fs::write(&app_icon_path, APP_ICO_BYTES)
            .map_err(|e| format!("Failed to write app.ico: {}", e))?;
    }

    let restore_icon_path = icons_dir.join("restore.ico");
    if refresh_icons || !restore_icon_path.exists() {
        let default_img = image::load_from_memory(DEFAULT_WINDOWS_FOLDER_PNG)
            .map_err(|e| format!("Failed to decode default folder PNG: {}", e))?
            .to_rgba8();
        let restore_ico = encode_multi_res_ico(&default_img)
            .map_err(|e| format!("Failed to encode restore.ico: {}", e))?;
        fs::write(&restore_icon_path, restore_ico)
            .map_err(|e| format!("Failed to write restore.ico: {}", e))?;
    }

    if let Some(res_root) = resource_dir
        && let Some(ctx_res) = resolve_context_menu_bundle_dir(res_root)
    {
        let pkg_root = base_dir.join("pkg");
        let target_pkg = pkg_root.join(app_version);
        let dll_already_staged = target_pkg.join(SHELL_EXT_DLL_NAME).is_file();
        if refresh_existing_pkg || !dll_already_staged {
            copy_dir_recursive(&ctx_res, &target_pkg)?;
            let leftover_nested_pkg = target_pkg.join("pkg");
            if leftover_nested_pkg.exists() {
                remove_dir_all_long(&leftover_nested_pkg);
            }
        }
        if prune_old_pkgs {
            prune_old_staged_packages(&pkg_root, app_version);
        }
    }

    Ok((icons_dir, app_icon_path, restore_icon_path))
}

pub(super) fn cleanup_stale_lib_icons(icons_dir: &Path, active_files: &HashSet<String>) {
    if let Ok(entries) = fs::read_dir(icons_dir) {
        for entry in entries.flatten() {
            let fname = entry.file_name().to_string_lossy().into_owned();
            if fname.starts_with("lib_")
                && fname.ends_with(".ico")
                && !active_files.contains(&fname)
            {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

pub(super) fn copy_library_icon_to_menu(
    icons_dir: &Path,
    icon_id: &str,
    src_path: &str,
    active_files: &mut HashSet<String>,
) -> Option<String> {
    let p = Path::new(src_path);
    if !p.is_file() {
        return None;
    }
    let safe_id = sanitize_menu_id(icon_id);
    let file_name = format!("lib_{}.ico", safe_id);
    let dst_ico = icons_dir.join(&file_name);
    if fs::copy(p, &dst_ico).is_ok() {
        active_files.insert(file_name);
        Some(dst_ico.to_string_lossy().into_owned())
    } else {
        None
    }
}

pub fn build_manifest_with_config(
    base_dir: &Path,
    exe_path: &Path,
    resource_dir: Option<&Path>,
    app_version: &str,
    prune_old_pkgs: bool,
    config: &ContextMenuConfig,
    library_icons: &[LibraryIconView],
) -> Result<ContextMenuManifest, String> {
    let (icons_dir, app_icon_path, restore_icon_path) =
        stage_base_icons_and_pkg(base_dir, resource_dir, app_version, prune_old_pkgs, false)?;

    let app_ico_str = app_icon_path.to_string_lossy().into_owned();
    let restore_ico_str = restore_icon_path.to_string_lossy().into_owned();

    let mut active_files = HashSet::new();
    let mut seen_saved_ids = HashSet::new();
    let mut items: Vec<ContextMenuItem> = Vec::new();
    let mut sep_idx = 0usize;

    let mut pinned_list: Vec<&LibraryIconView> = library_icons
        .iter()
        .filter(|i| i.pinned_order.is_some())
        .collect();
    pinned_list.sort_by_key(|i| (i.pinned_order.unwrap_or(i32::MAX), i.display_name.clone()));

    let mut fav_list: Vec<&LibraryIconView> =
        library_icons.iter().filter(|i| i.is_favorite).collect();
    fav_list.sort_by_key(|a| a.display_name.to_lowercase());

    let mut recent_list: Vec<&LibraryIconView> = library_icons
        .iter()
        .filter(|i| i.last_used_at.is_some())
        .collect();
    recent_list.sort_by(|a, b| {
        b.last_used_at
            .unwrap_or(0)
            .cmp(&a.last_used_at.unwrap_or(0))
            .then_with(|| b.use_count.cmp(&a.use_count))
    });

    let mut all_presets = list_preset_colors();
    if !config.enabled_presets.is_empty() {
        let mut ordered_presets = Vec::new();
        for pid in &config.enabled_presets {
            if let Some(p) = all_presets
                .iter()
                .find(|p| preset_id_from_name(&p.name) == *pid)
            {
                ordered_presets.push(p.clone());
            }
        }
        all_presets = ordered_presets;
    }

    for section in &config.section_order {
        if !section.enabled && !(section.id == "favorites" && config.sync_favorites_to_menu) {
            continue;
        }

        let mut section_items: Vec<ContextMenuItem> = Vec::new();
        match section.id.as_str() {
            "pinned" => {
                for icon in pinned_list.iter().take(config.max_pinned_icons) {
                    if !seen_saved_ids.insert(icon.id.clone()) {
                        continue;
                    }
                    let Some(menu_ico) = copy_library_icon_to_menu(
                        &icons_dir,
                        &icon.id,
                        &icon.file_path,
                        &mut active_files,
                    ) else {
                        continue;
                    };
                    let title = config
                        .custom_pin_titles
                        .get(&icon.id)
                        .map(|s| s.trim())
                        .filter(|s| !s.is_empty())
                        .unwrap_or(&icon.display_name)
                        .to_string();
                    section_items.push(ContextMenuItem {
                        id: format!("lib_{}", sanitize_menu_id(&icon.id)),
                        title,
                        ico_path: menu_ico,
                        action_kind: MenuActionKind::ApplySavedIcon,
                        target_id: Some(icon.id.clone()),
                        group: Some("pinned".to_string()),
                    });
                }
            }
            "favorites" => {
                for icon in fav_list.iter().take(config.max_favorite_icons) {
                    if !seen_saved_ids.insert(icon.id.clone()) {
                        continue;
                    }
                    let Some(menu_ico) = copy_library_icon_to_menu(
                        &icons_dir,
                        &icon.id,
                        &icon.file_path,
                        &mut active_files,
                    ) else {
                        continue;
                    };
                    section_items.push(ContextMenuItem {
                        id: format!("fav_{}", sanitize_menu_id(&icon.id)),
                        title: icon.display_name.clone(),
                        ico_path: menu_ico,
                        action_kind: MenuActionKind::ApplySavedIcon,
                        target_id: Some(icon.id.clone()),
                        group: Some("favorites".to_string()),
                    });
                }
            }
            "recent" => {
                for icon in recent_list.iter().take(config.max_recent_icons) {
                    if !seen_saved_ids.insert(icon.id.clone()) {
                        continue;
                    }
                    let Some(menu_ico) = copy_library_icon_to_menu(
                        &icons_dir,
                        &icon.id,
                        &icon.file_path,
                        &mut active_files,
                    ) else {
                        continue;
                    };
                    section_items.push(ContextMenuItem {
                        id: format!("rec_{}", sanitize_menu_id(&icon.id)),
                        title: icon.display_name.clone(),
                        ico_path: menu_ico,
                        action_kind: MenuActionKind::ApplySavedIcon,
                        target_id: Some(icon.id.clone()),
                        group: Some("recent".to_string()),
                    });
                }
            }
            "presets" => {
                let refresh_icons = should_refresh_cached_icons(&icons_dir, app_version);
                for preset in &all_presets {
                    let id = preset_id_from_name(&preset.name);
                    let ico_path = icons_dir.join(format!("{}.ico", id));
                    if refresh_icons || !ico_path.exists() {
                        let ico_bytes = build_preset_ico_bytes(
                            preset.hue,
                            preset.saturation,
                            preset.lightness,
                        )?;
                        fs::write(&ico_path, ico_bytes)
                            .map_err(|e| format!("Failed to write preset icon {}: {}", id, e))?;
                    }
                    section_items.push(ContextMenuItem {
                        id: id.clone(),
                        title: preset.name.clone(),
                        ico_path: ico_path.to_string_lossy().into_owned(),
                        action_kind: MenuActionKind::ApplyPreset,
                        target_id: Some(id),
                        group: Some("presets".to_string()),
                    });
                }
            }
            "actions" => {
                if config.include_restore_action {
                    section_items.push(ContextMenuItem {
                        id: "action_restore".to_string(),
                        title: "Restore Default Icon".to_string(),
                        ico_path: restore_ico_str.clone(),
                        action_kind: MenuActionKind::RestoreDefault,
                        target_id: None,
                        group: Some("actions".to_string()),
                    });
                }
                if config.include_import_action {
                    section_items.push(ContextMenuItem {
                        id: "action_import".to_string(),
                        title: "Import Icon to Library...".to_string(),
                        ico_path: app_ico_str.clone(),
                        action_kind: MenuActionKind::ImportIcon,
                        target_id: None,
                        group: Some("actions".to_string()),
                    });
                }
                if config.include_open_app_action {
                    section_items.push(ContextMenuItem {
                        id: "action_open".to_string(),
                        title: "More Icons (Open FolderPainter)...".to_string(),
                        ico_path: app_ico_str.clone(),
                        action_kind: MenuActionKind::OpenApp,
                        target_id: None,
                        group: Some("actions".to_string()),
                    });
                }
            }
            _ => {}
        }

        if !section_items.is_empty() {
            if !items.is_empty() {
                sep_idx += 1;
                items.push(ContextMenuItem {
                    id: format!("sep_{sep_idx}"),
                    title: String::new(),
                    ico_path: String::new(),
                    action_kind: MenuActionKind::Separator,
                    target_id: None,
                    group: None,
                });
            }
            items.extend(section_items);
        }
    }

    cleanup_stale_lib_icons(&icons_dir, &active_files);
    write_cached_icons_version(&icons_dir, app_version);

    let title = if config.menu_title.trim().is_empty() {
        "Change Folder Icon".to_string()
    } else {
        config.menu_title.trim().to_string()
    };
    let manifest = ContextMenuManifest {
        version: 2,
        title,
        exe_path: exe_path.to_string_lossy().into_owned(),
        app_icon_path: app_ico_str,
        restore_icon_path: restore_ico_str,
        items,
    };

    atomic_write_json(&base_dir.join("menu.json"), &manifest)?;
    Ok(manifest)
}

#[cfg(windows)]
pub(super) fn build_manifest_staged_with_config(
    stage_dir: &Path,
    live_base_dir: &Path,
    exe_path: &Path,
    app_version: &str,
    config: &ContextMenuConfig,
    library_icons: &[LibraryIconView],
) -> Result<ContextMenuManifest, String> {
    let mut manifest = build_manifest_with_config(
        stage_dir,
        exe_path,
        None,
        app_version,
        false,
        config,
        library_icons,
    )?;
    let stage_icons = stage_dir.join("icons");
    let live_icons = live_base_dir.join("icons");
    let remap = |raw: &str| -> Result<String, String> {
        if raw.is_empty() {
            return Ok(String::new());
        }
        let path = Path::new(raw);
        let rel = path
            .strip_prefix(&stage_icons)
            .map_err(|_| format!("Staged icon path escaped staging directory: {raw}"))?;
        if !path.is_file() {
            return Err(format!("Staged icon asset is missing: {raw}"));
        }
        Ok(live_icons.join(rel).to_string_lossy().into_owned())
    };
    manifest.app_icon_path = remap(&manifest.app_icon_path)?;
    manifest.restore_icon_path = remap(&manifest.restore_icon_path)?;
    for item in &mut manifest.items {
        item.ico_path = remap(&item.ico_path)?;
    }
    atomic_write_json(&stage_dir.join("menu.json"), &manifest)?;
    Ok(manifest)
}

pub fn provision_context_menu_files_with_pins(
    base_dir: &Path,
    exe_path: &Path,
    resource_dir: Option<&Path>,
    app_version: &str,
    prune_old_pkgs: bool,
    pinned: &[PinnedMenuIcon],
) -> Result<ContextMenuManifest, String> {
    let (icons_dir, app_icon_path, restore_icon_path) =
        stage_base_icons_and_pkg(base_dir, resource_dir, app_version, prune_old_pkgs, true)?;

    let refresh_icons = should_refresh_cached_icons(&icons_dir, app_version);
    let mut items = Vec::new();
    for preset in list_preset_colors() {
        let id = preset_id_from_name(&preset.name);
        let ico_path = icons_dir.join(format!("{}.ico", id));
        if refresh_icons || !ico_path.exists() {
            let ico_bytes =
                build_preset_ico_bytes(preset.hue, preset.saturation, preset.lightness)?;
            fs::write(&ico_path, ico_bytes)
                .map_err(|e| format!("Failed to write preset icon {}: {}", id, e))?;
        }
        items.push(ContextMenuItem {
            id: id.clone(),
            title: preset.name,
            ico_path: ico_path.to_string_lossy().to_string(),
            action_kind: MenuActionKind::ApplyPreset,
            target_id: Some(id),
            group: Some("presets".to_string()),
        });
    }

    let mut active_pin_files = std::collections::HashSet::new();
    for pin in pinned {
        if let Some(dst_str) = copy_library_icon_to_menu(
            &icons_dir,
            &pin.id,
            &pin.ico_path.to_string_lossy(),
            &mut active_pin_files,
        ) {
            let safe_id = sanitize_menu_id(&pin.id);
            let item_id = format!("lib_{}", safe_id);
            items.push(ContextMenuItem {
                id: item_id,
                title: pin.display_name.clone(),
                ico_path: dst_str,
                action_kind: MenuActionKind::ApplySavedIcon,
                target_id: Some(pin.id.clone()),
                group: Some("pinned".to_string()),
            });
        }
    }

    cleanup_stale_lib_icons(&icons_dir, &active_pin_files);

    write_cached_icons_version(&icons_dir, app_version);
    let manifest = ContextMenuManifest {
        version: 1,
        title: "Change Folder Icon".to_string(),
        exe_path: exe_path.to_string_lossy().to_string(),
        app_icon_path: app_icon_path.to_string_lossy().to_string(),
        restore_icon_path: restore_icon_path.to_string_lossy().to_string(),
        items,
    };

    atomic_write_json(&base_dir.join("menu.json"), &manifest)?;
    Ok(manifest)
}

pub fn provision_context_menu_files_with_prune(
    base_dir: &Path,
    exe_path: &Path,
    resource_dir: Option<&Path>,
    app_version: &str,
    prune_old_pkgs: bool,
) -> Result<ContextMenuManifest, String> {
    provision_context_menu_files_with_pins(
        base_dir,
        exe_path,
        resource_dir,
        app_version,
        prune_old_pkgs,
        &[],
    )
}

pub fn provision_context_menu_files(
    base_dir: &Path,
    exe_path: &Path,
    resource_dir: Option<&Path>,
    app_version: &str,
) -> Result<ContextMenuManifest, String> {
    provision_context_menu_files_with_prune(base_dir, exe_path, resource_dir, app_version, true)
}
