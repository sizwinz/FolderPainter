use crate::commands::color_icons::{
    generate_color_icon, get_default_folder_preview, list_preset_colors,
};
use crate::commands::context_menu::{
    apply_startup_context_menu_sync, get_context_menu_customization, get_context_menu_status,
    refresh_explorer_shell, reorder_pinned_menu_icons, save_context_menu_customization,
    set_context_menu_mode, unpin_missing_menu_icons,
};
use crate::commands::folder_icon::{
    LaunchFolderState, LaunchImportState, get_current_icon, get_folder_current_design,
    get_folder_current_icon_preview, take_launch_folder, take_launch_import_folder,
};
use crate::commands::icon_convert::{convert_image_to_icon, get_icon_preview_data_url};
use crate::commands::icon_designer::generate_designed_icon;
use crate::commands::icon_import::ImportCancelState;
use crate::commands::icon_library::{
    OfflinePackCancelState, cancel_offline_pack_download, clear_icon_cache,
    delete_offline_downloaded_collection, download_and_convert_icon,
    download_gallery_collection_offline, fetch_collections, fetch_icons,
    list_offline_downloaded_collections, open_offline_pack_folder,
};
use crate::commands::icon_repair::repair_icon_cache;
use crate::commands::iconify::{
    delete_offline_iconify_set, download_iconify_set_offline, list_offline_iconify_sets,
    online_list_icon_sets, online_search_icons,
};
use crate::commands::library::{
    get_portable_status, library_add_to_collection, library_browse_catalog, library_bulk_import,
    library_cancel_import, library_clear_disposable_cache, library_create_collection,
    library_delete_collection, library_delete_icons, library_discover_legacy_icons,
    library_get_cache_stats, library_get_deletion_impact, library_get_icon, library_get_settings,
    library_import_legacy_icons, library_list_collections, library_list_providers,
    library_move_between_collections, library_preview_import, library_query_icons,
    library_remove_from_collection, library_rename_icon, library_reorder_collections,
    library_save_catalog_item, library_save_color_icon, library_save_designed_icon,
    library_save_gallery_icon, library_save_settings, library_set_favorites,
    library_set_icon_pinned, library_set_provider_preferences, library_update_collection,
    library_update_designed_icon,
};
use crate::commands::packs::{
    PackInstallCancelState, pack_browse_community, pack_cancel_install, pack_detach_icon,
    pack_export_archive, pack_inspect_export, pack_install_archive, pack_install_builtin,
    pack_install_community, pack_list_builtin, pack_list_installed, pack_preview_archive,
    pack_set_state, pack_uninstall,
};
use crate::commands::system_fonts::list_system_fonts;
use crate::commands::undo::{
    OperationCancelState, StorageService, UndoManagerState, apply_icon_batch_tracked,
    apply_icon_tracked, cancel_current_operation, dismiss_history_entry, get_undo_state,
    recover_interrupted_operation, redo_last, restore_icon_batch_tracked, restore_icon_tracked,
    undo_last, undo_specific,
};
use crate::commands::window_theme::{
    ThemeMode, apply_window_theme, parse_theme, set_window_theme, sync_native_window_frame,
};
use std::sync::{Arc, Mutex};
use tauri::{Emitter, Manager};

pub trait AppStateRegistrar: Sized {
    fn register_state<T: Send + Sync + 'static>(self, state: T) -> Self;
}

impl<R: tauri::Runtime> AppStateRegistrar for tauri::Builder<R> {
    fn register_state<T: Send + Sync + 'static>(self, state: T) -> Self {
        self.manage(state)
    }
}

pub struct InitialLaunchPaths {
    pub folder: Option<String>,
    pub import_folder: Option<String>,
}

