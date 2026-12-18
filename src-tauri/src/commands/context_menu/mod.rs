mod manifest;
mod msix;
// Explicitly admitted native installations only. The legacy Tauri helpers remain unchanged.
pub mod native;
mod registry;
mod sync;
#[cfg(any(feature = "tauri-shell", windows))]
use sync::provision_default_or_pinned_manifest;

pub use manifest::{
    build_manifest_with_config, pinned_menu_icons_from_store, provision_context_menu_files,
    provision_context_menu_files_with_pins, provision_context_menu_files_with_prune,
    should_refresh_cached_icons,
};
pub use msix::{
    disable_win11_modern_package, enable_win11_modern_package, escape_powershell_single_quoted,
    has_package_prefix_in_names, is_same_or_descendant_path, is_win11_modern_registered,
    prune_old_staged_packages, resolve_context_menu_bundle_dir,
};
#[cfg(windows)]
pub use registry::write_classic_registry_with_failure_hook_under;
pub use registry::{
    check_classic_registry_under, is_developer_mode_enabled, is_windows_11,
    remove_classic_registry_under, write_classic_registry_under,
};
pub use sync::{
    apply_startup_context_menu_sync, get_context_menu_status_blocking,
    register_classic_cli_if_allowed, sync_active_context_menu_pins, sync_context_menu_from_store,
    uninstall_cleanup_cli,
};

#[cfg(feature = "tauri-shell")]
use crate::commands::color_icons::list_preset_colors;
#[cfg(feature = "tauri-shell")]
use crate::commands::undo::UndoManagerState;
#[cfg(feature = "tauri-shell")]
use crate::shell::notify;
#[cfg(feature = "tauri-shell")]
use crate::storage::library::LibraryQuery;
use crate::storage::library::{ContextMenuConfig, LibraryIconView};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
#[cfg(feature = "tauri-shell")]
use tauri::{AppHandle, Manager, State};

pub(super) const APP_ICO_BYTES: &[u8] = include_bytes!("../../../icons/icon.ico");
pub(super) const CLASSES_BASE: &str = r"Software\Classes";
pub const MSIX_PACKAGE_NAME: &str = "FolderPainterContextMenu";
pub const SHELL_EXT_DLL_NAME: &str = "folderpainter_shell_ext.dll";

pub fn should_auto_enable_classic(
    is_dev_build: bool,
    exe_path: &Path,
    settings: &ContextMenuSettings,
    classic_enabled: bool,
    win11_enabled: bool,
) -> bool {
    let is_portable_dir = exe_path
        .parent()
        .and_then(|dir| crate::storage::portable::detect_portable_ini(dir, false))
        .is_some();
    !is_dev_build
        && !is_dev_executable(exe_path)
        && !is_portable_dir
        && !settings.classic_opt_out
        && settings.preferred_mode != "win11_modern"
        && !classic_enabled
        && !win11_enabled
}

