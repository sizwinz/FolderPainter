use crate::commands::builtin_packs::BuiltinPackSummary;
use crate::commands::color_icons::{
    GeneratedIconResult, generate_color_icon_to_dir, get_icons_cache_dir,
};
use crate::commands::context_menu::{
    CLASSES_BASE, ContextMenuCustomizationState, ContextMenuMode, ContextMenuStatus,
    current_exe_or_fallback, disable_win11_modern_package, enable_win11_modern_package,
    get_context_menu_dir, get_context_menu_status_blocking, get_settings_path,
    load_settings_from_path, plan_mode_transition, provision_default_or_pinned_manifest,
    remove_classic_registry_under, save_settings_to_path, sync_active_context_menu_pins,
    sync_context_menu_from_store, write_classic_registry_under,
};
use crate::commands::folder_icon::{
    FolderDesignInfo, FolderIconPreview, LaunchFolderState, LaunchImportState,
    get_folder_current_icon_preview_sync, resolve_folder_design_with_store,
    take_launch_folder_inner, take_launch_import_inner,
};
use crate::commands::icon_convert::{
    ConvertedIconResult, convert_or_import_icon_to_dir, get_custom_icons_dir,
    get_icon_preview_data_url_sync,
};
use crate::commands::icon_designer::{
    DesignOptions, DesignedIconResult, generate_designed_icon_to_dir,
};
use crate::commands::icon_library::{
    CatalogResponse, CollectionsResponse, DownloadPolicy, OfflineDownloadedCollection,
    OfflinePackCancelState, OfflinePackDownloadReport, OfflinePackProgressPayload, UpstreamSources,
    delete_offline_downloaded_collection_with_store, download_and_convert_icon_with_dir,
    download_gallery_collection_offline_with_store, ensure_online_providers_enabled,
    fetch_upstream_collections, fetch_upstream_icons,
    list_offline_downloaded_collections_with_store,
};
use crate::commands::icon_repair::repair_icon_cache_in_dir;
use crate::commands::iconify::{
    ICONIFY_API_BASE, OfflineIconifySetBundle, OnlineIconSearchResponse, OnlineIconSetSpec,
    delete_offline_iconify_set_with_store, download_iconify_set_offline_with_store,
    iconify_strict_policy, list_offline_iconify_sets_with_store, list_verified_online_sets,
    search_online_icons_with_store,
};
use crate::commands::packs::{
    CommunityBrowseResponse, InstalledPackSummary, InstalledPackUninstallReport,
    PackExportInspection, PackExportOptions, PackExportReport, PackInstallCancelState,
    PackInstallOptions, PackInstallProgressPayload, PackInstallReport, PackPreviewResult,
    browse_community_catalog_with_store, detach_pack_icon_with_store, export_pack_with_store,
    inspect_export_with_store, install_builtin_pack_with_store,
    install_community_pack_with_progress, install_pack_bytes_with_store,
    list_builtin_packs_with_store, list_installed_packs_with_store, preview_pack_file_with_store,
    read_pack_file_checked, set_pack_state_with_store, uninstall_pack_with_store,
};
use crate::commands::system_fonts::list_system_font_families;
use crate::commands::undo::{
    BatchOperationResult, OperationCancelState, OperationProgressPayload, UndoActionOutcome,
    UndoManagerState, UndoStateInfo, build_undo_state_info, execute_redo_with_store,
    execute_tracked_apply_batch_with_store, execute_tracked_restore_batch_with_store,
    execute_undo_op_with_store, recover_interrupted_with_store,
};
use crate::shell::notify;
use crate::storage::library::{ContextMenuConfig, LibraryQuery};
use crate::storage::paths::AppPaths;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

#[tauri::command(async)]
pub async fn generate_color_icon(
    hue: f32,
    saturation: f32,
    lightness: f32,
) -> Result<GeneratedIconResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base_dir = get_icons_cache_dir()?;
        generate_color_icon_to_dir(&base_dir, hue, saturation, lightness)
    })
    .await
    .map_err(|e| format!("Icon generation task error: {e}"))?
}

#[tauri::command]
pub fn take_launch_folder(state: State<'_, LaunchFolderState>) -> Option<String> {
    take_launch_folder_inner(&state)
}

