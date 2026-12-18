//! Startup boundary for FolderPainter. GUI messages are *not* command lines.
//! In particular no incoming message can apply, restore, install or import.
//! Validate paths again through the engine when the user confirms an action.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use folderpainter_lib::{
    cli::{self, CliAction},
    shell::attributes::is_reparse_point_or_symlink,
    storage::paths::AppPaths,
};

#[cfg(windows)]
#[path = "launch/instance.rs"]
mod instance;

#[cfg(any(windows, test))]
#[path = "launch/wire.rs"]
mod wire;

#[cfg(test)]
#[path = "launch/tests.rs"]
mod tests;

#[cfg(feature = "installed-shell")]
pub const APP_ID: &str = "com.folderpainter.app";
#[cfg(all(
    not(feature = "installed-shell"),
    feature = "personal-community-testing"
))]
pub const APP_ID: &str = "FolderPainter.PersonalCommunityLab";
#[cfg(all(
    not(feature = "installed-shell"),
    not(feature = "personal-community-testing")
))]
pub const APP_ID: &str = "FolderPainter.NativePreview";

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Intent {
    Focus,
    SelectFolder(PathBuf),
    /// None opens the importer without choosing a folder.
    ReviewDirectory(Option<PathBuf>),
    /// Never call import_file until the user confirms.
    ReviewIcon(PathBuf),
}

#[derive(Debug, Eq, PartialEq)]
enum Request {
    Smoke,
    Window(Intent),
    Headless(CliAction),
}

/// Exactly one of these routes is taken before creating a window or opening a DB.
pub enum Startup {
    Exit(i32),
    Smoke,
    Primary {
        initial: Intent,
        inbox: Inbox,
        // Keep the same exact profile used to scope single-instance routing.
        // In a non-production build this is intentionally inaccessible.
        #[cfg(feature = "installed-shell")]
        paths: AppPaths,
    },
}

/// Hold this for the lifetime of the window. Do not drain while showing a
/// confirmation or processing a write: new requests must not retarget it.
pub struct Inbox {
    #[cfg(windows)]
    receiver: instance::Receiver,
}

impl Inbox {
    /// Publish readiness only *after* profile and GUI initialization succeed.
    /// A racing client receives a bounded retry, not an optimistic success.
    pub fn ready(&self) {
        #[cfg(windows)]
        self.receiver.ready();
    }

    /// Dequeue without touching the filesystem. The window must validate
    /// the original intent off-thread before it can be presented.
    pub fn take_pending_if_idle(&self, idle: bool) -> Result<Option<Intent>, String> {
        if !idle {
            return Ok(None);
        }
        #[cfg(windows)]
        {
            self.receiver.try_next()
        }
        #[cfg(not(windows))]
        {
            Ok(None)
        }
    }

    #[cfg(all(windows, test))]
    pub fn next_if_idle(&self, idle: bool) -> Result<Option<Intent>, String> {
        let event = self.take_pending_if_idle(idle)?;
        if let Some(intent) = &event {
            intent.validate()?;
        }
        Ok(event)
    }
}