pub fn should_refresh_active_menu(
    is_dev_build: bool,
    exe_path: &Path,
    exe_changed: bool,
    needs_pkg_upgrade: bool,
) -> bool {
    !is_dev_build && !is_dev_executable(exe_path) && (exe_changed || needs_pkg_upgrade)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ContextMenuMode {
    Off,
    Classic,
    Win11Modern,
}

impl ContextMenuMode {
    pub fn from_str_mode(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "off" => Ok(Self::Off),
            "classic" => Ok(Self::Classic),
            "win11_modern" => Ok(Self::Win11Modern),
            other => Err(format!("Unknown context menu mode: {}", other)),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Classic => "classic",
            Self::Win11Modern => "win11_modern",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextMenuStatus {
    pub mode: String,
    pub classic_enabled: bool,
    pub win11_modern_enabled: bool,
    pub classic_opt_out: bool,
    pub win11_supported: bool,
    pub developer_mode_enabled: bool,
    pub has_msix_artifacts: bool,
    pub exe_path: String,
    pub version: String,
    pub health_warning: Option<String>,
    pub missing_pinned_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ContextMenuSettings {
    #[serde(default)]
    pub classic_opt_out: bool,
    #[serde(default = "default_preferred_mode")]
    pub preferred_mode: String,
}

fn default_preferred_mode() -> String {
    "auto".to_string()
}

impl Default for ContextMenuSettings {
    fn default() -> Self {
        Self {
            classic_opt_out: false,
            preferred_mode: default_preferred_mode(),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum MenuActionKind {
    #[default]
    ApplyPreset,
    ApplySavedIcon,
    RestoreDefault,
    OpenApp,
    ImportIcon,
    Separator,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct ContextMenuItem {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub ico_path: String,
    #[serde(default)]
    pub action_kind: MenuActionKind,
    #[serde(default)]
    pub target_id: Option<String>,
    #[serde(default)]
    pub group: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedMenuIcon {
    pub id: String,
    pub display_name: String,
    pub ico_path: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ContextMenuManifest {
    pub version: u32,
    pub title: String,
    pub exe_path: String,
    pub app_icon_path: String,
    pub restore_icon_path: String,
    pub items: Vec<ContextMenuItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeTransitionPlan {
    pub write_classic: bool,
    pub remove_classic: bool,
    pub register_win11: bool,
    pub unregister_win11: bool,
    pub opt_out: bool,
}

pub fn plan_mode_transition(target: &ContextMenuMode) -> ModeTransitionPlan {
    match target {
        ContextMenuMode::Off => ModeTransitionPlan {
            write_classic: false,
            remove_classic: true,
            register_win11: false,
            unregister_win11: true,
            opt_out: true,
        },
        ContextMenuMode::Classic => ModeTransitionPlan {
            write_classic: true,
            remove_classic: false,
            register_win11: false,
            unregister_win11: true,
            opt_out: false,
        },
        ContextMenuMode::Win11Modern => ModeTransitionPlan {
            write_classic: false,
            remove_classic: true,
            register_win11: true,
            unregister_win11: false,
            opt_out: false,
        },
    }
}

pub fn get_app_data_dir() -> Result<PathBuf, String> {
    let paths = crate::storage::paths::AppPaths::default_local()?;
    fs::create_dir_all(&paths.data_root)
        .map_err(|e| format!("Failed to create AppData directory: {}", e))?;
    // Migrate context menu settings from legacy folder if not yet present in new data root
    let new_settings = paths.data_root.join("settings.json");
    let old_settings = paths.legacy_root.join("settings.json");
    if !new_settings.exists() && old_settings.exists() {
        let _ = fs::copy(&old_settings, &new_settings);
    }
    Ok(paths.data_root)
}

pub fn get_context_menu_dir() -> Result<PathBuf, String> {
    Ok(get_app_data_dir()?.join("context_menu"))
}

pub fn get_settings_path() -> Result<PathBuf, String> {
    Ok(get_app_data_dir()?.join("settings.json"))
}

pub fn load_settings_from_path(path: &Path) -> ContextMenuSettings {
    if !path.exists() {
        return ContextMenuSettings::default();
    }
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<ContextMenuSettings>(&raw).ok())
        .unwrap_or_default()
}

pub fn save_settings_to_path(path: &Path, settings: &ContextMenuSettings) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    atomic_write_json(path, settings)
}

pub(super) fn atomic_write_json<T: Serialize>(dest: &Path, payload: &T) -> Result<(), String> {
    let parent = dest
        .parent()
        .ok_or_else(|| format!("Invalid JSON destination path {}", dest.display()))?;
    fs::create_dir_all(parent).map_err(|e| format!("Failed creating directory: {e}"))?;
    let json = serde_json::to_string_pretty(payload).map_err(|e| e.to_string())?;
    let mut tmp = tempfile::Builder::new()
        .prefix(".fp_ctx_")
        .suffix(".tmp")
        .tempfile_in(parent)
        .map_err(|e| format!("Failed creating temp file in {}: {e}", parent.display()))?;
    tmp.write_all(json.as_bytes())
        .map_err(|e| format!("Failed writing {}: {e}", dest.display()))?;
    tmp.flush()
        .map_err(|e| format!("Failed flushing {}: {e}", dest.display()))?;
    tmp.persist(dest)
        .map_err(|e| format!("Failed persisting {}: {}", dest.display(), e.error))?;
    Ok(())
}

pub fn current_exe_or_fallback() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("FolderPainter.exe"))
}

pub fn is_dev_executable(exe_path: &Path) -> bool {
    let normalized = exe_path.to_string_lossy().to_ascii_lowercase();
    normalized.contains(r"\target\debug\") || normalized.contains("/target/debug/")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextMenuCustomizationState {
    pub config: ContextMenuConfig,
    pub pinned_icons: Vec<LibraryIconView>,
    pub missing_pinned_icons: Vec<LibraryIconView>,
    pub favorite_icons: Vec<LibraryIconView>,
    pub recent_icons: Vec<LibraryIconView>,
    pub eligible_icons: Vec<LibraryIconView>,
    pub preset_colors: Vec<crate::commands::color_icons::PresetColor>,
}

#[cfg(feature = "tauri-shell")]
#[tauri::command]
pub async fn get_context_menu_status(app: tauri::AppHandle) -> Result<ContextMenuStatus, String> {
    let resource_dir = app.path().resource_dir().ok();
    tauri::async_runtime::spawn_blocking(move || get_context_menu_status_blocking(resource_dir))
        .await
        .map_err(|e| format!("Failed to check context menu status: {}", e))?
}

#[cfg(feature = "tauri-shell")]
#[tauri::command]
pub async fn set_context_menu_mode(
    app: tauri::AppHandle,
    mode: String,
    trust_cert_if_needed: Option<bool>,
) -> Result<ContextMenuStatus, String> {
    let resource_dir = app.path().resource_dir().ok();
    tauri::async_runtime::spawn_blocking(move || {
        let target = ContextMenuMode::from_str_mode(&mode)?;
        let plan = plan_mode_transition(&target);

        let ctx_dir = get_context_menu_dir()?;
        let settings_path = get_settings_path()?;
        let mut settings = load_settings_from_path(&settings_path);
        let exe_path = current_exe_or_fallback();
        let version = env!("CARGO_PKG_VERSION");

        if plan.register_win11 {
            enable_win11_modern_package(
                &ctx_dir,
                resource_dir.as_deref(),
                &exe_path,
                version,
                trust_cert_if_needed.unwrap_or(false),
            )?;
        }

        if plan.unregister_win11 {
            disable_win11_modern_package()?;
        }

        if plan.remove_classic {
            remove_classic_registry_under(CLASSES_BASE)?;
        }

        if plan.write_classic {
            let manifest = provision_default_or_pinned_manifest(
                &ctx_dir,
                &exe_path,
                resource_dir.as_deref(),
                version,
                true,
            )?;
            write_classic_registry_under(CLASSES_BASE, &manifest)?;
        }

        settings.classic_opt_out = plan.opt_out;
        settings.preferred_mode = target.as_str().to_string();
        save_settings_to_path(&settings_path, &settings)?;
        notify::broadcast_icon_repair();

        get_context_menu_status_blocking(resource_dir)
    })
    .await
    .map_err(|e| format!("Failed to update context menu mode: {}", e))?
}

#[cfg(feature = "tauri-shell")]
#[tauri::command]
pub async fn get_context_menu_customization(
    state: State<'_, UndoManagerState>,
) -> Result<ContextMenuCustomizationState, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let config = svc.store.get_context_menu_config()?;
        let all_icons = svc.store.query_library_icons(&LibraryQuery::default())?;
        let mut pinned_icons = Vec::new();
        let mut missing_pinned_icons = Vec::new();
        let mut favorite_icons = Vec::new();
        let mut recent_icons = Vec::new();
        let mut eligible_icons = Vec::new();

        for icon in all_icons {
            let exists = Path::new(&icon.file_path).is_file();
            if icon.pinned_order.is_some() {
                if exists {
                    pinned_icons.push(icon.clone());
                } else {
                    missing_pinned_icons.push(icon.clone());
                }
            }
            if icon.is_favorite && exists {
                favorite_icons.push(icon.clone());
            }
            if icon.last_used_at.is_some() && exists {
                recent_icons.push(icon.clone());
            }
            if exists {
                eligible_icons.push(icon);
            }
        }
        pinned_icons.sort_by_key(|i| (i.pinned_order.unwrap_or(i32::MAX), i.display_name.clone()));
        recent_icons.sort_by_key(|b| std::cmp::Reverse(b.last_used_at.unwrap_or(0)));

        Ok(ContextMenuCustomizationState {
            config,
            pinned_icons,
            missing_pinned_icons,
            favorite_icons,
            recent_icons,
            eligible_icons,
            preset_colors: list_preset_colors(),
        })
    })
    .await
    .map_err(|e| format!("Failed loading context menu customization: {e}"))?
}

#[cfg(feature = "tauri-shell")]
#[tauri::command]
pub async fn save_context_menu_customization(
    config: ContextMenuConfig,
    app: AppHandle,
    state: State<'_, UndoManagerState>,
) -> Result<ContextMenuStatus, String> {
    let svc = state.inner().clone();
    let res_dir = app.path().resource_dir().ok();
    tauri::async_runtime::spawn_blocking(move || {
        svc.store.save_context_menu_config(&config)?;
        sync_context_menu_from_store(&svc.store, res_dir.as_deref())?;
        get_context_menu_status_blocking(res_dir)
    })
    .await
    .map_err(|e| format!("Failed saving context menu customization: {e}"))?
}

#[cfg(feature = "tauri-shell")]
#[tauri::command]
pub async fn reorder_pinned_menu_icons(
    ordered_icon_ids: Vec<String>,
    app: AppHandle,
    state: State<'_, UndoManagerState>,
) -> Result<(), String> {
    let svc = state.inner().clone();
    let res_dir = app.path().resource_dir().ok();
    tauri::async_runtime::spawn_blocking(move || {
        svc.store.reorder_pinned_icons(&ordered_icon_ids)?;
        sync_context_menu_from_store(&svc.store, res_dir.as_deref())?;
        Ok(())
    })
    .await
    .map_err(|e| format!("Failed reordering pinned menu icons: {e}"))?
}

#[cfg(feature = "tauri-shell")]
#[tauri::command]
pub async fn unpin_missing_menu_icons(
    app: AppHandle,
    state: State<'_, UndoManagerState>,
) -> Result<usize, String> {
    let svc = state.inner().clone();
    let res_dir = app.path().resource_dir().ok();
    tauri::async_runtime::spawn_blocking(move || {
        let count = svc.store.unpin_missing_icons()?;
        sync_context_menu_from_store(&svc.store, res_dir.as_deref())?;
        Ok(count)
    })
    .await
    .map_err(|e| format!("Failed removing missing pinned icons: {e}"))?
}

#[cfg(feature = "tauri-shell")]
#[tauri::command]
pub async fn refresh_explorer_shell(
    app: AppHandle,
    state: State<'_, UndoManagerState>,
) -> Result<(), String> {
    let svc = state.inner().clone();
    let res_dir = app.path().resource_dir().ok();
    tauri::async_runtime::spawn_blocking(move || {
        sync_context_menu_from_store(&svc.store, res_dir.as_deref())?;
        notify::broadcast_icon_repair();
        Ok(())
    })
    .await
    .map_err(|e| format!("Failed refreshing Explorer shell menu: {e}"))?
}

#[cfg(test)]
mod tests;