#[tauri::command]
pub fn take_launch_import_folder(state: State<'_, LaunchImportState>) -> Option<String> {
    take_launch_import_inner(&state)
}

#[tauri::command]
pub fn get_current_icon(folder_path: String) -> Result<Option<String>, String> {
    crate::commands::folder_icon::get_current_icon(folder_path)
}

#[tauri::command]
pub fn get_default_folder_preview() -> Result<String, String> {
    crate::commands::color_icons::get_default_folder_preview()
}

#[tauri::command]
pub fn list_preset_colors() -> Vec<crate::commands::color_icons::PresetColor> {
    crate::commands::color_icons::list_preset_colors()
}

#[tauri::command(async)]
pub async fn get_folder_current_icon_preview(
    folder_path: String,
) -> Result<FolderIconPreview, String> {
    tauri::async_runtime::spawn_blocking(move || get_folder_current_icon_preview_sync(&folder_path))
        .await
        .map_err(|e| format!("Preview task failed: {e}"))?
}

#[tauri::command(async)]
pub async fn get_folder_current_design(
    folder_path: String,
    state: State<'_, UndoManagerState>,
) -> Result<FolderDesignInfo, String> {
    let service = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        resolve_folder_design_with_store(&service.store, &folder_path)
    })
    .await
    .map_err(|e| format!("Design resolution task failed: {e}"))?
}

#[tauri::command(async)]
pub async fn convert_image_to_icon(image_path: String) -> Result<ConvertedIconResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let custom_dir = get_custom_icons_dir()?;
        convert_or_import_icon_to_dir(Path::new(&image_path), &custom_dir)
    })
    .await
    .map_err(|e| format!("Icon import task failed: {e}"))?
}

#[tauri::command(async)]
pub async fn get_icon_preview_data_url(icon_path: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || get_icon_preview_data_url_sync(&icon_path))
        .await
        .map_err(|e| format!("Icon preview task failed: {e}"))?
}

#[tauri::command(async)]
pub async fn generate_designed_icon(options: DesignOptions) -> Result<DesignedIconResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base_dir = AppPaths::default_local()
            .map(|p| p.designed_icons_dir())
            .map_err(|e| format!("Failed to locate designed icons storage: {e}"))?;
        generate_designed_icon_to_dir(options, &base_dir)
    })
    .await
    .map_err(|e| format!("Icon designer task failed: {e}"))?
}

#[tauri::command(async)]
pub async fn repair_icon_cache() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let cleaned_files = dirs::data_local_dir()
            .map(|dir| repair_icon_cache_in_dir(&dir))
            .unwrap_or(0);
        notify::broadcast_icon_repair();
        Ok(format!(
            "Shell icon cache successfully rebuilt (cleaned {} cache databases).",
            cleaned_files
        ))
    })
    .await
    .map_err(|e| format!("Repair icon cache task failed: {e}"))?
}

#[tauri::command(async)]
pub async fn list_system_fonts() -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(list_system_font_families)
        .await
        .map_err(|e| format!("System font lookup task error: {e}"))?
}

#[tauri::command]
pub async fn get_context_menu_status(app: AppHandle) -> Result<ContextMenuStatus, String> {
    let resource_dir = app.path().resource_dir().ok();
    tauri::async_runtime::spawn_blocking(move || get_context_menu_status_blocking(resource_dir))
        .await
        .map_err(|e| format!("Failed to check context menu status: {}", e))?
}

#[tauri::command]
pub async fn set_context_menu_mode(
    app: AppHandle,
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
            preset_colors: crate::commands::color_icons::list_preset_colors(),
        })
    })
    .await
    .map_err(|e| format!("Failed loading context menu customization: {e}"))?
}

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

#[tauri::command(async)]
pub async fn fetch_collections(
    state: State<'_, UndoManagerState>,
) -> Result<CollectionsResponse, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        ensure_online_providers_enabled(&svc.store)?;
        let cache_dir = svc.store.paths.cache_dir();
        fs::create_dir_all(&cache_dir).map_err(|e| format!("Failed to create cache dir: {e}"))?;
        let policy = DownloadPolicy::upstream_github_catalog();
        let sources = UpstreamSources::production();
        fetch_upstream_collections(&cache_dir, &sources, &policy)
    })
    .await
    .map_err(|e| format!("Collections task error: {e}"))?
}

