use super::manifest::{build_manifest_with_config, provision_context_menu_files_with_pins};
use super::msix::{
    disable_win11_modern_package, enable_win11_modern_package, is_win11_modern_registered,
    prune_old_staged_packages, remove_dir_all_long,
};
use super::registry::{
    check_classic_registry_under, is_developer_mode_enabled, is_windows_11,
    remove_classic_registry_under, write_classic_registry_under,
};
use super::*;
use crate::shell::notify;
use crate::storage::db::StorageStore;
use crate::storage::library::LibraryQuery;
use crate::storage::paths::AppPaths;
use std::fs;
use std::path::{Path, PathBuf};

pub(super) fn provision_default_or_pinned_manifest(
    base_dir: &Path,
    exe_path: &Path,
    resource_dir: Option<&Path>,
    app_version: &str,
    prune_old_pkgs: bool,
) -> Result<ContextMenuManifest, String> {
    if let Ok(paths) = AppPaths::default_local()
        && let Ok(store) = StorageStore::open(paths)
        && let Ok(cfg) = store.get_context_menu_config()
        && let Ok(icons) = store.query_library_icons(&LibraryQuery::default())
    {
        return build_manifest_with_config(
            base_dir,
            exe_path,
            resource_dir,
            app_version,
            prune_old_pkgs,
            &cfg,
            &icons,
        );
    }
    provision_context_menu_files_with_pins(
        base_dir,
        exe_path,
        resource_dir,
        app_version,
        prune_old_pkgs,
        &[],
    )
}

pub fn sync_context_menu_from_store(
    store: &StorageStore,
    resource_dir: Option<&Path>,
) -> Result<(), String> {
    let Ok(ctx_dir) = get_context_menu_dir() else {
        return Ok(());
    };
    let exe_path = current_exe_or_fallback();
    let app_version = env!("CARGO_PKG_VERSION");
    let cfg = store.get_context_menu_config()?;
    let icons = store.query_library_icons(&LibraryQuery::default())?;

    if is_win11_modern_registered() {
        let _ = build_manifest_with_config(
            &ctx_dir,
            &exe_path,
            resource_dir,
            app_version,
            false,
            &cfg,
            &icons,
        )?;
        notify::broadcast_icon_repair();
    } else if check_classic_registry_under(CLASSES_BASE) {
        let manifest = build_manifest_with_config(
            &ctx_dir,
            &exe_path,
            resource_dir,
            app_version,
            false,
            &cfg,
            &icons,
        )?;
        write_classic_registry_under(CLASSES_BASE, &manifest)?;
        notify::broadcast_icon_repair();
    }
    Ok(())
}

pub fn register_classic_cli_if_allowed() -> Result<(), String> {
    let settings_path = get_settings_path()?;
    let mut settings = load_settings_from_path(&settings_path);
    let ctx_dir = get_context_menu_dir()?;
    let exe_path = current_exe_or_fallback();
    let res_dir = exe_path.parent().map(Path::to_path_buf);
    let version = env!("CARGO_PKG_VERSION");

    if settings.preferred_mode == "win11_modern" {
        if enable_win11_modern_package(&ctx_dir, res_dir.as_deref(), &exe_path, version, false)
            .is_ok()
        {
            return Ok(());
        }
        if settings.classic_opt_out {
            return Ok(());
        }
        // Fallback cleanly to Classic so manual reinstalls never leave the user with no menu.
        settings.preferred_mode = "classic".to_string();
        let _ = save_settings_to_path(&settings_path, &settings);
    }

    if settings.classic_opt_out {
        let _ = provision_default_or_pinned_manifest(
            &ctx_dir,
            &exe_path,
            res_dir.as_deref(),
            version,
            true,
        );
        return Ok(());
    }

    let manifest = provision_default_or_pinned_manifest(
        &ctx_dir,
        &exe_path,
        res_dir.as_deref(),
        version,
        true,
    )?;
    write_classic_registry_under(CLASSES_BASE, &manifest)
}

