use crate::shell::{attributes, desktop_ini, notify};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RepairResult {
    RefreshRequested,
    FolderVerified,
    NoCustomIcon,
}

#[tauri::command(async)]
pub fn repair_icon_cache(folder_path: Option<String>) -> Result<RepairResult, String> {
    let Some(folder_path) = folder_path else {
        notify::broadcast_icon_repair();
        return Ok(RepairResult::RefreshRequested);
    };
    repair_folder_icon(Path::new(&folder_path))
}

fn repair_folder_icon(folder: &Path) -> Result<RepairResult, String> {
    if !folder.is_dir() {
        return Err(format!("Folder does not exist: {}", folder.display()));
    }
    let ini = folder.join("desktop.ini");
    let Some(icon) = desktop_ini::read_icon_location(folder)
        .map_err(|error| format!("Could not read {}: {error}", ini.display()))? else {
        notify::refresh_folders(&[folder.to_path_buf()]);
        return Ok(RepairResult::NoCustomIcon);
    };
    let resource = folder.join(expand_icon_path(&icon.path));
    if !resource.is_file() {
        return Err(format!("Saved icon file is missing: {}", resource.display()));
    }
    attributes::set_folder_system(folder)
        .map_err(|error| format!("Could not repair folder attributes for {}: {error}", folder.display()))?;
    desktop_ini::reapply_icon_resource(folder, &icon)
        .map_err(|error| format!("Could not repair {}: {error}", ini.display()))?;
    notify::notify_ini(folder, true, true);
    notify::refresh_folders(&[folder.to_path_buf()]);

    #[cfg(windows)]
    {
        let (actual, index) = notify::icon_location(folder)
            .map_err(|error| format!("Could not check the Windows icon for {}: {error}", folder.display()))?;
        if icon.index != index || !same_file_path(&resource, &actual) {
            return Err(format!(
                "Windows is using {},{} instead of the saved icon {},{}.",
                actual.display(), index, resource.display(), icon.index
            ));
        }
    }
    Ok(RepairResult::FolderVerified)
}

fn expand_icon_path(resource: &str) -> PathBuf {
    #[cfg(windows)]
    if resource.contains('%') {
        use std::ffi::OsString;
        use std::os::windows::ffi::OsStringExt;
        use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
        use windows::core::HSTRING;

        let resource = HSTRING::from(resource);
        let length = unsafe { ExpandEnvironmentStringsW(&resource, None) };
        if length > 0 {
            let mut expanded = vec![0; length as usize];
            let written = unsafe { ExpandEnvironmentStringsW(&resource, Some(&mut expanded)) };
            if written > 0 && written <= length {
                return PathBuf::from(OsString::from_wide(&expanded[..written as usize - 1]));
            }
        }
    }
    PathBuf::from(resource)
}

#[cfg(windows)]
fn same_file_path(expected: &Path, actual: &Path) -> bool {
    if expected.as_os_str().eq_ignore_ascii_case(actual.as_os_str()) {
        return true;
    }
    match (expected.canonicalize(), actual.canonicalize()) {
        (Ok(expected), Ok(actual)) => expected.as_os_str().eq_ignore_ascii_case(actual.as_os_str()),
        _ => false,
    }
}