#[tauri::command(async)]
pub async fn fetch_icons(
    offset: u32,
    limit: u32,
    query: Option<String>,
    collection_id: Option<String>,
    state: State<'_, UndoManagerState>,
) -> Result<CatalogResponse, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        ensure_online_providers_enabled(&svc.store)?;
        let cache_dir = svc.store.paths.cache_dir();
        fs::create_dir_all(&cache_dir).map_err(|e| format!("Failed to create cache dir: {e}"))?;
        let policy = DownloadPolicy::upstream_github_catalog();
        let sources = UpstreamSources::production();
        fetch_upstream_icons(
            &cache_dir,
            &sources,
            &policy,
            offset,
            limit,
            query.as_deref(),
            collection_id.as_deref(),
        )
    })
    .await
    .map_err(|e| format!("Icons fetch task error: {e}"))?
}

#[tauri::command(async)]
pub async fn download_and_convert_icon(
    url: String,
    state: State<'_, UndoManagerState>,
) -> Result<String, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        ensure_online_providers_enabled(&svc.store)?;
        let icons_dir = svc.store.paths.gallery_icons_cache_dir();
        let policy = DownloadPolicy::upstream_github_catalog();
        download_and_convert_icon_with_dir(&icons_dir, &url, &policy)
    })
    .await
    .map_err(|e| format!("Download task error: {e}"))?
}

#[tauri::command(async)]
pub async fn clear_icon_cache(state: State<'_, UndoManagerState>) -> Result<(), String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        crate::commands::providers::clear_disposable_cache_with_store(&svc.store)?;
        Ok(())
    })
    .await
    .map_err(|e| format!("Cache clear task failed: {e}"))?
}

#[tauri::command(async)]
#[allow(clippy::too_many_arguments)]
pub async fn download_gallery_collection_offline(
    collection_id: String,
    destination_dir: Option<String>,
    register_in_library: Option<bool>,
    app: AppHandle,
    state: State<'_, UndoManagerState>,
    cancel_state: State<'_, OfflinePackCancelState>,
) -> Result<OfflinePackDownloadReport, String> {
    let svc = state.inner().clone();
    let cancel = cancel_state.reset();
    let dest_opt = destination_dir
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let register = register_in_library.unwrap_or(true);
    let col_id_for_emit = collection_id.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let policy = DownloadPolicy::upstream_github_catalog();
        let sources = UpstreamSources::production();
        let mut last_emit = std::time::Instant::now() - Duration::from_secs(1);
        download_gallery_collection_offline_with_store(
            &svc.store,
            &collection_id,
            dest_opt.as_deref(),
            register,
            &sources,
            &policy,
            &cancel,
            |processed, total, icon_name| {
                if processed == 1 || processed == total || last_emit.elapsed().as_millis() >= 60 {
                    last_emit = std::time::Instant::now();
                    let _ = app.emit(
                        "offline-pack-progress",
                        OfflinePackProgressPayload {
                            collection_id: col_id_for_emit.clone(),
                            title: String::new(),
                            processed,
                            total,
                            current_icon: icon_name.to_string(),
                        },
                    );
                }
            },
        )
    })
    .await
    .map_err(|e| format!("Offline pack download task error: {e}"))?
}

#[tauri::command]
pub fn cancel_offline_pack_download(cancel_state: State<'_, OfflinePackCancelState>) {
    cancel_state.cancel();
}

#[tauri::command(async)]
pub async fn list_offline_downloaded_collections(
    state: State<'_, UndoManagerState>,
) -> Result<Vec<OfflineDownloadedCollection>, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        list_offline_downloaded_collections_with_store(&svc.store)
    })
    .await
    .map_err(|e| format!("List offline packs task error: {e}"))?
}

#[tauri::command(async)]
pub async fn delete_offline_downloaded_collection(
    collection_id: String,
    state: State<'_, UndoManagerState>,
) -> Result<(), String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        delete_offline_downloaded_collection_with_store(&svc.store, &collection_id)
    })
    .await
    .map_err(|e| format!("Delete offline pack task error: {e}"))?
}

