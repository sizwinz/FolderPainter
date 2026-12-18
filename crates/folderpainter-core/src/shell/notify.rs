use std::path::{Path, PathBuf};

#[cfg(windows)]
use windows::Win32::Foundation::{CloseHandle, RPC_E_CHANGED_MODE};
#[cfg(windows)]
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_DELETE,
    FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_WRITE_ATTRIBUTES, OPEN_EXISTING, SetFileTime,
};
#[cfg(windows)]
use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize, IServiceProvider,
};
#[cfg(windows)]
use windows::Win32::System::Variant::{VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_I4};
#[cfg(windows)]
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
#[cfg(windows)]
use windows::Win32::UI::Shell::{
    FCS_FORCEWRITE, FCSM_ICONFILE, IShellBrowser, IShellView, IShellWindows, IWebBrowserApp,
    SHCNE_ASSOCCHANGED, SHCNE_ATTRIBUTES, SHCNE_DELETE, SHCNE_ID, SHCNE_UPDATEDIR,
    SHCNE_UPDATEITEM, SHCNF_FLUSH, SHCNF_FLUSHNOWAIT, SHCNF_IDLIST, SHCNF_PATHW, SHChangeNotify,
    SHFILEINFOW, SHFOLDERCUSTOMSETTINGS, SHGFI_ICON, SHGFI_PIDL, SHGFI_SYSICONINDEX,
    SHGetFileInfoW, SHGetSetFolderCustomSettings, SHILCreateFromPath, SID_STopLevelBrowser,
    SWC_DESKTOP, SWFO_NEEDDISPATCH, ShellWindows,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::DestroyIcon;
#[cfg(windows)]
use windows::core::{HSTRING, Interface, PCWSTR, PWSTR};

fn percent_decode_bytes(input: &str) -> Vec<u8> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(val) = u8::from_str_radix(hex_str, 16)
        {
            out.push(val);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

fn normalize_windows_dir_str(raw: &str) -> String {
    let mut s = raw.trim().replace('/', "\\");
    while s.ends_with('\\') && !(s.len() == 3 && s.as_bytes()[1] == b':') {
        s.pop();
    }
    s.to_ascii_lowercase()
}

pub fn decode_file_url_path(url: &str) -> Option<String> {
    let trimmed = url.trim();
    let rest = if let Some(after) = trimmed
        .get(..8)
        .filter(|p| p.eq_ignore_ascii_case("file:///"))
        .map(|_| &trimmed[8..])
    {
        after
    } else {
        let after = trimmed
            .get(..7)
            .filter(|p| p.eq_ignore_ascii_case("file://"))
            .map(|_| &trimmed[7..])?;
        let decoded = String::from_utf8_lossy(&percent_decode_bytes(after)).replace('/', "\\");
        let mut unc = format!(r"\\{}", decoded.trim_start_matches('\\'));
        while unc.ends_with('\\') {
            unc.pop();
        }
        return if unc.len() > 2 { Some(unc) } else { None };
    };

    let decoded = String::from_utf8_lossy(&percent_decode_bytes(rest)).replace('/', "\\");
    let mut cleaned = decoded.trim_start_matches('\\').to_string();
    while cleaned.ends_with('\\') && !(cleaned.len() == 3 && cleaned.as_bytes()[1] == b':') {
        cleaned.pop();
    }
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

pub fn should_refresh_shell_window_url(url_str: &str, target_folder: &Path) -> bool {
    if let Some(window_path) = decode_file_url_path(url_str) {
        return should_refresh_explorer_location(&window_path, target_folder);
    }
    let trimmed = url_str.trim();
    trimmed.is_empty() || trimmed.to_ascii_lowercase().starts_with("shell:")
}

pub fn is_desktop_location(folder: &Path) -> bool {
    let Some(parent) = folder.parent() else {
        return false;
    };
    if parent
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("Desktop"))
    {
        return true;
    }
    let parent_norm = normalize_windows_dir_str(&parent.to_string_lossy());
    if let Some(user_desktop) = dirs::desktop_dir()
        && normalize_windows_dir_str(&user_desktop.to_string_lossy()) == parent_norm
    {
        return true;
    }
    if let Some(public_root) = std::env::var_os("PUBLIC") {
        let public_desktop = PathBuf::from(public_root).join("Desktop");
        if normalize_windows_dir_str(&public_desktop.to_string_lossy()) == parent_norm {
            return true;
        }
    }
    false
}

pub fn sync_folder_custom_settings(folder: &Path, icon: Option<(&str, i32)>) {
    #[cfg(windows)]
    {
        if !folder.exists() {
            return;
        }
        let folder_w = HSTRING::from(folder.as_os_str());
        let mut icon_wide: Option<Vec<u16>> = None;
        let mut fcs = SHFOLDERCUSTOMSETTINGS {
            dwSize: std::mem::size_of::<SHFOLDERCUSTOMSETTINGS>() as u32,
            dwMask: FCSM_ICONFILE,
            ..Default::default()
        };
        if let Some((icon_path, icon_index)) = icon {
            let mut wide: Vec<u16> = icon_path.encode_utf16().collect();
            wide.push(0);
            fcs.pszIconFile = PWSTR(wide.as_mut_ptr());
            fcs.cchIconFile = 0;
            fcs.iIconIndex = icon_index;
            icon_wide = Some(wide);
        } else {
            fcs.pszIconFile = PWSTR::null();
            fcs.cchIconFile = 0;
            fcs.iIconIndex = 0;
        }
        unsafe {
            let _ = SHGetSetFolderCustomSettings(&mut fcs, &folder_w, FCS_FORCEWRITE);
        }
        drop(icon_wide);
    }
    #[cfg(not(windows))]
    {
        let _ = (folder, icon);
    }
}

pub fn should_refresh_explorer_location(window_path: &str, target_folder: &Path) -> bool {
    let win_norm = normalize_windows_dir_str(window_path);
    if win_norm.is_empty() {
        return false;
    }
    let target_norm = normalize_windows_dir_str(&target_folder.to_string_lossy());
    if win_norm == target_norm {
        return true;
    }
    if let Some(parent) = target_folder.parent() {
        let parent_norm = normalize_windows_dir_str(&parent.to_string_lossy());
        if win_norm == parent_norm {
            return true;
        }
    }
    false
}

fn touch_path_timestamp(target: &Path, is_directory: bool) {
    #[cfg(windows)]
    {
        if !target.exists() {
            return;
        }
        let wide = HSTRING::from(target.as_os_str());
        let flags = if is_directory {
            FILE_FLAG_BACKUP_SEMANTICS
        } else {
            Default::default()
        };
        unsafe {
            if let Ok(handle) = CreateFileW(
                &wide,
                FILE_WRITE_ATTRIBUTES.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                flags,
                None,
            ) {
                let now = std::time::SystemTime::now();
                if let Ok(duration) = now.duration_since(std::time::UNIX_EPOCH) {
                    let intervals = (duration.as_secs() + 11644473600) * 10_000_000
                        + (duration.subsec_nanos() as u64 / 100);
                    let file_time = windows::Win32::Foundation::FILETIME {
                        dwLowDateTime: (intervals & 0xFFFFFFFF) as u32,
                        dwHighDateTime: (intervals >> 32) as u32,
                    };
                    let _ = SetFileTime(handle, None, None, Some(&file_time));
                }
                let _ = CloseHandle(handle);
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (target, is_directory);
    }
}

pub fn touch_directory_timestamp(folder: &Path) {
    touch_path_timestamp(folder, true);
}

#[cfg(test)]
pub(crate) mod test_recorder {
    use std::cell::RefCell;
    use std::path::Path;

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct RecordedShellEvent {
        pub event: u32,
        pub flags: u32,
        pub target: Option<String>,
    }

    thread_local! {
        static EVENTS: RefCell<Vec<RecordedShellEvent>> = const { RefCell::new(Vec::new()) };
    }

    pub fn record(event: u32, flags: u32, target: Option<&Path>) {
        EVENTS.with(|cell| {
            let mut guard = cell.borrow_mut();
            guard.push(RecordedShellEvent {
                event,
                flags,
                target: target.map(|p| p.to_string_lossy().into_owned()),
            });
        });
    }

    pub fn take_all() -> Vec<RecordedShellEvent> {
        EVENTS.with(|cell| std::mem::take(&mut *cell.borrow_mut()))
    }
}

#[cfg(windows)]
fn emit_shell_notify(event: SHCNE_ID, path: &Path, flush: bool) {
    let flush_flag = if flush {
        SHCNF_FLUSH
    } else {
        SHCNF_FLUSHNOWAIT
    };
    #[cfg(test)]
    test_recorder::record(event.0, flush_flag.0, Some(path));
    let wide = HSTRING::from(path.as_os_str());
    let mut pidl: *mut ITEMIDLIST = core::ptr::null_mut();
    let pidl_ok = unsafe { SHILCreateFromPath(&wide, &mut pidl, None).is_ok() } && !pidl.is_null();
    if pidl_ok {
        unsafe {
            SHChangeNotify(event, SHCNF_IDLIST | flush_flag, Some(pidl.cast()), None);
            CoTaskMemFree(Some(pidl.cast()));
        }
    } else {
        unsafe {
            SHChangeNotify(
                event,
                SHCNF_PATHW | flush_flag,
                Some(wide.as_ptr() as *const _),
                None,
            );
        }
    }
}

#[cfg(windows)]
fn warm_shell_icon_cache(folder: &Path) {
    let wide = HSTRING::from(folder.as_os_str());
    let mut pidl: *mut ITEMIDLIST = core::ptr::null_mut();
    if unsafe { SHILCreateFromPath(&wide, &mut pidl, None).is_ok() } && !pidl.is_null() {
        let mut shfi = SHFILEINFOW::default();
        let ok = unsafe {
            SHGetFileInfoW(
                PCWSTR(pidl.cast()),
                FILE_FLAGS_AND_ATTRIBUTES(0),
                Some(&mut shfi),
                std::mem::size_of::<SHFILEINFOW>() as u32,
                SHGFI_PIDL | SHGFI_ICON | SHGFI_SYSICONINDEX,
            )
        };
        if ok != 0 && !shfi.hIcon.is_invalid() {
            unsafe {
                let _ = DestroyIcon(shfi.hIcon);
            }
        }
        unsafe {
            CoTaskMemFree(Some(pidl.cast()));
        }
    }
}

#[cfg(windows)]
struct ComApartmentGuard(bool);

#[cfg(windows)]
impl ComApartmentGuard {
    fn init_sta() -> Option<Self> {
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if hr.is_ok() {
            Some(Self(true))
        } else if hr == RPC_E_CHANGED_MODE {
            Some(Self(false))
        } else {
            None
        }
    }
}

#[cfg(windows)]
impl Drop for ComApartmentGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe {
                CoUninitialize();
            }
        }
    }
}

#[cfg(windows)]
fn refresh_matching_explorer_windows(folder: &Path) {
    let Some(_guard) = ComApartmentGuard::init_sta() else {
        return;
    };
    let Ok(windows): windows::core::Result<IShellWindows> =
        (unsafe { CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER) })
    else {
        return;
    };
    let Ok(count) = (unsafe { windows.Count() }) else {
        return;
    };

    for idx in 0..count {
        let index_var = VARIANT {
            Anonymous: VARIANT_0 {
                Anonymous: std::mem::ManuallyDrop::new(VARIANT_0_0 {
                    vt: VT_I4,
                    Anonymous: VARIANT_0_0_0 { lVal: idx },
                    ..Default::default()
                }),
            },
        };
        let Ok(disp) = (unsafe { windows.Item(&index_var) }) else {
            continue;
        };
        let Ok(browser) = disp.cast::<IWebBrowserApp>() else {
            continue;
        };
        let Ok(url_bstr) = (unsafe { browser.LocationURL() }) else {
            continue;
        };
        let url_str = url_bstr.to_string();
        if !should_refresh_shell_window_url(&url_str, folder) {
            continue;
        }

        let refreshed_view = browser
            .cast::<IServiceProvider>()
            .ok()
            .and_then(|sp| unsafe { sp.QueryService::<IShellBrowser>(&SID_STopLevelBrowser).ok() })
            .and_then(|sb| unsafe { sb.QueryActiveShellView().ok() })
            .map(|view: IShellView| unsafe { view.Refresh().is_ok() })
            .unwrap_or(false);

        if !refreshed_view {
            unsafe {
                let _ = browser.Refresh();
            }
        }
    }

    // Refresh desktop view if this folder lives on the user's or public Desktop
    if is_desktop_location(folder) {
        let empty_loc = VARIANT::default();
        let empty_root = VARIANT::default();
        let mut hwnd_out: i32 = 0;
        if let Ok(disp) = unsafe {
            windows.FindWindowSW(
                &empty_loc,
                &empty_root,
                SWC_DESKTOP,
                &mut hwnd_out,
                SWFO_NEEDDISPATCH,
            )
        } && let Ok(sp) = disp.cast::<IServiceProvider>()
            && let Ok(sb) = unsafe { sp.QueryService::<IShellBrowser>(&SID_STopLevelBrowser) }
            && let Ok(view) = unsafe { sb.QueryActiveShellView() }
        {
            unsafe {
                let _ = view.Refresh();
            }
        }
    }
}