pub fn uninstall_cleanup_cli() -> Result<(), String> {
    let _ = remove_classic_registry_under(CLASSES_BASE);
    let _ = disable_win11_modern_package();
    if let Ok(settings_path) = get_settings_path()
        && settings_path.exists()
    {
        let mut settings = load_settings_from_path(&settings_path);
        if !settings.classic_opt_out && settings.preferred_mode == "win11_modern" {
            settings.preferred_mode = "classic".to_string();
            let _ = save_settings_to_path(&settings_path, &settings);
        }
    }
    if let Ok(ctx_dir) = get_context_menu_dir() {
        remove_dir_all_long(&ctx_dir);
    }
    if let Ok(paths) = crate::storage::paths::AppPaths::default_local() {
        let legacy_ctx = paths.legacy_root.join("context_menu");
        if legacy_ctx.exists() {
            remove_dir_all_long(&legacy_ctx);
        }
    }
    Ok(())
}

pub fn sync_active_context_menu_pins(
    store: &StorageStore,
    resource_dir: Option<&Path>,
) -> Result<(), String> {
    sync_context_menu_from_store(store, resource_dir)
}

pub fn apply_startup_context_menu_sync(
    is_dev_build: bool,
    resource_dir: Option<&Path>,
    app_version: &str,
) {
    let Ok(ctx_dir) = get_context_menu_dir() else {
        return;
    };
    let Ok(settings_path) = get_settings_path() else {
        return;
    };
    let settings = load_settings_from_path(&settings_path);
    let exe_path = current_exe_or_fallback();

    let classic_enabled = check_classic_registry_under(CLASSES_BASE);
    let win11_enabled = is_win11_modern_registered();

    let is_portable_runtime = AppPaths::default_local()
        .map(|p| p.portable_ini_path.is_some())
        .unwrap_or(false);

    if !is_portable_runtime
        && should_auto_enable_classic(
            is_dev_build,
            &exe_path,
            &settings,
            classic_enabled,
            win11_enabled,
        )
    {
        if let Ok(manifest) = provision_default_or_pinned_manifest(
            &ctx_dir,
            &exe_path,
            resource_dir,
            app_version,
            true,
        ) {
            let _ = write_classic_registry_under(CLASSES_BASE, &manifest);
        }
        return;
    }

    if win11_enabled {
        let menu_file = ctx_dir.join("menu.json");
        let target_pkg = ctx_dir.join("pkg").join(app_version);
        let loaded = fs::read_to_string(&menu_file)
            .ok()
            .and_then(|raw| serde_json::from_str::<ContextMenuManifest>(&raw).ok());
        let exe_changed = loaded
            .as_ref()
            .map(|m| m.exe_path != exe_path.to_string_lossy() || m.version < 2)
            .unwrap_or(true);
        let needs_pkg_upgrade = resource_dir
            .and_then(resolve_context_menu_bundle_dir)
            .map(|_| !target_pkg.join(SHELL_EXT_DLL_NAME).exists())
            .unwrap_or(false);

        if should_refresh_active_menu(is_dev_build, &exe_path, exe_changed, needs_pkg_upgrade) {
            if needs_pkg_upgrade {
                let _ = enable_win11_modern_package(
                    &ctx_dir,
                    resource_dir,
                    &exe_path,
                    app_version,
                    false,
                );
            } else {
                let _ = provision_default_or_pinned_manifest(
                    &ctx_dir,
                    &exe_path,
                    resource_dir,
                    app_version,
                    false,
                );
            }
        }
    } else if classic_enabled {
        let menu_file = ctx_dir.join("menu.json");
        let loaded = fs::read_to_string(&menu_file)
            .ok()
            .and_then(|raw| serde_json::from_str::<ContextMenuManifest>(&raw).ok());
        let needs_refresh = loaded
            .as_ref()
            .map(|m| m.exe_path != exe_path.to_string_lossy() || m.version < 2)
            .unwrap_or(true);
        if should_refresh_active_menu(is_dev_build, &exe_path, needs_refresh, false)
            && let Ok(manifest) = provision_default_or_pinned_manifest(
                &ctx_dir,
                &exe_path,
                resource_dir,
                app_version,
                true,
            )
        {
            let _ = write_classic_registry_under(CLASSES_BASE, &manifest);
        }
    } else if let Some(res) = resource_dir {
        let pkg_root = ctx_dir.join("pkg");
        let target_pkg = pkg_root.join(app_version);
        if !target_pkg.exists()
            && resolve_context_menu_bundle_dir(res).is_some()
            && !is_dev_build
            && !is_dev_executable(&exe_path)
        {
            let _ = provision_default_or_pinned_manifest(
                &ctx_dir,
                &exe_path,
                resource_dir,
                app_version,
                true,
            );
        } else {
            prune_old_staged_packages(&pkg_root, app_version);
        }
    }
}