#[tauri::command(async)]
pub async fn open_offline_pack_folder(
    collection_id: String,
    app: AppHandle,
    state: State<'_, UndoManagerState>,
) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let svc = state.inner().clone();
    let folder_path = tauri::async_runtime::spawn_blocking(move || {
        let cols = list_offline_downloaded_collections_with_store(&svc.store)?;
        cols.into_iter()
            .find(|c| c.collection_id == collection_id)
            .map(|c| c.folder_path)
            .ok_or_else(|| "Offline pack folder was not found.".to_string())
    })
    .await
    .map_err(|e| format!("Open offline pack folder task error: {e}"))??;

    app.opener()
        .open_path(folder_path, None::<&str>)
        .map_err(|e| format!("Failed opening offline pack folder: {e}"))
}

#[tauri::command(async)]
pub async fn download_iconify_set_offline(
    prefix: String,
    app: AppHandle,
    state: State<'_, UndoManagerState>,
    cancel_state: State<'_, OfflinePackCancelState>,
) -> Result<OfflineIconifySetBundle, String> {
    let svc = state.inner().clone();
    let cancel = cancel_state.reset();
    tauri::async_runtime::spawn_blocking(move || {
        let policy = DownloadPolicy {
            max_bytes: 8 * 1024 * 1024,
            timeout: Duration::from_secs(12),
            ..iconify_strict_policy()
        };
        let pfx = prefix.clone();
        download_iconify_set_offline_with_store(
            &svc.store,
            ICONIFY_API_BASE,
            &policy,
            &prefix,
            &cancel,
            |processed, total| {
                let _ = app.emit(
                    "offline-pack-progress",
                    OfflinePackProgressPayload {
                        collection_id: format!("iconify:{pfx}"),
                        title: pfx.clone(),
                        processed,
                        total,
                        current_icon: format!("{processed}/{total}"),
                    },
                );
            },
        )
    })
    .await
    .map_err(|e| format!("Offline Iconify set download failed: {e}"))?
}

#[tauri::command(async)]
pub async fn list_offline_iconify_sets(
    state: State<'_, UndoManagerState>,
) -> Result<Vec<OfflineIconifySetBundle>, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || list_offline_iconify_sets_with_store(&svc.store))
        .await
        .map_err(|e| format!("Failed listing offline Iconify sets: {e}"))?
}

#[tauri::command(async)]
pub async fn delete_offline_iconify_set(
    prefix: String,
    state: State<'_, UndoManagerState>,
) -> Result<(), String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        delete_offline_iconify_set_with_store(&svc.store, &prefix)
    })
    .await
    .map_err(|e| format!("Failed removing offline Iconify set: {e}"))?
}

#[tauri::command]
pub fn online_list_icon_sets() -> Vec<OnlineIconSetSpec> {
    list_verified_online_sets()
}

#[tauri::command(async)]
pub async fn online_search_icons(
    state: State<'_, UndoManagerState>,
    query: String,
    prefix: Option<String>,
    limit: Option<u32>,
) -> Result<OnlineIconSearchResponse, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let policy = iconify_strict_policy();
        search_online_icons_with_store(
            &svc.store,
            ICONIFY_API_BASE,
            &policy,
            &query,
            prefix.as_deref(),
            limit.unwrap_or(48),
        )
    })
    .await
    .map_err(|e| format!("Online catalog search failed: {e}"))?
}

#[tauri::command(async)]
pub async fn pack_preview_archive(
    archive_path: String,
    state: State<'_, UndoManagerState>,
) -> Result<PackPreviewResult, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        preview_pack_file_with_store(&svc.store, Path::new(&archive_path))
    })
    .await
    .map_err(|e| format!("Pack preview task failed: {e}"))?
}