pub fn refresh_folder_lightweight(folder: &Path) {
    #[cfg(windows)]
    {
        touch_path_timestamp(&folder.join("desktop.ini"), false);
        touch_directory_timestamp(folder);
        #[cfg(test)]
        test_recorder::record(SHCNE_UPDATEITEM.0, SHCNF_PATHW.0, Some(folder));
        let wide = HSTRING::from(folder.as_os_str());
        unsafe {
            SHChangeNotify(
                SHCNE_UPDATEITEM,
                SHCNF_PATHW,
                Some(wide.as_ptr() as *const _),
                None,
            );
        }
    }
    #[cfg(not(windows))]
    {
        let _ = folder;
    }
}

pub fn refresh_folder(folder: &Path) {
    #[cfg(windows)]
    {
        let ini_path = folder.join("desktop.ini");
        let ini_exists = ini_path.exists();
        if ini_exists {
            touch_path_timestamp(&ini_path, false);
        }
        touch_directory_timestamp(folder);

        if ini_exists {
            emit_shell_notify(SHCNE_UPDATEITEM, &ini_path, true);
        } else {
            #[cfg(test)]
            test_recorder::record(
                SHCNE_DELETE.0,
                (SHCNF_PATHW | SHCNF_FLUSH).0,
                Some(&ini_path),
            );
            let ini_wide = HSTRING::from(ini_path.as_os_str());
            unsafe {
                SHChangeNotify(
                    SHCNE_DELETE,
                    SHCNF_PATHW | SHCNF_FLUSH,
                    Some(ini_wide.as_ptr() as *const _),
                    None,
                );
            }
        }

        emit_shell_notify(SHCNE_ATTRIBUTES, folder, true);
        emit_shell_notify(SHCNE_UPDATEITEM, folder, true);
        emit_shell_notify(SHCNE_UPDATEDIR, folder, true);

        if let Some(parent) = folder.parent() {
            emit_shell_notify(SHCNE_UPDATEDIR, parent, true);
        }

        warm_shell_icon_cache(folder);
        refresh_matching_explorer_windows(folder);
    }
    #[cfg(not(windows))]
    {
        let _ = folder;
    }
}