pub fn manage_app_states<S: AppStateRegistrar>(
    registrar: S,
    storage_service: UndoManagerState,
    cancel_state: OperationCancelState,
    import_cancel_state: ImportCancelState,
    pack_cancel_state: PackInstallCancelState,
    offline_pack_cancel_state: OfflinePackCancelState,
    launch_paths: InitialLaunchPaths,
) -> S {
    registrar
        .register_state(storage_service)
        .register_state(cancel_state)
        .register_state(import_cancel_state)
        .register_state(pack_cancel_state)
        .register_state(offline_pack_cancel_state)
        .register_state(LaunchFolderState(Mutex::new(launch_paths.folder)))
        .register_state(LaunchImportState(Mutex::new(launch_paths.import_folder)))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let args: Vec<String> = std::env::args_os()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let cli_action = cli::parse_cli_args(&args);
    if let Some(exit_code) = cli::run_gui_headless_dispatch(&cli_action) {
        if exit_code != 0 {
            std::process::exit(exit_code);
        }
        return;
    }

    let (initial_folder, initial_import_folder) = match cli_action {
        cli::CliAction::OpenFolder(folder) => (Some(folder), None),
        cli::CliAction::ImportFolder { folder } => (None, Some(folder.unwrap_or_default())),
        _ => (None, None),
    };

    let storage_service = Arc::new(StorageService::open_default());
    let cancel_state = OperationCancelState::default();
    let import_cancel_state = ImportCancelState::default();
    let pack_cancel_state = PackInstallCancelState::default();
    let offline_pack_cancel_state = OfflinePackCancelState::default();

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
            match cli::parse_cli_args(&argv) {
                cli::CliAction::OpenFolder(folder) => {
                    let launch_state: tauri::State<'_, LaunchFolderState> = app.state();
                    if let Ok(mut guard) = launch_state.0.lock() {
                        *guard = Some(folder.clone());
                    }
                    let _ = app.emit("open-folder-request", folder);
                }
                cli::CliAction::ImportFolder { folder } => {
                    let payload = folder.unwrap_or_default();
                    let import_state: tauri::State<'_, LaunchImportState> = app.state();
                    if let Ok(mut guard) = import_state.0.lock() {
                        *guard = Some(payload.clone());
                    }
                    let _ = app.emit("import-folder-request", payload);
                }
                _ => {}
            }
        }))
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init());

    manage_app_states(
        builder,
        storage_service,
        cancel_state,
        import_cancel_state,
        pack_cancel_state,
        offline_pack_cancel_state,
        InitialLaunchPaths {
            folder: initial_folder,
            import_folder: initial_import_folder,
        },
    )
    .setup(|app| {
        let storage_state = app.state::<UndoManagerState>();
        let portable_webview_dir =
            crate::storage::portable::portable_webview_data_dir(&storage_state.store.paths);
        if let Some(win_cfg) = app.config().app.windows.first().cloned() {
            let mut win_builder = tauri::WebviewWindowBuilder::from_config(app.handle(), &win_cfg)?;
            if let Some(dir) = portable_webview_dir {
                std::fs::create_dir_all(&dir)?;
                win_builder = win_builder.data_directory(dir);
            }
            let window = win_builder.build()?;
            let mode = storage_state
                .store
                .get_library_settings()
                .ok()
                .and_then(|s| parse_theme(&s.theme).ok())
                .unwrap_or(ThemeMode::Light);
            apply_window_theme(&window.as_ref().window(), mode);
        } else if let Some(window) = app.get_webview_window("main") {
            let mode = storage_state
                .store
                .get_library_settings()
                .ok()
                .and_then(|s| parse_theme(&s.theme).ok())
                .unwrap_or(ThemeMode::Light);
            apply_window_theme(&window.as_ref().window(), mode);
        }
        let res_dir = app.path().resource_dir().ok();
        std::thread::spawn(move || {
            apply_startup_context_menu_sync(
                cfg!(debug_assertions),
                res_dir.as_deref(),
                env!("CARGO_PKG_VERSION"),
            );
        });
        Ok(())
    })
    .on_window_event(|window, event| match event {
        tauri::WindowEvent::Focused(true) => {
            let _ = window.emit("history-updated", ());
        }
        tauri::WindowEvent::ThemeChanged(new_theme) => {
            sync_native_window_frame(window, matches!(new_theme, tauri::Theme::Dark));
        }
        _ => {}
    })
    .invoke_handler(tauri::generate_handler![
        get_current_icon,
        get_folder_current_design,
        get_folder_current_icon_preview,
        list_preset_colors,
        generate_color_icon,
        get_default_folder_preview,
        convert_image_to_icon,
        get_icon_preview_data_url,
        apply_icon_tracked,
        apply_icon_batch_tracked,
        restore_icon_tracked,
        restore_icon_batch_tracked,
        cancel_current_operation,
        undo_last,
        redo_last,
        undo_specific,
        recover_interrupted_operation,
        dismiss_history_entry,
        get_undo_state,
        fetch_collections,
        fetch_icons,
        download_and_convert_icon,
        download_gallery_collection_offline,
        cancel_offline_pack_download,
        list_offline_downloaded_collections,
        delete_offline_downloaded_collection,
        open_offline_pack_folder,
        clear_icon_cache,
        repair_icon_cache,
        generate_designed_icon,
        set_window_theme,
        take_launch_folder,
        take_launch_import_folder,
        get_context_menu_status,
        set_context_menu_mode,
        get_context_menu_customization,
        save_context_menu_customization,
        reorder_pinned_menu_icons,
        unpin_missing_menu_icons,
        refresh_explorer_shell,
        get_portable_status,
        library_query_icons,
        library_get_icon,
        library_rename_icon,
        library_set_favorites,
        library_set_icon_pinned,
        library_get_deletion_impact,
        library_delete_icons,
        library_list_collections,
        library_create_collection,
        library_update_collection,
        library_reorder_collections,
        library_delete_collection,
        library_add_to_collection,
        library_remove_from_collection,
        library_move_between_collections,
        library_save_color_icon,
        library_save_designed_icon,
        library_update_designed_icon,
        library_preview_import,
        library_bulk_import,
        library_cancel_import,
        library_list_providers,
        library_set_provider_preferences,
        library_get_settings,
        library_save_settings,
        library_browse_catalog,
        library_save_catalog_item,
        library_clear_disposable_cache,
        library_get_cache_stats,
        library_discover_legacy_icons,
        library_import_legacy_icons,
        library_save_gallery_icon,
        list_system_fonts,
        pack_preview_archive,
        pack_install_archive,
        pack_cancel_install,
        pack_inspect_export,
        pack_export_archive,
        pack_list_installed,
        pack_set_state,
        pack_detach_icon,
        pack_uninstall,
        pack_list_builtin,
        pack_install_builtin,
        pack_browse_community,
        pack_install_community,
        online_list_icon_sets,
        online_search_icons,
        download_iconify_set_offline,
        list_offline_iconify_sets,
        delete_offline_iconify_set,
    ])
    .run(tauri::generate_context!())
    .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::paths::AppPaths;
    use std::any::TypeId;
    use std::collections::HashSet;

    #[derive(Default)]
    struct UniqueStateTypeTracker(HashSet<TypeId>);

    impl AppStateRegistrar for UniqueStateTypeTracker {
        fn register_state<T: Send + Sync + 'static>(mut self, _state: T) -> Self {
            let tid = TypeId::of::<T>();
            assert!(
                self.0.insert(tid),
                "Duplicate managed Tauri state type registered: {}",
                std::any::type_name::<T>()
            );
            self
        }
    }

    #[test]
    fn test_take_launch_folder_clears_state() {
        let state = LaunchFolderState(Mutex::new(Some(r"C:\Projects\Demo".to_string())));
        assert_eq!(
            commands::folder_icon::take_launch_folder_inner(&state),
            Some(r"C:\Projects\Demo".to_string())
        );
        assert_eq!(
            commands::folder_icon::take_launch_folder_inner(&state),
            None
        );
    }

    #[test]
    fn test_app_builder_manages_all_states_without_type_collision() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
        let svc = Arc::new(StorageService::open_with_paths(paths));
        let tracker = manage_app_states(
            UniqueStateTypeTracker::default(),
            svc,
            OperationCancelState::default(),
            ImportCancelState::default(),
            PackInstallCancelState::default(),
            OfflinePackCancelState::default(),
            InitialLaunchPaths {
                folder: None,
                import_folder: None,
            },
        );
        assert_eq!(tracker.0.len(), 7);
    }
}