#[tauri::command(async)]
pub async fn pack_install_archive(
    options: PackInstallOptions,
    app: AppHandle,
    state: State<'_, UndoManagerState>,
    cancel_state: State<'_, PackInstallCancelState>,
) -> Result<PackInstallReport, String> {
    let svc = state.inner().clone();
    let cancel = cancel_state.reset();
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = read_pack_file_checked(Path::new(&options.archive_path))?;
        let app_clone = app.clone();
        install_pack_bytes_with_store(
            &svc.store,
            &bytes,
            &options,
            "file_import",
            None,
            false,
            &cancel,
            move |processed, total, item| {
                let _ = app_clone.emit(
                    "pack-install-progress",
                    PackInstallProgressPayload {
                        processed,
                        total,
                        current_item: item.to_string(),
                        phase: "installing".to_string(),
                    },
                );
            },
        )
    })
    .await
    .map_err(|e| format!("Pack install task failed: {e}"))?
}

#[tauri::command]
pub fn pack_cancel_install(cancel_state: State<'_, PackInstallCancelState>) {
    cancel_state.cancel();
}

#[tauri::command(async)]
pub async fn pack_inspect_export(
    collection_id: Option<String>,
    icon_ids: Option<Vec<String>>,
    include_entire_library: Option<bool>,
    state: State<'_, UndoManagerState>,
) -> Result<PackExportInspection, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        inspect_export_with_store(
            &svc.store,
            collection_id.as_deref(),
            &icon_ids.unwrap_or_default(),
            include_entire_library.unwrap_or(false),
        )
    })
    .await
    .map_err(|e| format!("Pack export inspect task failed: {e}"))?
}

#[tauri::command(async)]
pub async fn pack_export_archive(
    options: PackExportOptions,
    state: State<'_, UndoManagerState>,
) -> Result<PackExportReport, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || export_pack_with_store(&svc.store, &options))
        .await
        .map_err(|e| format!("Pack export task failed: {e}"))?
}

#[tauri::command(async)]
pub async fn pack_list_installed(
    state: State<'_, UndoManagerState>,
) -> Result<Vec<InstalledPackSummary>, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || list_installed_packs_with_store(&svc.store))
        .await
        .map_err(|e| format!("Pack list task failed: {e}"))?
}

#[tauri::command(async)]
pub async fn pack_set_state(
    pack_id: String,
    enabled: bool,
    hidden: bool,
    app: AppHandle,
    state: State<'_, UndoManagerState>,
) -> Result<(), String> {
    let svc = state.inner().clone();
    let res_dir = app.path().resource_dir().ok();
    tauri::async_runtime::spawn_blocking(move || {
        set_pack_state_with_store(&svc.store, &pack_id, enabled, hidden)?;
        let _ = sync_active_context_menu_pins(&svc.store, res_dir.as_deref());
        Ok(())
    })
    .await
    .map_err(|e| format!("Pack state update failed: {e}"))?
}

#[tauri::command(async)]
pub async fn pack_detach_icon(
    icon_id: String,
    state: State<'_, UndoManagerState>,
) -> Result<(), String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || detach_pack_icon_with_store(&svc.store, &icon_id))
        .await
        .map_err(|e| format!("Pack icon detach failed: {e}"))?
}

#[tauri::command(async)]
pub async fn pack_uninstall(
    pack_id: String,
    keep_customized: Option<bool>,
    app: AppHandle,
    state: State<'_, UndoManagerState>,
) -> Result<InstalledPackUninstallReport, String> {
    let svc = state.inner().clone();
    let res_dir = app.path().resource_dir().ok();
    tauri::async_runtime::spawn_blocking(move || {
        let report =
            uninstall_pack_with_store(&svc.store, &pack_id, keep_customized.unwrap_or(true))?;
        let _ = sync_active_context_menu_pins(&svc.store, res_dir.as_deref());
        Ok(report)
    })
    .await
    .map_err(|e| format!("Pack uninstall task failed: {e}"))?
}

#[tauri::command(async)]
pub async fn pack_list_builtin(
    state: State<'_, UndoManagerState>,
) -> Result<Vec<BuiltinPackSummary>, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || list_builtin_packs_with_store(&svc.store))
        .await
        .map_err(|e| format!("Built-in pack list task failed: {e}"))?
}