pub(super) fn get_context_menu_status_blocking(
    resource_dir: Option<PathBuf>,
) -> Result<ContextMenuStatus, String> {
    let settings_path = get_settings_path()?;
    let settings = load_settings_from_path(&settings_path);
    let classic_enabled = check_classic_registry_under(CLASSES_BASE);
    let win11_modern_enabled = is_win11_modern_registered();
    let exe_path = current_exe_or_fallback();
    let ctx_dir = get_context_menu_dir()?;
    let version = env!("CARGO_PKG_VERSION").to_string();

    let has_staged = ctx_dir
        .join("pkg")
        .join(&version)
        .join(SHELL_EXT_DLL_NAME)
        .exists();
    let has_bundled = resource_dir
        .as_deref()
        .and_then(resolve_context_menu_bundle_dir)
        .map(|d| d.join(SHELL_EXT_DLL_NAME).exists())
        .unwrap_or(false);

    let mode = if win11_modern_enabled {
        ContextMenuMode::Win11Modern.as_str().to_string()
    } else if classic_enabled {
        ContextMenuMode::Classic.as_str().to_string()
    } else {
        ContextMenuMode::Off.as_str().to_string()
    };

    let missing_pinned_count = AppPaths::default_local()
        .ok()
        .and_then(|p| StorageStore::open(p).ok())
        .and_then(|s| s.find_missing_pinned_icons().ok())
        .map(|v| v.len())
        .unwrap_or(0);

    let mut warnings = Vec::new();
    if win11_modern_enabled && !has_staged {
        warnings.push("Windows 11 shell extension DLL is missing from staged package directory. Click Re-sync to restore.".to_string());
    }
    if (win11_modern_enabled || classic_enabled)
        && let Ok(raw) = fs::read_to_string(ctx_dir.join("menu.json"))
        && let Ok(m) = serde_json::from_str::<ContextMenuManifest>(&raw)
        && m.exe_path != exe_path.to_string_lossy()
    {
        warnings.push("Menu executable path differs from the current FolderPainter binary. Click Re-sync if relocated.".to_string());
    }
    if missing_pinned_count > 0 {
        warnings.push(format!(
            "{missing_pinned_count} pinned icon asset(s) are missing from disk and are omitted from Explorer."
        ));
    }
    let health_warning = if warnings.is_empty() {
        None
    } else {
        Some(warnings.join(" "))
    };

    Ok(ContextMenuStatus {
        mode,
        classic_enabled,
        win11_modern_enabled,
        classic_opt_out: settings.classic_opt_out,
        win11_supported: is_windows_11(),
        developer_mode_enabled: is_developer_mode_enabled(),
        has_msix_artifacts: has_staged || has_bundled,
        exe_path: exe_path.to_string_lossy().to_string(),
        version,
        health_warning,
        missing_pinned_count,
    })
}
