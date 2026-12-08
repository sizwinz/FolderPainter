pub mod cli;
pub mod commands;
pub mod shell;

use commands::color_icons::{
    generate_color_icon, get_default_folder_preview, list_preset_colors,
};
use commands::folder_icon::{apply_icon, get_current_icon, get_folder_current_icon_preview, restore_icon};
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let args: Vec<String> = std::env::args().collect();
    let cli_action = cli::parse_cli_args(&args);
    match cli::execute_headless_action(&cli_action) {
        Ok(true) => return,
        Err(err) => {
            eprintln!("FolderPainter CLI error: {}", err);
            return;
        }
        Ok(false) => {}
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(Mutex::new(UndoManager::new()) as UndoManagerState)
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
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