/// The release bootstrap must explicitly supply its migration/readiness check.
/// There is no production mode flag in argv and no fallback to a temporary DB.
/// This routine is called once on the main thread, before starting GPUI.
pub fn start(
    authorize_profile: impl FnOnce(&AppPaths) -> Result<(), String>,
) -> Result<Startup, String> {
    let args: Vec<OsString> = std::env::args_os().collect();
    let cwd = std::env::current_dir().map_err(|e| format!("Cannot resolve launch folder: {e}"))?;
    let request = parse(args, &cwd, cfg!(feature = "installed-shell"))?;
    if request == Request::Smoke {
        return Ok(Startup::Smoke);
    }
    if let Request::Headless(action) = &request
        && informational(action)
    {
        return cli::run_gui_headless_dispatch(action)
            .map(Startup::Exit)
            .ok_or_else(|| "Unexpected GUI request in the command dispatcher.".to_owned());
    }
    let paths = AppPaths::default_local()?;
    #[cfg(feature = "installed-shell")]
    {
        if !cfg!(windows) {
            return Err("The installed shell is Windows-only.".into());
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        if !exe
            .file_name()
            .and_then(|v| v.to_str())
            .is_some_and(|v| v.eq_ignore_ascii_case("folderpainter.exe"))
        {
            return Err("This executable is not the packaged FolderPainter application.".into());
        }
        // Registration/cleanup are not valid for portable copies.
        if paths.portable_ini_path.is_some()
            && matches!(
                request,
                Request::Headless(CliAction::ContextRegisterClassic | CliAction::UninstallCleanup)
            )
        {
            return Err("Installer integration is unavailable in portable mode.".into());
        }
    }
    #[cfg(not(feature = "installed-shell"))]
    let _ = authorize_profile;

    let initial = match request {
        Request::Window(intent) => intent,
        Request::Headless(action) => {
            #[cfg(feature = "installed-shell")]
            {
                authorize_profile(&paths)?;
                return dispatch(&action, paths);
            }
            #[cfg(not(feature = "installed-shell"))]
            {
                let _ = action;
                return Err("The isolated build cannot dispatch production commands.".into());
            }
        }
        Request::Smoke => unreachable!(),
    };
    #[cfg(windows)]
    let inbox = {
        let Some(receiver) = instance::claim(&paths.data_root, &initial)? else {
            // ACK means queued in the primary, not imported/applied.
            return Ok(Startup::Exit(0));
        };
        Inbox { receiver }
    };
    #[cfg(not(windows))]
    let inbox = {
        let _ = &paths;
        Inbox {}
    };
    #[cfg(feature = "installed-shell")]
    authorize_profile(&paths)?;
    Ok(Startup::Primary {
        initial,
        inbox,
        #[cfg(feature = "installed-shell")]
        paths,
    })
}

#[cfg(feature = "installed-shell")]
fn dispatch(action: &CliAction, paths: AppPaths) -> Result<Startup, String> {
    // Installed Explorer hooks must keep the exact admitted profile.
    // Unlike the legacy CLI implementation they never consult ambient
    // default paths a second time or initialize a DB during cleanup.
    use folderpainter_lib::commands::context_menu::native::{
        NativeInstallerHook, run_admitted_explorer_hook,
    };
    let hook = match action {
        CliAction::ContextRegisterClassic => Some(NativeInstallerHook::PostInstall),
        CliAction::UninstallCleanup => Some(NativeInstallerHook::UninstallCleanup),
        _ => None,
    };
    if let Some(hook) = hook {
        cli::attach_parent_console_if_needed();
        let result = run_admitted_explorer_hook(&paths, hook)?;
        println!("FolderPainter Explorer hook: {result:?}");
        return Ok(Startup::Exit(0));
    }

    // Exact existing headless Apply and Restore behavior, including History
    // and target validation. A named menu action is an explicit user action.
    // Never use an implicit or temporary stock profile on errors.
    let store = folderpainter_lib::storage::db::StorageStore::open(paths)?;
    store.migrate_legacy_history()?;
    if let Some(warning) = store.get_meta("last_migration_error")?
        && !warning.trim().is_empty()
    {
        return Err(format!(
            "Resolve the profile migration before continuing: {warning}"
        ));
    }
    let result = cli::execute_cli_with_store(action, &store);
    if !result.handled_headless {
        return Err("Unexpected GUI request in the command dispatcher.".into());
    }
    cli::attach_parent_console_if_needed();
    if !result.stdout.is_empty() {
        println!("{}", result.stdout);
    }
    if !result.stderr.is_empty() {
        eprintln!("{}", result.stderr);
    }
    Ok(Startup::Exit(result.exit_code))
}

fn informational(action: &CliAction) -> bool {
    matches!(
        action,
        CliAction::Help | CliAction::Version { .. } | CliAction::Invalid { .. }
    )
}

fn parse(args: Vec<OsString>, cwd: &Path, installed: bool) -> Result<Request, String> {
    let args = args
        .into_iter()
        .map(|arg| {
            arg.into_string()
                .map_err(|_| "Invalid Unicode in launch arguments.".to_owned())
        })
        .collect::<Result<Vec<_>, _>>()?;
    let (_, raw) = args.split_first().ok_or("Missing program name.")?;
    // The existing disposable desktop fixture always supplies --portable.
    // Never initialize a profile, pipe, installer hook or mutation in smoke mode.
    if raw == ["--smoke-test"]
        || raw == ["--smoke-test", "--portable"]
        || raw == ["--portable", "--smoke-test"]
    {
        return Ok(Request::Smoke);
    }
    if raw.iter().any(|arg| arg == "--smoke-test") {
        return Err("A smoke test cannot be combined with a launch action.".into());
    }
    // Parse the small, non-mutating GUI grammar here. The stable CLI parser
    // silently treats a missing target as "focus" and extra targets as one.
    let mut options = true;
    let mut command = None;
    let mut operands = Vec::new();
    let mut other = false;
    for item in raw {
        if !options || !item.starts_with('-') {
            operands.push(item.as_str());
            continue;
        }
        match item.as_str() {
            "--" => options = false,
            "--portable" => {}
            "--folder" | "--open-folder" | "--import-folder" | "--import-file" => {
                if command.replace(item.as_str()).is_some() {
                    return Err("Specify one FolderPainter window action.".into());
                }
            }
            _ => other = true,
        }
    }
    if other {
        if command.is_some() {
            return Err("Window actions cannot be combined with other commands.".into());
        }
        // Stable CLI already handles JSON/errors, apply, restore, presets,
        // pack commands, registration and cleanup. Never forward these.
        let action = cli::parse_cli_args(&args);
        if matches!(
            action,
            CliAction::ContextRegisterClassic | CliAction::UninstallCleanup
        ) && raw.len() != 1
        {
            return Err("Installer hooks accept no additional arguments.".into());
        }
        if !installed && !informational(&action) {
            return Err("This command requires the installed FolderPainter executable.".into());
        }
        if matches!(
            action,
            CliAction::None | CliAction::OpenFolder(_) | CliAction::ImportFolder { .. }
        ) {
            return Err("Invalid launch arguments.".into());
        }
        return Ok(Request::Headless(action));
    }

    let route = match (command, operands.as_slice()) {
        (None, []) => Intent::Focus,
        (Some("--import-folder"), []) => Intent::ReviewDirectory(None),
        (cmd, [value]) => {
            let path = absolute_input(value, cwd)?;
            if cmd.is_none() {
                validate_location(&path)?;
            }
            match cmd {
                Some("--import-folder") => Intent::ReviewDirectory(Some(path)),
                Some("--import-file") => Intent::ReviewIcon(path),
                None if path.is_file() => Intent::ReviewIcon(path),
                _ => Intent::SelectFolder(path),
            }
        }
        _ => return Err("Specify exactly one target for this window action.".into()),
    };
    route.validate()?;
    Ok(Request::Window(route))
}

fn absolute_input(value: &str, cwd: &Path) -> Result<PathBuf, String> {
    if value.is_empty()
        || value.trim() != value
        || value.contains('"')
        || value.chars().any(char::is_control)
    {
        return Err("Invalid launch path.".into());
    }
    let path = Path::new(value);
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        // Drive-relative and current-drive-rooted names depend on hidden
        // process state and cannot be interpreted safely by another process.
        if !cwd.is_absolute() || path.has_root() || value.contains(':') || value.starts_with('\\') {
            return Err("Provide a complete folder or file path.".into());
        }
        cwd.join(path)
    };
    validate_path_syntax(&absolute)?;
    Ok(absolute)
}

