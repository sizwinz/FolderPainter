pub mod color_icons;
pub mod folder_icon;
pub mod icon_convert;
pub mod icon_library;
pub mod undo;
pub mod window_theme;
pub mod nsis_assets;
pub mod icon_repair;
pub mod icon_designer;
pub mod system_fonts;
pub mod folder_menu;

fn data_dir() -> Option<std::path::PathBuf> {
    #[cfg(debug_assertions)]
    if let Some(path) = std::env::var_os("FOLDERPAINTER_DEV_DATA_DIR") {
        return Some(path.into());
    }
    dirs::data_local_dir().map(|path| path.join("FolderPainter"))
}

pub async fn run_blocking<T: Send + 'static>(
    task: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|error| error.to_string())?
}