#[tauri::command(async)]
pub async fn pack_install_builtin(
    pack_id: String,
    conflict_strategy: Option<String>,
    state: State<'_, UndoManagerState>,
    cancel_state: State<'_, PackInstallCancelState>,
) -> Result<PackInstallReport, String> {
    let svc = state.inner().clone();
    let cancel = cancel_state.reset();
    tauri::async_runtime::spawn_blocking(move || {
        install_builtin_pack_with_store(
            &svc.store,
            &pack_id,
            conflict_strategy.as_deref().unwrap_or("update"),
            &cancel,
        )
    })
    .await
    .map_err(|e| format!("Built-in pack install failed: {e}"))?
}

#[tauri::command(async)]
pub async fn pack_browse_community(
    index_source: Option<String>,
    search: Option<String>,
    tag: Option<String>,
    state: State<'_, UndoManagerState>,
) -> Result<CommunityBrowseResponse, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        browse_community_catalog_with_store(
            &svc.store,
            index_source.as_deref(),
            search.as_deref(),
            tag.as_deref(),
            None,
        )
    })
    .await
    .map_err(|e| format!("Community catalog browse failed: {e}"))?
}

#[tauri::command(async)]
pub async fn pack_install_community(
    pack_id: String,
    index_source: Option<String>,
    conflict_strategy: Option<String>,
    app: AppHandle,
    state: State<'_, UndoManagerState>,
    cancel_state: State<'_, PackInstallCancelState>,
) -> Result<PackInstallReport, String> {
    let svc = state.inner().clone();
    let cancel = cancel_state.reset();
    let app_clone = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        install_community_pack_with_progress(
            &svc.store,
            &pack_id,
            index_source.as_deref(),
            conflict_strategy.as_deref().unwrap_or("update"),
            None,
            &cancel,
            move |processed, total, item| {
                let _ = app_clone.emit(
                    "pack-install-progress",
                    PackInstallProgressPayload {
                        processed,
                        total,
                        current_item: item.to_string(),
                        phase: "installing".to_string(),
                    },
                );
            },
        )
    })
    .await
    .map_err(|e| format!("Community pack install failed: {e}"))?
}

fn emit_progress_throttled(
    app: &AppHandle,
    last_emit: &mut std::time::Instant,
    phase: &str,
    processed: usize,
    total: usize,
    current: &Path,
) {
    if processed == 1 || processed == total || last_emit.elapsed().as_millis() >= 50 {
        *last_emit = std::time::Instant::now();
        let _ = app.emit(
            "operation-progress",
            OperationProgressPayload {
                processed,
                total,
                current_folder: current.to_string_lossy().into_owned(),
                phase: phase.to_string(),
            },
        );
    }
}

#[tauri::command(async)]
#[allow(clippy::too_many_arguments)]
pub async fn apply_icon_tracked(
    folder_path: String,
    icon_path: String,
    recursive: Option<bool>,
    portable: Option<bool>,
    design_json: Option<String>,
    source_icon_id: Option<String>,
    app: AppHandle,
    state: State<'_, UndoManagerState>,
    cancel_state: State<'_, OperationCancelState>,
) -> Result<BatchOperationResult, String> {
    apply_icon_batch_tracked(
        vec![folder_path],
        icon_path,
        recursive,
        portable,
        design_json,
        source_icon_id,
        app,
        state,
        cancel_state,
    )
    .await
}

#[tauri::command(async)]
#[allow(clippy::too_many_arguments)]
pub async fn apply_icon_batch_tracked(
    folder_paths: Vec<String>,
    icon_path: String,
    recursive: Option<bool>,
    portable: Option<bool>,
    design_json: Option<String>,
    source_icon_id: Option<String>,
    app: AppHandle,
    state: State<'_, UndoManagerState>,
    cancel_state: State<'_, OperationCancelState>,
) -> Result<BatchOperationResult, String> {
    let service = state.inner().clone();
    let cancel = cancel_state.reset();
    let is_rec = recursive.unwrap_or(false);
    let is_portable = portable.unwrap_or(false);
    let roots: Vec<PathBuf> = folder_paths
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect();

    tauri::async_runtime::spawn_blocking(move || {
        let mut last_emit = std::time::Instant::now() - Duration::from_secs(1);
        execute_tracked_apply_batch_with_store(
            &service.store,
            &roots,
            &icon_path,
            is_rec,
            is_portable,
            design_json.as_deref(),
            source_icon_id.as_deref(),
            &cancel,
            |_| Ok(()),
            |processed, total, current| {
                emit_progress_throttled(&app, &mut last_emit, "apply", processed, total, current);
            },
        )
    })
    .await
    .map_err(|e| format!("Background task error: {e}"))?
}

