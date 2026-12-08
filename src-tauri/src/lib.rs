pub mod cli;
pub mod commands;
pub mod shell;

use commands::color_icons::{
    generate_color_icon, get_default_folder_preview, list_preset_colors,
};
use commands::context_menu::{
    apply_startup_context_menu_sync, get_context_menu_status, set_context_menu_mode,
};
use commands::folder_icon::{
    LaunchFolderState, apply_icon, get_current_icon, get_folder_current_icon_preview,
    restore_icon, take_launch_folder,
};
use commands::icon_convert::{convert_image_to_icon, get_icon_preview_data_url};
use commands::icon_library::{
    clear_icon_cache, download_and_convert_icon, fetch_collections, fetch_icons,
    fetch_sticker_collections, fetch_stickers,
};
use commands::undo::{
    UndoManager, UndoManagerState, apply_icon_tracked, get_undo_state, redo_last,
    restore_icon_tracked, undo_last, undo_specific,
};
use commands::icon_designer::generate_designed_icon;
use commands::icon_repair::repair_icon_cache;
use commands::window_theme::set_window_theme;
use std::sync::Mutex;
use tauri::{Emitter, Manager};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let args: Vec<String> = std::env::args_os()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let cli_action = cli::parse_cli_args(&args);
    match cli::execute_headless_action(&cli_action) {
        Ok(true) => return,
        Err(err) => {
            eprintln!("FolderPainter CLI error: {}", err);
            return;
        }
        Ok(false) => {}
    }

    let initial_folder = match cli_action {
        cli::CliAction::OpenFolder(folder) => Some(folder),
        _ => None,
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
            if let cli::CliAction::OpenFolder(folder) = cli::parse_cli_args(&argv) {
                let _ = app.emit("open-folder-request", folder);
            }
        }))
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(Mutex::new(UndoManager::new()) as UndoManagerState)
        .manage(LaunchFolderState(Mutex::new(initial_folder)))
        .setup(|app| {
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
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Focused(true) = event {
                let state: tauri::State<'_, UndoManagerState> = window.state();
                if let Ok(mut manager) = state.lock() {
                    if manager.sync_from_disk() {
                        let _ = window.emit("history-updated", ());
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            apply_icon,
            restore_icon,
            get_current_icon,
            get_folder_current_icon_preview,
            list_preset_colors,
            generate_color_icon,
            get_default_folder_preview,
            convert_image_to_icon,
            get_icon_preview_data_url,
            apply_icon_tracked,
            restore_icon_tracked,
            undo_last,
            redo_last,
            undo_specific,
            get_undo_state,
            fetch_collections,
            fetch_icons,
            fetch_sticker_collections,
            fetch_stickers,
            download_and_convert_icon,
            clear_icon_cache,
            repair_icon_cache,
            generate_designed_icon,
            set_window_theme,
            take_launch_folder,
            get_context_menu_status,
            set_context_menu_mode,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
