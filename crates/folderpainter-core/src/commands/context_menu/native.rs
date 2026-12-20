//! FolderPainter's native installed Explorer control. Call only after an
//! independent production profile/installer admission decision. No implicit
//! AppPaths, forced-portable mode, startup registration or certificate trust.

#[cfg(any(windows, test))]
use super::ContextMenuSettings;
use crate::storage::{db::StorageStore, paths::AppPaths};

/// Execute a mutation with best-effort recovery, preserving both errors.
#[cfg(any(windows, test))]
fn explorer_transaction<T>(
    apply: impl FnOnce() -> Result<T, String>,
    restore: impl FnOnce() -> Result<(), String>,
) -> Result<T, String> {
    match apply() {
        Ok(value) => Ok(value),
        Err(primary) => match restore() {
            Ok(()) => Err(primary),
            Err(recovery) => Err(format!(
                "{primary} Explorer rollback also failed: {recovery}"
            )),
        },
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClassicSurface {
    Absent,
    Current,
    Outdated,
    NeedsRepair,
}

#[cfg(any(windows, test))]
impl ClassicSurface {
    /// A guard against an already uncertain registration, not an ownership
    /// proof. Current and Outdated both verified the FolderPainter v2 manifest
    /// and registry readback (Outdated only lacks newer values like Position=Top).
    fn existing_before_change(self) -> Result<bool, String> {
        match self {
            Self::Absent => Ok(false),
            Self::Current | Self::Outdated => Ok(true),
            Self::NeedsRepair => Err(
                "FolderPainter couldn't verify the existing Classic menu. Its registration, icons and preferences were left unchanged.".into(),
            ),
        }
    }
}

#[cfg(any(windows, test))]
fn inspect_classic_state<M>(
    any_keys: Result<bool, String>,
    read_prior: impl FnOnce() -> Result<Option<M>, String>,
    classify_prior: impl FnOnce(M) -> Result<ClassicSurface, String>,
) -> Result<ClassicSurface, String> {
    if !any_keys? {
        return Ok(ClassicSurface::Absent);
    }
    // Missing is not a fresh setup when a named registration still exists.
    // Never turn an unreadable/malformed manifest or Registry error into absence.
    let Some(prior) = read_prior()? else {
        return Ok(ClassicSurface::NeedsRepair);
    };
    classify_prior(prior)
}

#[cfg(any(windows, test))]
#[allow(dead_code)]
fn inspect_classic<M>(
    any_keys: Result<bool, String>,
    read_prior: impl FnOnce() -> Result<Option<M>, String>,
    check_prior: impl FnOnce(M) -> Result<bool, String>,
) -> Result<ClassicSurface, String> {
    inspect_classic_state(any_keys, read_prior, |prior| {
        Ok(if check_prior(prior)? {
            ClassicSurface::Current
        } else {
            ClassicSurface::NeedsRepair
        })
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MenuPreference {
    Automatic,
    Off,
    Classic,
    Modern,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeExplorerStatus {
    pub classic: ClassicSurface,
    /// Package presence, not evidence that Explorer can load the extension.
    pub modern_registered: bool,
    pub modern_supported: bool,
    /// Payload files in the known install directory, NOT a trust decision.
    pub modern_bundle_present: bool,
    /// Current version's sparse extension is staged. A registered older
    /// package is not sufficient to update the candidate's menu manifest.
    pub modern_current_stage: bool,
    pub preference: MenuPreference,
    pub missing_pinned_icons: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NativeExplorerAction {
    /// A confirmed user action, not normal startup or Retry.
    EnableClassic,
    DisableClassic,
    EnableModern,
    DisableModern,
    RefreshMenu,
}

impl NativeExplorerStatus {
    pub fn permits(&self, action: NativeExplorerAction) -> bool {
        #[cfg(any(windows, test))]
        {
            plan(&self.observed(), Request::User(action)).is_ok()
        }
        #[cfg(not(any(windows, test)))]
        {
            let _ = action;
            false
        }
    }

    #[cfg(any(windows, test))]
    fn observed(&self) -> Observed {
        Observed {
            preference: self.preference,
            classic: self.classic,
            modern: self.modern_registered,
            modern_supported: self.modern_supported,
            modern_bundle_present: self.modern_bundle_present,
            modern_stage: self.modern_current_stage,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NativeInstallerHook {
    PostInstall,
    UninstallCleanup,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NativeExplorerOutcome {
    ClassicRegistered,
    ClassicRemoved,
    ModernRegistered,
    ModernRemoved,
    ModernManifestRefreshed,
    ModernLeftToInstaller,
    LeftDisabled,
}

#[cfg(any(windows, test))]
#[derive(Clone, Copy)]
struct Observed {
    preference: MenuPreference,
    classic: ClassicSurface,
    modern: bool,
    modern_supported: bool,
    modern_bundle_present: bool,
    modern_stage: bool,
}

#[cfg(any(windows, test))]
#[derive(Clone, Copy)]
enum Request {
    User(NativeExplorerAction),
    Hook(NativeInstallerHook),
}

#[cfg(any(windows, test))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Plan {
    WriteClassic { remember: bool },
    RemoveClassic { remember: bool },
    WriteModern { remove_classic: bool },
    RemoveModern,
    RefreshModern,
    NoChange(NativeExplorerOutcome),
}

#[cfg(any(windows, test))]
fn preference(settings: &ContextMenuSettings) -> Result<MenuPreference, String> {
    if settings.classic_opt_out {
        return Ok(MenuPreference::Off);
    }
    match settings.preferred_mode.as_str() {
        "off" => Ok(MenuPreference::Off),
        "auto" => Ok(MenuPreference::Automatic),
        "classic" => Ok(MenuPreference::Classic),
        "win11_modern" => Ok(MenuPreference::Modern),
        _ => Err("Explorer menu preferences could not be read. No registration changed.".into()),
    }
}

#[cfg(any(windows, test))]
fn plan(state: &Observed, request: Request) -> Result<Plan, String> {
    const MODERN_OWNED: &str = "The Windows 11 menu is managed by the installed package. Use the matching installer to change its registration.";
    let proposed: Result<Plan, String> = match request {
        Request::User(NativeExplorerAction::EnableClassic) => {
            if state.modern {
                return Err(MODERN_OWNED.into());
            }
            Ok(Plan::WriteClassic { remember: true })
        }
        Request::User(NativeExplorerAction::DisableClassic) => {
            if state.modern {
                return Err(MODERN_OWNED.into());
            }
            Ok(Plan::RemoveClassic { remember: true })
        }
        Request::User(NativeExplorerAction::EnableModern) => {
            if state.modern {
                return Err("The Windows 11 menu is already registered.".into());
            }
            if !state.modern_supported {
                return Err(
                    "Windows 11 top-level menu requires Windows 11 (build 22000 or newer).".into(),
                );
            }
            if !state.modern_bundle_present {
                return Err(
                    "Windows 11 shell extension files are missing. Reinstall FolderPainter to enable it.".into(),
                );
            }
            let remove_classic = state.classic.existing_before_change()?;
            Ok(Plan::WriteModern { remove_classic })
        }
        Request::User(NativeExplorerAction::DisableModern) => {
            if !state.modern {
                return Err("The Windows 11 menu is not registered.".into());
            }
            Ok(Plan::RemoveModern)
        }
        Request::User(NativeExplorerAction::RefreshMenu) => {
            if state.modern {
                if state.classic != ClassicSurface::Absent {
                    return Err(
                        "Two FolderPainter menus appear registered. Use the installer repair to unlink the previous mode.".into(),
                    );
                }
                if !state.modern_stage {
                    return Err(
                        "The Windows 11 menu needs the matching signed extension. Reinstall or repair before refreshing.".into(),
                    );
                }
                Ok(Plan::RefreshModern)
            } else if state.classic != ClassicSurface::Absent
                && state.preference != MenuPreference::Off
            {
                Ok(Plan::WriteClassic { remember: false })
            } else {
                Err("Enable the classic menu before refreshing it.".into())
            }
        }
        Request::Hook(NativeInstallerHook::PostInstall) => {
            if state.preference == MenuPreference::Off {
                return Ok(Plan::NoChange(NativeExplorerOutcome::LeftDisabled));
            }
            if state.modern {
                // Refreshing menu.json before the installer registers the
                // correct signed version may strand the existing extension.
                return Ok(Plan::NoChange(NativeExplorerOutcome::ModernLeftToInstaller));
            }
            if state.preference == MenuPreference::Modern {
                return Err(
                    "The Windows 11 menu requires the matching signed package. No classic fallback was registered.".into(),
                );
            }
            Ok(Plan::WriteClassic { remember: false })
        }
        Request::Hook(NativeInstallerHook::UninstallCleanup) => {
            if state.modern {
                return Err(MODERN_OWNED.into());
            }
            Ok(Plan::RemoveClassic { remember: false })
        }
    };
    let proposed = proposed?;
    if matches!(
        proposed,
        Plan::WriteClassic { .. } | Plan::RemoveClassic { .. }
    ) {
        state.classic.existing_before_change()?;
    }
    Ok(proposed)
}

#[cfg(any(windows, test))]
mod classic_assets;
#[cfg(windows)]
mod host;
#[cfg(windows)]
use host::Install;

pub fn inspect_admitted_explorer(store: &StorageStore) -> Result<NativeExplorerStatus, String> {
    #[cfg(windows)]
    {
        Install::bind(&store.paths)?.status(store)
    }
    #[cfg(not(windows))]
    {
        let _ = store;
        Err("Explorer menus are available only on an admitted Windows installation.".into())
    }
}

pub fn change_admitted_explorer(
    store: &StorageStore,
    shown: &NativeExplorerStatus,
    action: NativeExplorerAction,
) -> Result<NativeExplorerStatus, String> {
    #[cfg(windows)]
    {
        let install = Install::bind(&store.paths)?;
        let actual = install.status(store)?;
        if &actual != shown {
            return Err("The Explorer menu changed after review. Check status again.".into());
        }
        install.perform(
            &plan(&actual.observed(), Request::User(action))?,
            Some(store),
        )?;
        install.status(store)
    }
    #[cfg(not(windows))]
    {
        let _ = (store, shown, action);
        Err("Explorer menus are available only on an admitted Windows installation.".into())
    }
}

/// This path is used only by the admitted native --context-register-classic
/// and --uninstall-cleanup hooks. It never opens a fallback or preview DB.
/// Cleanup never opens or removes the app DB and cannot remove a Modern package.
pub fn run_admitted_explorer_hook(
    paths: &AppPaths,
    hook: NativeInstallerHook,
) -> Result<NativeExplorerOutcome, String> {
    #[cfg(windows)]
    {
        Install::bind(paths)?.hook(hook)
    }
    #[cfg(not(windows))]
    {
        let _ = (paths, hook);
        Err("Explorer installer hooks are Windows-only.".into())
    }
}

#[cfg(test)]
mod tests;
