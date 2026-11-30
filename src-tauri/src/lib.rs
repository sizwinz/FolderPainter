pub mod commands;
pub mod shell;

use commands::color_icons::{
    generate_color_icon, get_default_folder_preview, list_preset_colors,
};
use commands::folder_icon::{apply_icon, get_current_icon, get_folder_current_icon_preview, restore_icon};
use commands::icon_convert::{convert_image_to_icon, get_icon_preview_data_url};
use commands::icon_library::{
    clear_icon_cache, download_and_convert_icon, fetch_collections, fetch_icons,
    fetch_sticker_collections, fetch_stickers, load_sticker_image,
};
use commands::undo::{
    UndoManager, UndoManagerState, apply_icon_tracked, get_undo_state, redo_last,
    restore_icon_tracked, undo_last, undo_specific,
};
use commands::icon_designer::{generate_designed_icon, save_designed_icon};
use commands::system_fonts::list_system_fonts;
use commands::icon_repair::repair_icon_cache;
use commands::window_theme::set_window_theme;
use std::sync::Mutex;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let context = tauri::generate_context!();
    #[cfg(debug_assertions)]
    let context = {
        let mut context = context;
        // WebView2 ignores environment-supplied browser arguments on elevated hosts.
        if let Some(port) = std::env::var("FOLDERPAINTER_E2E_PORT")
            .ok()
            .and_then(|value| value.parse::<u16>().ok())
            .filter(|port| *port >= 1024)
        {
            if let Some(window) = context.config_mut().app.windows.first_mut() {
                let arguments = window.additional_browser_args.get_or_insert_with(String::new);
                arguments.push_str(&format!(
                    " --remote-debugging-address=127.0.0.1 --remote-debugging-port={port}"
                ));
            }
        }
        context
    };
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
            save_designed_icon,
            list_system_fonts,
            load_sticker_image,
            set_window_theme,
        ])
        .run(context)
        .expect("error while running tauri application");
}