pub fn broadcast_icon_repair() {
    #[cfg(all(windows, test))]
    test_recorder::record(SHCNE_ASSOCCHANGED.0, (SHCNF_IDLIST | SHCNF_FLUSH).0, None);
    #[cfg(windows)]
    unsafe {
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST | SHCNF_FLUSH, None, None);
    }
}

pub fn broadcast_icon_change_nonblocking() {
    #[cfg(all(windows, test))]
    test_recorder::record(
        SHCNE_ASSOCCHANGED.0,
        (SHCNF_IDLIST | SHCNF_FLUSHNOWAIT).0,
        None,
    );
    #[cfg(windows)]
    unsafe {
        SHChangeNotify(
            SHCNE_ASSOCCHANGED,
            SHCNF_IDLIST | SHCNF_FLUSHNOWAIT,
            None,
            None,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn test_touch_directory_timestamp_executes() {
        let temp_dir = std::env::temp_dir().join(format!(
            "test_touch_folder_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&temp_dir).unwrap();

        touch_directory_timestamp(&temp_dir);
        refresh_folder(&temp_dir);

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_decode_file_url_path_handles_spaces_and_unicode() {
        assert_eq!(
            decode_file_url_path("file:///D:/Projects/My%20Repositoris/FolderPainter"),
            Some(r"D:\Projects\My Repositoris\FolderPainter".to_string())
        );
        assert_eq!(
            decode_file_url_path("file:///C:/Users/Test/Caf%C3%A9%20%26%20Tea/"),
            Some(r"C:\Users\Test\Café & Tea".to_string())
        );
        assert_eq!(decode_file_url_path("https://example.com/foo"), None);
    }

    fn explorer_test_targets() -> impl Iterator<Item = &'static Path> {
        // Path::parent uses the host's path syntax. Use slashes for the shared
        // fixture and also retain a real backslash path on Windows.
        [
            "D:/Projects/My Repos/bundle/nsis",
            #[cfg(windows)]
            r"D:\Projects\My Repos\bundle\nsis",
        ]
        .into_iter()
        .map(Path::new)
    }

    #[test]
    fn test_should_refresh_explorer_location_matches_target_or_parent() {
        for target in explorer_test_targets() {
            assert!(should_refresh_explorer_location(
                r"D:\Projects\My Repos\bundle",
                target
            ));
            assert!(should_refresh_explorer_location(
                r"d:\projects\my repos\bundle\nsis\",
                target
            ));
            assert!(!should_refresh_explorer_location(
                r"D:\Projects\My Repos\other",
                target
            ));
        }
    }

    #[test]
    fn test_should_refresh_shell_window_url_covers_home_and_search_virtual_views() {
        for target in explorer_test_targets() {
            assert!(should_refresh_shell_window_url(
                "file:///D:/Projects/My%20Repos/bundle",
                target
            ));
            assert!(should_refresh_shell_window_url("", target));
            assert!(should_refresh_shell_window_url(
                "shell:::{f874310e-b6b7-47dc-bc84-b9e6b38f5903}",
                target
            ));
            assert!(!should_refresh_shell_window_url(
                "file:///D:/Projects/My%20Repos/other",
                target
            ));
        }
    }
}
