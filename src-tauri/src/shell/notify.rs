use std::path::{Path, PathBuf};

#[cfg(windows)]
mod shell {
    use super::*;
    use std::collections::HashSet;
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
    use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
        CoUninitialize, IServiceProvider,
    };
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::UI::Shell::{
        GPFIDL_DEFAULT, IFolderView, IPersistFolder2, IShellBrowser, IShellView, IShellWindows,
        SHCNE_ASSOCCHANGED, SHCNE_ATTRIBUTES, SHCNE_CREATE, SHCNE_DELETE, SHCNE_ID,
        SHCNE_UPDATEDIR, SHCNE_UPDATEITEM, SHCNF_FLAGS, SHCNF_FLUSH, SHCNF_IDLIST, SHCNF_PATHW,
        SHChangeNotify, SHFILEINFOW, SHGFI_ICONLOCATION, SHGetFileInfoW, SHGetPathFromIDListEx,
        SID_STopLevelBrowser, ShellWindows,
    };
    use windows::core::{HSTRING, Interface};

    struct ComApartment(bool);

    impl ComApartment {
        fn enter() -> windows::core::Result<Self> {
            let status = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            if status == RPC_E_CHANGED_MODE {
                // The caller's apartment is already initialized.
                return Ok(Self(false));
            }
            status.ok().map(|()| Self(true))
        }
    }

    impl Drop for ComApartment {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }

    fn notify_path(event: SHCNE_ID, path: &Path, flags: SHCNF_FLAGS) {
        let path = HSTRING::from(path.as_os_str());
        unsafe { SHChangeNotify(event, SHCNF_PATHW | flags, Some(path.as_ptr().cast()), None) };
    }

    pub fn notify_ini(folder: &Path, existed: bool, exists: bool) {
        let event = match (existed, exists) {
            (false, true) => SHCNE_CREATE,
            (true, false) => SHCNE_DELETE,
            (true, true) => SHCNE_UPDATEITEM,
            (false, false) => return,
        };
        notify_path(event, &folder.join("desktop.ini"), SHCNF_FLAGS(0));
    }

    pub fn refresh_folders(folders: &[PathBuf]) {
        if folders.is_empty() {
            return;
        }

        let mut views = HashSet::new();
        for folder in folders {
            notify_path(SHCNE_ATTRIBUTES, folder, SHCNF_FLAGS(0));
            notify_path(SHCNE_UPDATEITEM, folder, SHCNF_FLAGS(0));
            views.insert(folder.as_path());
            views.extend(folder.parent());
        }
        let mut dirs = views.iter().peekable();
        while let Some(dir) = dirs.next() {
            let flags = if dirs.peek().is_none() { SHCNF_FLUSH } else { SHCNF_FLAGS(0) };
            notify_path(SHCNE_UPDATEDIR, dir, flags);
        }
        let _ = refresh_open_views(&views);
    }

    fn refresh_open_views(folders: &HashSet<&Path>) -> windows::core::Result<()> {
        let _com = ComApartment::enter()?;
        let windows: IShellWindows = unsafe { CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)? };
        let paths: HashSet<_> = folders.iter().map(|path| path.to_string_lossy().to_lowercase()).collect();
        // Leave the user's other windows and tabs alone.
        for index in 0..unsafe { windows.Count()? } {
            if let Ok(view) = shell_view(&windows, index) {
                if let Ok(Some(path)) = view_folder(&view) {
                    if paths.contains(&path.to_string_lossy().to_lowercase()) {
                        let _ = unsafe { view.Refresh() };
                    }
                }
            }
        }
        Ok(())
    }

    fn shell_view(windows: &IShellWindows, index: i32) -> windows::core::Result<IShellView> {
        unsafe {
            let dispatch = windows.Item(&VARIANT::from(index))?;
            let services = dispatch.cast::<IServiceProvider>()?;
            let browser: IShellBrowser = services.QueryService(&SID_STopLevelBrowser)?;
            browser.QueryActiveShellView()
        }
    }

    fn view_folder(view: &IShellView) -> windows::core::Result<Option<PathBuf>> {
        let view = view.cast::<IFolderView>()?;
        let mut path = vec![0; 32_768];
        let found = unsafe {
            let item = view.GetFolder::<IPersistFolder2>()?.GetCurFolder()?;
            let found = SHGetPathFromIDListEx(item, &mut path, GPFIDL_DEFAULT).as_bool();
            CoTaskMemFree(Some(item.cast()));
            found
        };
        let path = path.split(|&ch| ch == 0).next().unwrap_or_default();
        Ok(found.then(|| PathBuf::from(OsString::from_wide(path))))
    }

    pub fn icon_location(folder: &Path) -> std::io::Result<(PathBuf, i32)> {
        let _com = ComApartment::enter().map_err(std::io::Error::other)?;
        let mut info = SHFILEINFOW::default();
        let result = unsafe {
            SHGetFileInfoW(&HSTRING::from(folder.as_os_str()), FILE_FLAGS_AND_ATTRIBUTES(0),
                Some(&mut info), std::mem::size_of::<SHFILEINFOW>() as u32, SHGFI_ICONLOCATION)
        };
        if result == 0 {
            return Err(std::io::Error::other("Windows did not return an icon location"));
        }
        let path = info.szDisplayName.split(|&ch| ch == 0).next().unwrap_or_default();
        Ok((PathBuf::from(OsString::from_wide(path)), info.iIcon))
    }

    pub fn broadcast_icon_repair() {
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST | SHCNF_FLUSH, None, None) };
    }
}

#[cfg(windows)]
pub use shell::{broadcast_icon_repair, icon_location, notify_ini, refresh_folders};

#[cfg(not(windows))]
pub fn notify_ini(_: &Path, _: bool, _: bool) {}

#[cfg(not(windows))]
pub fn refresh_folders(_: &[PathBuf]) {}

#[cfg(not(windows))]
pub fn broadcast_icon_repair() {}