fn validate_path_syntax(path: &Path) -> Result<(), String> {
    let text = path
        .to_str()
        .ok_or("The path must contain valid Unicode.")?;
    if !path.is_absolute()
        || text.chars().any(char::is_control)
        || text.contains('"')
        || text.encode_utf16().count() > 32_767
        || path
            .components()
            .any(|p| matches!(p, std::path::Component::ParentDir))
    {
        return Err("Use a full, unambiguous local path.".into());
    }
    // Refuse device paths, alternate streams, UNC, and drive-relative paths
    // before a secondary process can trigger filesystem access in the primary.
    #[cfg(windows)]
    validate_windows_path(text)?;
    #[cfg(not(windows))]
    if text.starts_with("//") || text.contains(':') {
        return Err("Use a local path, not a device or network path.".into());
    }
    Ok(())
}

#[cfg(any(windows, test))]
fn validate_windows_path(text: &str) -> Result<(), String> {
    let text = text.strip_prefix(r"\\?\").unwrap_or(text);
    let raw = text.as_bytes();
    if raw.len() < 3
        || !raw[0].is_ascii_alphabetic()
        || raw[1] != b':'
        || !matches!(raw[2], b'/' | b'\\')
        || text[2..].contains(':')
    {
        return Err("Use a local drive path, not a device or network path.".into());
    }
    for component in text[3..].split(['/', '\\']) {
        if component == "." || component.is_empty() {
            continue;
        }
        let base = component
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_end()
            .to_ascii_uppercase();
        if component.ends_with([' ', '.'])
            || component.contains(['*', '?', '<', '>', '|'])
            || matches!(
                base.as_str(),
                "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
            )
            || base
                .strip_prefix("COM")
                .or_else(|| base.strip_prefix("LPT"))
                .is_some_and(|n| {
                    matches!(
                        n,
                        "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                    )
                })
        {
            return Err("Use a regular local path, not a reserved Windows name.".into());
        }
    }
    Ok(())
}

fn validate_location(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
        use windows_sys::Win32::System::WindowsProgramming::{
            DRIVE_CDROM, DRIVE_FIXED, DRIVE_RAMDISK, DRIVE_REMOVABLE,
        };
        let text = path.to_str().ok_or("Invalid path.")?;
        let raw = text.strip_prefix(r"\\?\").unwrap_or(text);
        let drive = *raw.as_bytes().first().ok_or("Missing drive.")?;
        let root = [drive as u16, b':' as u16, b'\\' as u16, 0];
        // SAFETY: NUL-terminated drive root checked by validate_path_syntax.
        if !matches!(
            unsafe { GetDriveTypeW(root.as_ptr()) },
            DRIVE_FIXED | DRIVE_REMOVABLE | DRIVE_CDROM | DRIVE_RAMDISK
        ) {
            return Err("Use an available local drive for the launch target.".into());
        }
    }
    // Check from the drive root down, before probing children of a junction.
    for parent in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
        if is_reparse_point_or_symlink(parent) {
            return Err("Choose the original folder or image rather than a link.".into());
        }
    }
    Ok(())
}

impl Intent {
    /// Re-check at presentation, especially if the request had to wait.
    pub fn validate(&self) -> Result<(), String> {
        let path = match self {
            Self::Focus | Self::ReviewDirectory(None) => return Ok(()),
            Self::SelectFolder(p) | Self::ReviewDirectory(Some(p)) | Self::ReviewIcon(p) => p,
        };
        validate_path_syntax(path)?;
        validate_location(path)?;
        match self {
            Self::ReviewIcon(_) => {
                let extension = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if !matches!(
                    extension.as_str(),
                    "ico" | "png" | "jpg" | "jpeg" | "bmp" | "webp"
                ) || !path.is_file()
                {
                    return Err("Choose an existing ICO, PNG, JPEG, BMP or WebP file.".into());
                }
            }
            Self::SelectFolder(_) => {
                folderpainter_lib::native_bridge::NativeBridge::validate(path)?
            }
            Self::ReviewDirectory(Some(_)) if !path.is_dir() => {
                return Err("The import folder is not available.".into());
            }
            _ => {}
        }
        Ok(())
    }
}
