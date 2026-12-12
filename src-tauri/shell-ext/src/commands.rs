use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use windows::core::{
    implement, Interface, OutRef, Ref, Result, BOOL, GUID, HRESULT, PCWSTR, PWSTR,
};
use windows::Win32::Foundation::{
    CloseHandle, E_FAIL, E_INVALIDARG, E_NOTIMPL, E_POINTER, S_FALSE, S_OK,
};
use windows::Win32::System::Com::{CoTaskMemFree, IBindCtx, IServiceProvider};
use windows::Win32::System::Ole::{IObjectWithSite, IObjectWithSite_Impl};
use windows::Win32::System::Threading::{
    CreateProcessW, CREATE_NO_WINDOW, PROCESS_INFORMATION, STARTUPINFOW,
};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    IEnumExplorerCommand, IEnumExplorerCommand_Impl, IExplorerCommand, IExplorerCommand_Impl,
    IFolderView, IPersistFolder2, IShellBrowser, IShellItem, IShellItemArray, IShellView,
    SHCreateItemFromIDList, SHStrDupW, SID_STopLevelBrowser, ECF_DEFAULT, ECF_HASSUBCOMMANDS,
    ECF_ISSEPARATOR, ECS_ENABLED, ECS_HIDDEN, SIGDN_FILESYSPATH,
};