#[tauri::command(async)]
pub async fn restore_icon_tracked(
    folder_path: String,
    recursive: Option<bool>,
    app: AppHandle,
    state: State<'_, UndoManagerState>,
    cancel_state: State<'_, OperationCancelState>,
) -> Result<BatchOperationResult, String> {
    restore_icon_batch_tracked(vec![folder_path], recursive, app, state, cancel_state).await
}

#[tauri::command(async)]
pub async fn restore_icon_batch_tracked(
    folder_paths: Vec<String>,
    recursive: Option<bool>,
    app: AppHandle,
    state: State<'_, UndoManagerState>,
    cancel_state: State<'_, OperationCancelState>,
) -> Result<BatchOperationResult, String> {
    let service = state.inner().clone();
    let cancel = cancel_state.reset();
    let is_rec = recursive.unwrap_or(false);
    let roots: Vec<PathBuf> = folder_paths
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect();

    tauri::async_runtime::spawn_blocking(move || {
        let mut last_emit = std::time::Instant::now() - Duration::from_secs(1);
        execute_tracked_restore_batch_with_store(
            &service.store,
            &roots,
            is_rec,
            &cancel,
            |_| Ok(()),
            |processed, total, current| {
                emit_progress_throttled(&app, &mut last_emit, "restore", processed, total, current);
            },
        )
    })
    .await
    .map_err(|e| format!("Background task error: {e}"))?
}

#[tauri::command]
pub fn cancel_current_operation(
    cancel_state: State<'_, OperationCancelState>,
) -> Result<(), String> {
    cancel_state.cancel();
    Ok(())
}

#[tauri::command(async)]
pub async fn undo_last(
    force: Option<bool>,
    state: State<'_, UndoManagerState>,
) -> Result<UndoActionOutcome, String> {
    let service = state.inner().clone();
    let force_flag = force.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        execute_undo_op_with_store(&service.store, None, force_flag)
    })
    .await
    .map_err(|e| format!("Undo task error: {e}"))?
}

#[tauri::command(async)]
pub async fn redo_last(
    force: Option<bool>,
    state: State<'_, UndoManagerState>,
) -> Result<UndoActionOutcome, String> {
    let service = state.inner().clone();
    let force_flag = force.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        execute_redo_with_store(&service.store, force_flag)
    })
    .await
    .map_err(|e| format!("Redo task error: {e}"))?
}

#[tauri::command(async)]
pub async fn undo_specific(
    entry_id: String,
    force: Option<bool>,
    state: State<'_, UndoManagerState>,
) -> Result<UndoActionOutcome, String> {
    let service = state.inner().clone();
    let force_flag = force.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        execute_undo_op_with_store(&service.store, Some(&entry_id), force_flag)
    })
    .await
    .map_err(|e| format!("Selective undo task error: {e}"))?
}

#[tauri::command(async)]
pub async fn recover_interrupted_operation(
    operation_id: String,
    strategy: String,
    state: State<'_, UndoManagerState>,
) -> Result<BatchOperationResult, String> {
    let service = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        recover_interrupted_with_store(&service.store, &operation_id, &strategy)
    })
    .await
    .map_err(|e| format!("Recovery task error: {e}"))?
}

#[tauri::command(async)]
pub async fn dismiss_history_entry(
    operation_id: String,
    state: State<'_, UndoManagerState>,
) -> Result<(), String> {
    let service = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.store.archive_operation(&operation_id))
        .await
        .map_err(|e| format!("Dismiss task error: {e}"))?
}

#[tauri::command(async)]
pub async fn get_undo_state(state: State<'_, UndoManagerState>) -> Result<UndoStateInfo, String> {
    let service = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || build_undo_state_info(&service))
        .await
        .map_err(|e| format!("Get undo state error: {e}"))?
}
