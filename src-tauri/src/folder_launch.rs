use std::{ffi::OsString, path::Path, sync::Mutex};

use tauri::State;

pub struct FolderLaunch(pub Mutex<Option<String>>);

pub fn edit_folder_arg(args: impl IntoIterator<Item = OsString>) -> Option<String> {
    let mut args = args.into_iter().skip(1);
    if args.next()? != "--edit-folder" {
        return None;
    }
    let folder = args.next()?;
    if args.next().is_some() || !Path::new(&folder).is_absolute() {
        return None;
    }
    folder.into_string().ok()
}

#[tauri::command]
pub fn take_folder_launch(pending: State<'_, FolderLaunch>) -> Option<String> {
    pending.0.lock().ok()?.take()
}

#[cfg(windows)]
pub fn forward_folder_launch(app: &tauri::AppHandle, args: Vec<String>) {
    use tauri::{Emitter, Manager};

    if let Some(folder) = edit_folder_arg(args.into_iter().map(OsString::from)) {
        if let Ok(mut pending) = app.state::<FolderLaunch>().0.lock() {
            *pending = Some(folder);
        }
        let _ = app.emit_to("main", "folder-edit-requested", ());
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}