pub const CLSID_FOLDERPAINTER_MENU: GUID = GUID::from_u128(0x6C4D7F10_8A2B_4E91_9D34_3A91C0B10001);

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum MenuActionKind {
    #[default]
    ApplyPreset,
    ApplySavedIcon,
    RestoreDefault,
    OpenApp,
    ImportIcon,
    Separator,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct MenuItemSpec {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub ico_path: String,
    #[serde(default)]
    pub action_kind: MenuActionKind,
    #[serde(default)]
    pub target_id: Option<String>,
    #[serde(default)]
    pub group: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct MenuManifest {
    pub version: u32,
    pub title: String,
    pub exe_path: String,
    pub app_icon_path: String,
    pub restore_icon_path: String,
    pub items: Vec<MenuItemSpec>,
}

#[derive(Debug, Clone)]
pub enum SubCommandKind {
    ApplyPreset {
        id: String,
        title: String,
        icon_path: String,
    },
    ApplySavedIcon {
        target_id: String,
        title: String,
        icon_path: String,
    },
    Separator {
        id: String,
    },
    RestoreDefault {
        title: String,
        icon_path: String,
    },
    OpenApp {
        title: String,
        icon_path: String,
    },
    ImportIcon {
        title: String,
        icon_path: String,
    },
}

pub fn subcommand_title(kind: &SubCommandKind) -> Option<&str> {
    match kind {
        SubCommandKind::ApplyPreset { title, .. }
        | SubCommandKind::ApplySavedIcon { title, .. }
        | SubCommandKind::ImportIcon { title, .. } => Some(title.as_str()),
        SubCommandKind::RestoreDefault { title, .. } => {
            if title.trim().is_empty() {
                Some("Restore Default Icon")
            } else {
                Some(title.as_str())
            }
        }
        SubCommandKind::OpenApp { title, .. } => {
            if title.trim().is_empty() {
                Some("More Icons (Open FolderPainter)...")
            } else {
                Some(title.as_str())
            }
        }
        SubCommandKind::Separator { .. } => None,
    }
}

pub fn subcommand_canonical_key(kind: &SubCommandKind) -> String {
    match kind {
        SubCommandKind::ApplyPreset { id, .. } => format!("apply:{}", id),
        SubCommandKind::ApplySavedIcon { target_id, .. } => format!("apply_icon:{}", target_id),
        SubCommandKind::Separator { id } => format!("separator:{}", id),
        SubCommandKind::RestoreDefault { .. } => "restore".to_string(),
        SubCommandKind::OpenApp { .. } => "open".to_string(),
        SubCommandKind::ImportIcon { .. } => "import".to_string(),
    }
}

pub fn build_subcommand_kinds(manifest: MenuManifest) -> Vec<SubCommandKind> {
    let has_explicit_v2_layout = manifest.version >= 2
        || manifest.items.iter().any(|item| {
            matches!(
                item.action_kind,
                MenuActionKind::RestoreDefault
                    | MenuActionKind::OpenApp
                    | MenuActionKind::ImportIcon
                    | MenuActionKind::Separator
            )
        });

    let mut kinds: Vec<SubCommandKind> = Vec::with_capacity(manifest.items.len() + 4);
    let mut sep_idx = 0usize;
    for item in manifest.items {
        match item.action_kind {
            MenuActionKind::Separator => {
                if !kinds.is_empty()
                    && !matches!(kinds.last(), Some(SubCommandKind::Separator { .. }))
                {
                    let sep_id = if item.id.trim().is_empty() {
                        format!("sep_{}", sep_idx)
                    } else {
                        format!("sep_{}_{}", sep_idx, item.id.trim())
                    };
                    sep_idx += 1;
                    kinds.push(SubCommandKind::Separator { id: sep_id });
                }
            }
            MenuActionKind::ApplyPreset => {
                let target = item.target_id.unwrap_or_else(|| item.id.clone());
                if item.title.trim().is_empty() || target.trim().is_empty() {
                    continue;
                }
                kinds.push(SubCommandKind::ApplyPreset {
                    id: target,
                    title: item.title,
                    icon_path: item.ico_path,
                });
            }
            MenuActionKind::ApplySavedIcon => {
                let target = item.target_id.unwrap_or_else(|| {
                    item.id
                        .strip_prefix("lib_")
                        .or_else(|| item.id.strip_prefix("lib:"))
                        .unwrap_or(&item.id)
                        .to_string()
                });
                if item.title.trim().is_empty() || target.trim().is_empty() {
                    continue;
                }
                kinds.push(SubCommandKind::ApplySavedIcon {
                    target_id: target,
                    title: item.title,
                    icon_path: item.ico_path,
                });
            }
            MenuActionKind::RestoreDefault => {
                let ico = if item.ico_path.is_empty() {
                    manifest.restore_icon_path.clone()
                } else {
                    item.ico_path
                };
                kinds.push(SubCommandKind::RestoreDefault {
                    title: item.title,
                    icon_path: ico,
                });
            }
            MenuActionKind::ImportIcon => {
                let ico = if item.ico_path.is_empty() {
                    manifest.app_icon_path.clone()
                } else {
                    item.ico_path
                };
                let title = if item.title.trim().is_empty() {
                    "Import Icon to Library...".to_string()
                } else {
                    item.title
                };
                kinds.push(SubCommandKind::ImportIcon {
                    title,
                    icon_path: ico,
                });
            }
            MenuActionKind::OpenApp => {
                let ico = if item.ico_path.is_empty() {
                    manifest.app_icon_path.clone()
                } else {
                    item.ico_path
                };
                kinds.push(SubCommandKind::OpenApp {
                    title: item.title,
                    icon_path: ico,
                });
            }
        }
    }

    while matches!(kinds.last(), Some(SubCommandKind::Separator { .. })) {
        kinds.pop();
    }

    if !has_explicit_v2_layout {
        if !kinds.is_empty() {
            kinds.push(SubCommandKind::Separator {
                id: format!("sep_{}", sep_idx),
            });
            sep_idx += 1;
        }
        kinds.push(SubCommandKind::RestoreDefault {
            title: "Restore Default Icon".to_string(),
            icon_path: manifest.restore_icon_path,
        });
        kinds.push(SubCommandKind::Separator {
            id: format!("sep_{}", sep_idx),
        });
        kinds.push(SubCommandKind::OpenApp {
            title: "More Icons (Open FolderPainter)...".to_string(),
            icon_path: manifest.app_icon_path,
        });
    }

    kinds
}

pub fn parse_manifest_json(raw: &str) -> std::result::Result<MenuManifest, String> {
    serde_json::from_str::<MenuManifest>(raw)
        .map_err(|e| format!("Failed to parse context menu manifest: {}", e))
}

pub fn resolve_manifest_path_from_localappdata(local_app_data: &str) -> PathBuf {
    let primary = PathBuf::from(local_app_data)
        .join("com.folderpainter.app")
        .join("context_menu")
        .join("menu.json");
    if primary.exists() {
        return primary;
    }
    let legacy = PathBuf::from(local_app_data)
        .join("FolderPainter")
        .join("context_menu")
        .join("menu.json");
    if legacy.exists() {
        return legacy;
    }
    primary
}

pub fn load_manifest() -> Option<MenuManifest> {
    let local_app_data = std::env::var("LOCALAPPDATA").ok()?;
    let manifest_path = resolve_manifest_path_from_localappdata(&local_app_data);
    let raw = fs::read_to_string(manifest_path).ok()?;
    parse_manifest_json(&raw).ok()
}

fn quote_windows_arg(arg: &str) -> String {
    let needs_quotes = arg.is_empty()
        || arg
            .chars()
            .any(|c| c == ' ' || c == '\t' || c == '"' || c == '\n' || c == '\r');
    if !needs_quotes {
        return arg.to_string();
    }

    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    let mut backslashes = 0usize;

    for ch in arg.chars() {
        if ch == '\\' {
            backslashes += 1;
        } else if ch == '"' {
            for _ in 0..(backslashes * 2 + 1) {
                out.push('\\');
            }
            out.push('"');
            backslashes = 0;
        } else {
            for _ in 0..backslashes {
                out.push('\\');
            }
            backslashes = 0;
            out.push(ch);
        }
    }

    for _ in 0..(backslashes * 2) {
        out.push('\\');
    }
    out.push('"');
    out
}

pub fn build_command_line(exe_path: &str, args: &[String]) -> String {
    let mut parts = Vec::with_capacity(1 + args.len());
    parts.push(quote_windows_arg(exe_path));
    for arg in args {
        parts.push(quote_windows_arg(arg));
    }
    parts.join(" ")
}

fn fnv1a_64_salted(salt: &[u8], input: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in salt.iter().chain(input.iter()) {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

pub fn deterministic_command_guid(key: &str) -> GUID {
    let hi = fnv1a_64_salted(b"FolderPainter:v1:hi:", key.as_bytes());
    let lo = fnv1a_64_salted(b"FolderPainter:v1:lo:", key.as_bytes());
    let mut raw = ((hi as u128) << 64) | (lo as u128);
    // Set UUID v4 version nibble and RFC 4122 variant bits so zero can never occur.
    raw = (raw & !(0xF << 76)) | (0x4 << 76);
    raw = (raw & !(0x3 << 62)) | (0x2 << 62);
    GUID::from_u128(raw)
}

pub fn evaluate_root_state(
    manifest_present: bool,
    selected_item_count: Option<u32>,
    resolved_items_empty: bool,
    has_site: bool,
    site_dir_present: bool,
) -> u32 {
    if !manifest_present {
        return ECS_HIDDEN.0 as u32;
    }
    if let Some(count) = selected_item_count {
        if count > 0 {
            if resolved_items_empty {
                return ECS_HIDDEN.0 as u32;
            }
            return ECS_ENABLED.0 as u32;
        }
    }
    if has_site && !site_dir_present {
        return ECS_HIDDEN.0 as u32;
    }
    ECS_ENABLED.0 as u32
}

pub fn build_subcommand_cli_args(
    kind: &SubCommandKind,
    folders: &[String],
) -> std::result::Result<Option<Vec<String>>, HRESULT> {
    let mut args = Vec::new();
    match kind {
        SubCommandKind::ApplyPreset { id, .. } => {
            if folders.is_empty() || id.trim().is_empty() {
                return Err(E_FAIL);
            }
            args.push("--context-apply".to_string());
            args.push(id.clone());
            args.extend(folders.iter().cloned());
        }
        SubCommandKind::ApplySavedIcon { target_id, .. } => {
            if folders.is_empty() || target_id.trim().is_empty() {
                return Err(E_FAIL);
            }
            args.push("--apply-icon".to_string());
            args.push(target_id.clone());
            args.extend(folders.iter().cloned());
        }
        SubCommandKind::RestoreDefault { .. } => {
            if folders.is_empty() {
                return Err(E_FAIL);
            }
            args.push("--context-restore".to_string());
            args.extend(folders.iter().cloned());
        }
        SubCommandKind::OpenApp { .. } => {
            if let Some(first) = folders.first() {
                args.push("--folder".to_string());
                args.push(first.clone());
            }
        }
        SubCommandKind::ImportIcon { .. } => {
            if let Some(first) = folders.first() {
                args.push("--import-folder".to_string());
                args.push(first.clone());
            } else {
                args.push("--import-folder".to_string());
            }
        }
        SubCommandKind::Separator { .. } => return Ok(None),
    }
    Ok(Some(args))
}

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn alloc_shell_pwstr(s: &str) -> Result<PWSTR> {
    let wide = to_wide_null(s);
    unsafe { SHStrDupW(PCWSTR::from_raw(wide.as_ptr())) }
}

fn shell_item_to_dir_path(item: &IShellItem) -> Option<String> {
    let pwstr = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH).ok()? };
    if pwstr.is_null() {
        return None;
    }
    let path_string = unsafe { pwstr.to_string().ok() };
    unsafe { CoTaskMemFree(Some(pwstr.0 as _)) };
    let path_str = path_string?;
    if Path::new(&path_str).is_dir() {
        Some(path_str)
    } else {
        None
    }
}

fn resolve_from_item_array(psiitemarray: Ref<'_, IShellItemArray>) -> Vec<String> {
    let Some(arr) = psiitemarray.as_ref() else {
        return Vec::new();
    };
    let Ok(count) = (unsafe { arr.GetCount() }) else {
        return Vec::new();
    };
    let mut dirs = Vec::new();
    for i in 0..count {
        if let Ok(item) = unsafe { arr.GetItemAt(i) } {
            if let Some(dir) = shell_item_to_dir_path(&item) {
                if !dirs.contains(&dir) {
                    dirs.push(dir);
                }
            }
        }
    }
    dirs
}

fn extract_dir_from_folder_view(view: &IFolderView) -> Option<String> {
    let folder: IPersistFolder2 = unsafe { view.GetFolder().ok()? };
    let pidl: *mut ITEMIDLIST = unsafe { folder.GetCurFolder().ok()? };
    if pidl.is_null() {
        return None;
    }
    let item_res: Result<IShellItem> = unsafe { SHCreateItemFromIDList(pidl as *const ITEMIDLIST) };
    unsafe { CoTaskMemFree(Some(pidl.cast())) };
    let item = item_res.ok()?;
    shell_item_to_dir_path(&item)
}

fn resolve_from_site(site: &Mutex<Option<windows::core::IUnknown>>) -> Option<String> {
    let guard = site.lock().ok()?;
    let unknown = guard.as_ref()?.clone();
    drop(guard);

    if let Ok(sp) = unknown.cast::<IServiceProvider>() {
        if let Ok(browser) = unsafe { sp.QueryService::<IShellBrowser>(&SID_STopLevelBrowser) } {
            if let Ok(shell_view) = unsafe { browser.QueryActiveShellView() } {
                if let Ok(folder_view) = shell_view.cast::<IFolderView>() {
                    if let Some(dir) = extract_dir_from_folder_view(&folder_view) {
                        return Some(dir);
                    }
                }
            }
        }
        if let Ok(folder_view) = unsafe { sp.QueryService::<IFolderView>(&IFolderView::IID) } {
            if let Some(dir) = extract_dir_from_folder_view(&folder_view) {
                return Some(dir);
            }
        }
        if let Ok(shell_view) = unsafe { sp.QueryService::<IShellView>(&IShellView::IID) } {
            if let Ok(folder_view) = shell_view.cast::<IFolderView>() {
                if let Some(dir) = extract_dir_from_folder_view(&folder_view) {
                    return Some(dir);
                }
            }
        }
    }

    if let Ok(folder_view) = unknown.cast::<IFolderView>() {
        if let Some(dir) = extract_dir_from_folder_view(&folder_view) {
            return Some(dir);
        }
    }

    None
}

fn spawn_detached_process(exe_path: &str, args: &[String]) -> Result<()> {
    let cmd_line = build_command_line(exe_path, args);
    let exe_wide = to_wide_null(exe_path);
    let mut cmd_wide = to_wide_null(&cmd_line);
    let startup = STARTUPINFOW {
        cb: std::mem::size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut proc_info = PROCESS_INFORMATION::default();

    unsafe {
        CreateProcessW(
            PCWSTR::from_raw(exe_wide.as_ptr()),
            Some(PWSTR::from_raw(cmd_wide.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_NO_WINDOW,
            None,
            PCWSTR::null(),
            &startup,
            &mut proc_info,
        )?;

        if !proc_info.hThread.is_invalid() {
            let _ = CloseHandle(proc_info.hThread);
        }
        if !proc_info.hProcess.is_invalid() {
            let _ = CloseHandle(proc_info.hProcess);
        }
    }

    Ok(())
}

#[implement(IExplorerCommand, IObjectWithSite)]
pub struct RootFolderCommand {
    site: Mutex<Option<windows::core::IUnknown>>,
}

impl Default for RootFolderCommand {
    fn default() -> Self {
        Self::new()
    }
}

impl RootFolderCommand {
    pub fn new() -> Self {
        crate::increment_ref_count();
        Self {
            site: Mutex::new(None),
        }
    }
}

impl Drop for RootFolderCommand {
    fn drop(&mut self) {
        crate::decrement_ref_count();
    }
}

impl IObjectWithSite_Impl for RootFolderCommand_Impl {
    fn SetSite(&self, punksite: Ref<'_, windows::core::IUnknown>) -> Result<()> {
        if let Ok(mut guard) = self.site.lock() {
            *guard = punksite.as_ref().cloned();
        }
        Ok(())
    }

    #[allow(clippy::not_unsafe_ptr_arg_deref)]
    fn GetSite(&self, riid: *const GUID, ppvsite: *mut *mut core::ffi::c_void) -> Result<()> {
        if ppvsite.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe { *ppvsite = core::ptr::null_mut() };
        if riid.is_null() {
            return Err(E_INVALIDARG.into());
        }
        let Ok(guard) = self.site.lock() else {
            return Err(E_FAIL.into());
        };
        let Some(site) = guard.as_ref() else {
            return Err(E_FAIL.into());
        };
        unsafe { site.query(riid, ppvsite).ok() }
    }
}

impl IExplorerCommand_Impl for RootFolderCommand_Impl {
    fn GetTitle(&self, _psiitemarray: Ref<'_, IShellItemArray>) -> Result<PWSTR> {
        let title = load_manifest()
            .map(|m| m.title)
            .unwrap_or_else(|| "Change Folder Icon".to_string());
        alloc_shell_pwstr(&title)
    }

    fn GetIcon(&self, _psiitemarray: Ref<'_, IShellItemArray>) -> Result<PWSTR> {
        let Some(manifest) = load_manifest() else {
            return Err(E_NOTIMPL.into());
        };
        if !Path::new(&manifest.app_icon_path).exists() {
            return Err(E_NOTIMPL.into());
        }
        alloc_shell_pwstr(&manifest.app_icon_path)
    }

    fn GetToolTip(&self, _psiitemarray: Ref<'_, IShellItemArray>) -> Result<PWSTR> {
        Err(E_NOTIMPL.into())
    }

    fn GetCanonicalName(&self) -> Result<GUID> {
        Ok(CLSID_FOLDERPAINTER_MENU)
    }

    fn GetState(&self, psiitemarray: Ref<'_, IShellItemArray>, _foktobeslow: BOOL) -> Result<u32> {
        let manifest_present = load_manifest().is_some();
        let selected_count = psiitemarray
            .as_ref()
            .and_then(|arr| unsafe { arr.GetCount().ok() });
        let resolved_items_empty = match selected_count {
            Some(c) if c > 0 => resolve_from_item_array(psiitemarray).is_empty(),
            _ => true,
        };
        let has_site = self.site.lock().ok().map(|g| g.is_some()).unwrap_or(false);
        let site_dir_present = if has_site {
            resolve_from_site(&self.site).is_some()
        } else {
            false
        };
        Ok(evaluate_root_state(
            manifest_present,
            selected_count,
            resolved_items_empty,
            has_site,
            site_dir_present,
        ))
    }

    fn Invoke(
        &self,
        _psiitemarray: Ref<'_, IShellItemArray>,
        _pbc: Ref<'_, IBindCtx>,
    ) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn GetFlags(&self) -> Result<u32> {
        Ok(ECF_HASSUBCOMMANDS.0 as u32)
    }

    fn EnumSubCommands(&self) -> Result<IEnumExplorerCommand> {
        let Some(manifest) = load_manifest() else {
            return Err(E_FAIL.into());
        };
        if manifest.exe_path.trim().is_empty() {
            return Err(E_FAIL.into());
        }
        let fallback_folders: Vec<String> = resolve_from_site(&self.site).into_iter().collect();
        let exe_path = manifest.exe_path.clone();
        let kinds = build_subcommand_kinds(manifest);
        let commands: Vec<IExplorerCommand> = kinds
            .into_iter()
            .map(|kind| SubCommand::new(kind, exe_path.clone(), fallback_folders.clone()).into())
            .collect();

        #[allow(clippy::arc_with_non_send_sync)]
        let shared = Arc::new(commands);
        Ok(CommandEnumerator::new(shared).into())
    }
}

#[implement(IExplorerCommand)]
pub struct SubCommand {
    kind: SubCommandKind,
    exe_path: String,
    fallback_folders: Vec<String>,
}

impl SubCommand {
    pub fn new(kind: SubCommandKind, exe_path: String, fallback_folders: Vec<String>) -> Self {
        crate::increment_ref_count();
        Self {
            kind,
            exe_path,
            fallback_folders,
        }
    }

    fn target_folders(&self, psiitemarray: Ref<'_, IShellItemArray>) -> Vec<String> {
        let selected = resolve_from_item_array(psiitemarray);
        if !selected.is_empty() {
            selected
        } else {
            self.fallback_folders.clone()
        }
    }
}

impl Drop for SubCommand {
    fn drop(&mut self) {
        crate::decrement_ref_count();
    }
}

impl IExplorerCommand_Impl for SubCommand_Impl {
    fn GetTitle(&self, _psiitemarray: Ref<'_, IShellItemArray>) -> Result<PWSTR> {
        match subcommand_title(&self.kind) {
            Some(title) => alloc_shell_pwstr(title),
            None => Err(E_NOTIMPL.into()),
        }
    }

    fn GetIcon(&self, _psiitemarray: Ref<'_, IShellItemArray>) -> Result<PWSTR> {
        let path = match &self.kind {
            SubCommandKind::ApplyPreset { icon_path, .. }
            | SubCommandKind::ApplySavedIcon { icon_path, .. }
            | SubCommandKind::ImportIcon { icon_path, .. }
            | SubCommandKind::RestoreDefault { icon_path, .. }
            | SubCommandKind::OpenApp { icon_path, .. } => icon_path,
            SubCommandKind::Separator { .. } => return Err(E_NOTIMPL.into()),
        };
        if path.is_empty() || !Path::new(path).exists() {
            return Err(E_NOTIMPL.into());
        }
        alloc_shell_pwstr(path)
    }

    fn GetToolTip(&self, _psiitemarray: Ref<'_, IShellItemArray>) -> Result<PWSTR> {
        Err(E_NOTIMPL.into())
    }

    fn GetCanonicalName(&self) -> Result<GUID> {
        Ok(deterministic_command_guid(&subcommand_canonical_key(
            &self.kind,
        )))
    }

    fn GetState(&self, _psiitemarray: Ref<'_, IShellItemArray>, _foktobeslow: BOOL) -> Result<u32> {
        Ok(ECS_ENABLED.0 as u32)
    }

    fn Invoke(
        &self,
        psiitemarray: Ref<'_, IShellItemArray>,
        _pbc: Ref<'_, IBindCtx>,
    ) -> Result<()> {
        if matches!(self.kind, SubCommandKind::Separator { .. }) {
            return Ok(());
        }
        if !Path::new(&self.exe_path).exists() {
            return Err(E_FAIL.into());
        }
        let folders = self.target_folders(psiitemarray);
        let Some(args) =
            build_subcommand_cli_args(&self.kind, &folders).map_err(windows::core::Error::from)?
        else {
            return Ok(());
        };
        spawn_detached_process(&self.exe_path, &args)
    }

    fn GetFlags(&self) -> Result<u32> {
        match &self.kind {
            SubCommandKind::Separator { .. } => Ok(ECF_ISSEPARATOR.0 as u32),
            _ => Ok(ECF_DEFAULT.0 as u32),
        }
    }

    fn EnumSubCommands(&self) -> Result<IEnumExplorerCommand> {
        Err(E_NOTIMPL.into())
    }
}

#[implement(IEnumExplorerCommand)]
pub struct CommandEnumerator {
    commands: Arc<Vec<IExplorerCommand>>,
    index: AtomicUsize,
}

impl CommandEnumerator {
    pub fn new(commands: Arc<Vec<IExplorerCommand>>) -> Self {
        crate::increment_ref_count();
        Self {
            commands,
            index: AtomicUsize::new(0),
        }
    }
}

impl Drop for CommandEnumerator {
    fn drop(&mut self) {
        crate::decrement_ref_count();
    }
}

impl IEnumExplorerCommand_Impl for CommandEnumerator_Impl {
    #[allow(clippy::not_unsafe_ptr_arg_deref)]
    fn Next(
        &self,
        celt: u32,
        puicommand: OutRef<'_, IExplorerCommand>,
        pceltfetched: *mut u32,
    ) -> HRESULT {
        if puicommand.is_null() {
            return E_POINTER;
        }
        if celt > 1 && pceltfetched.is_null() {
            return E_POINTER;
        }
        if celt == 0 {
            if !pceltfetched.is_null() {
                unsafe { *pceltfetched = 0 };
            }
            return S_OK;
        }

        let base_ptr: *mut *mut core::ffi::c_void = unsafe { core::mem::transmute(puicommand) };
        let out_slice = unsafe { std::slice::from_raw_parts_mut(base_ptr, celt as usize) };
        for slot in out_slice.iter_mut() {
            *slot = core::ptr::null_mut();
        }

        let mut fetched = 0u32;
        while fetched < celt {
            let Ok(current) = self
                .index
                .fetch_update(Ordering::AcqRel, Ordering::Acquire, |cur| {
                    if cur < self.commands.len() {
                        Some(cur + 1)
                    } else {
                        None
                    }
                })
            else {
                break;
            };
            out_slice[fetched as usize] = self.commands[current].clone().into_raw();
            fetched += 1;
        }

        if !pceltfetched.is_null() {
            unsafe { *pceltfetched = fetched };
        }

        if fetched == celt {
            S_OK
        } else {
            S_FALSE
        }
    }

    fn Skip(&self, celt: u32) -> Result<()> {
        let current = self.index.load(Ordering::Acquire);
        let target = current.saturating_add(celt as usize);
        if target > self.commands.len() {
            self.index.store(self.commands.len(), Ordering::Release);
            return Err(S_FALSE.into());
        }
        self.index.store(target, Ordering::Release);
        Ok(())
    }

    fn Reset(&self) -> Result<()> {
        self.index.store(0, Ordering::Release);
        Ok(())
    }

    fn Clone(&self) -> Result<IEnumExplorerCommand> {
        let cloned = CommandEnumerator {
            commands: Arc::clone(&self.commands),
            index: AtomicUsize::new(self.index.load(Ordering::Acquire)),
        };
        crate::increment_ref_count();
        Ok(cloned.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_command_line_handles_spaces_quotes_and_multi_folders() {
        let cmd = build_command_line(
            r"C:\Program Files\FolderPainter\folderpainter.exe",
            &[
                "--context-apply".to_string(),
                "crimson_red".to_string(),
                r"C:\My Folder\Sub Dir".to_string(),
                r"D:\Trailing Space\".to_string(),
                r#"E:\Quoted "Folder""#.to_string(),
            ],
        );

        assert_eq!(
            cmd,
            r#""C:\Program Files\FolderPainter\folderpainter.exe" --context-apply crimson_red "C:\My Folder\Sub Dir" "D:\Trailing Space\\" "E:\Quoted \"Folder\"""#
        );
    }

    #[test]
    fn test_parse_manifest_json_valid() {
        let raw = r#"{
            "version": 1,
            "title": "Change Folder Icon",
            "exe_path": "C:\\Program Files\\FolderPainter\\folderpainter.exe",
            "app_icon_path": "C:\\Users\\Test\\AppData\\Local\\FolderPainter\\context_menu\\app.ico",
            "restore_icon_path": "C:\\Users\\Test\\AppData\\Local\\FolderPainter\\context_menu\\restore.ico",
            "items": [
                {
                    "id": "crimson_red",
                    "title": "Crimson Red",
                    "ico_path": "C:\\Users\\Test\\AppData\\Local\\FolderPainter\\context_menu\\icons\\crimson_red.ico"
                }
            ]
        }"#;

        let parsed = parse_manifest_json(raw).expect("manifest JSON should parse");
        assert_eq!(parsed.version, 1);
        assert_eq!(parsed.title, "Change Folder Icon");
        assert_eq!(parsed.items.len(), 1);
        assert_eq!(parsed.items[0].id, "crimson_red");
        assert_eq!(parsed.items[0].title, "Crimson Red");
    }

    #[test]
    fn test_deterministic_command_guid_unique() {
        let keys = [
            "root",
            "apply:crimson_red",
            "apply:cobalt_blue",
            "restore",
            "open",
        ];
        let guids: Vec<GUID> = keys.iter().map(|k| deterministic_command_guid(k)).collect();

        for (i, g) in guids.iter().enumerate() {
            assert_ne!(
                *g,
                GUID::zeroed(),
                "GUID should not be zero for {}",
                keys[i]
            );
            assert_eq!(*g, deterministic_command_guid(keys[i]));
            for j in (i + 1)..guids.len() {
                assert_ne!(
                    g, &guids[j],
                    "GUID collision between {} and {}",
                    keys[i], keys[j]
                );
            }
        }
    }

    #[test]
    fn test_evaluate_root_state_hides_on_virtual_background_site() {
        assert_eq!(
            evaluate_root_state(false, Some(1), false, false, false),
            ECS_HIDDEN.0 as u32
        );
        assert_eq!(
            evaluate_root_state(true, Some(1), true, false, false),
            ECS_HIDDEN.0 as u32
        );
        assert_eq!(
            evaluate_root_state(true, Some(0), true, true, false),
            ECS_HIDDEN.0 as u32
        );
        assert_eq!(
            evaluate_root_state(true, None, true, true, false),
            ECS_HIDDEN.0 as u32
        );
        assert_eq!(
            evaluate_root_state(true, Some(0), true, true, true),
            ECS_ENABLED.0 as u32
        );
        assert_eq!(
            evaluate_root_state(true, Some(2), false, false, false),
            ECS_ENABLED.0 as u32
        );
    }

    #[test]
    fn test_build_subcommand_cli_args_uses_folder_flag_for_open_app() {
        let folders = vec![r"C:\Projects\Demo".to_string()];
        let open_args = build_subcommand_cli_args(
            &SubCommandKind::OpenApp {
                title: "Open".to_string(),
                icon_path: String::new(),
            },
            &folders,
        )
        .unwrap()
        .unwrap();
        assert_eq!(open_args, vec!["--folder", r"C:\Projects\Demo"]);

        let apply_args = build_subcommand_cli_args(
            &SubCommandKind::ApplyPreset {
                id: "crimson_red".to_string(),
                title: "Crimson Red".to_string(),
                icon_path: String::new(),
            },
            &folders,
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            apply_args,
            vec!["--context-apply", "crimson_red", r"C:\Projects\Demo"]
        );

        assert!(build_subcommand_cli_args(
            &SubCommandKind::ApplyPreset {
                id: "crimson_red".to_string(),
                title: "Crimson Red".to_string(),
                icon_path: String::new(),
            },
            &[],
        )
        .is_err());
    }

    #[test]
    fn test_parse_manifest_v2_actions_and_multi_folder_args() {
        let raw = r#"{
            "version": 2,
            "title": "FolderPainter Menu",
            "exe_path": "C:\\Program Files\\FolderPainter\\folderpainter.exe",
            "app_icon_path": "C:\\ctx\\app.ico",
            "restore_icon_path": "C:\\ctx\\restore.ico",
            "items": [
                {
                    "id": "pin_1",
                    "title": "Project Alpha",
                    "ico_path": "C:\\ctx\\icons\\lib_icon1.ico",
                    "action_kind": "apply_saved_icon",
                    "target_id": "icon-uuid-1",
                    "group": "pinned"
                },
                {
                    "id": "sep_1",
                    "title": "",
                    "ico_path": "",
                    "action_kind": "separator"
                },
                {
                    "id": "cobalt_blue",
                    "title": "Cobalt Blue",
                    "ico_path": "C:\\ctx\\icons\\cobalt_blue.ico",
                    "action_kind": "apply_preset",
                    "target_id": "cobalt_blue",
                    "group": "presets"
                },
                {
                    "id": "action_import",
                    "title": "Import Icon to Library...",
                    "ico_path": "C:\\ctx\\app.ico",
                    "action_kind": "import_icon",
                    "group": "actions"
                },
                {
                    "id": "action_restore",
                    "title": "Restore Default Icon",
                    "ico_path": "C:\\ctx\\restore.ico",
                    "action_kind": "restore_default",
                    "group": "actions"
                }
            ]
        }"#;

        let parsed = parse_manifest_json(raw).expect("v2 manifest should parse");
        assert_eq!(parsed.version, 2);
        assert_eq!(parsed.items[0].action_kind, MenuActionKind::ApplySavedIcon);
        assert_eq!(parsed.items[0].target_id.as_deref(), Some("icon-uuid-1"));
        assert_eq!(parsed.items[3].action_kind, MenuActionKind::ImportIcon);

        let folders = vec![
            r"C:\Dir One".to_string(),
            r"D:\Юникод\Folder Two".to_string(),
        ];
        let saved_args = build_subcommand_cli_args(
            &SubCommandKind::ApplySavedIcon {
                target_id: "icon-uuid-1".to_string(),
                title: "Project Alpha".to_string(),
                icon_path: String::new(),
            },
            &folders,
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            saved_args,
            vec![
                "--apply-icon",
                "icon-uuid-1",
                r"C:\Dir One",
                r"D:\Юникод\Folder Two"
            ]
        );

        let import_args = build_subcommand_cli_args(
            &SubCommandKind::ImportIcon {
                title: "Import Icon".to_string(),
                icon_path: String::new(),
            },
            &folders,
        )
        .unwrap()
        .unwrap();
        assert_eq!(import_args, vec!["--import-folder", r"C:\Dir One"]);
    }

    #[test]
    fn test_subcommand_preserves_custom_titles_and_unique_separator_guids() {
        let _ref_guard = crate::tests::TEST_COM_REF_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let sep_a: IExplorerCommand = SubCommand::new(
            SubCommandKind::Separator { id: "sep_0".into() },
            "C:\\FolderPainter.exe".into(),
            vec![],
        )
        .into();
        let sep_b: IExplorerCommand = SubCommand::new(
            SubCommandKind::Separator { id: "sep_1".into() },
            "C:\\FolderPainter.exe".into(),
            vec![],
        )
        .into();
        let guid_a = unsafe { sep_a.GetCanonicalName() }.unwrap();
        let guid_b = unsafe { sep_b.GetCanonicalName() }.unwrap();
        assert_ne!(
            guid_a, guid_b,
            "Multiple separators in one menu must produce distinct canonical GUIDs"
        );

        let restore_cmd: IExplorerCommand = SubCommand::new(
            SubCommandKind::RestoreDefault {
                title: "Reset Custom Folder Icon".into(),
                icon_path: String::new(),
            },
            "C:\\FolderPainter.exe".into(),
            vec![],
        )
        .into();
        let restore_pw = unsafe { restore_cmd.GetTitle(None) }.unwrap();
        assert!(!restore_pw.is_null());
        unsafe { CoTaskMemFree(Some(restore_pw.0 as *const core::ffi::c_void)) };
        assert_eq!(
            subcommand_title(&SubCommandKind::RestoreDefault {
                title: "Reset Custom Folder Icon".into(),
                icon_path: String::new(),
            }),
            Some("Reset Custom Folder Icon")
        );
        assert_eq!(
            subcommand_title(&SubCommandKind::OpenApp {
                title: "Studio Home".into(),
                icon_path: String::new(),
            }),
            Some("Studio Home")
        );
    }
}
