//! Boundary around the Windows registry and the approved installation's data.
//! Do not use from a portable/preview build or outside an admitted call path.

use super::{
    ClassicSurface, MenuPreference, NativeExplorerOutcome, NativeExplorerStatus,
    NativeInstallerHook, Observed, Plan, Request,
    classic_assets::{restore_swapped_assets, swap_staged_assets},
    explorer_transaction, inspect_classic_state, plan, preference,
};
use crate::{
    commands::context_menu::{
        CLASSES_BASE, ContextMenuManifest, ContextMenuSettings, SHELL_EXT_DLL_NAME,
        build_manifest_with_config, disable_win11_modern_package, is_dev_executable,
        is_win11_modern_registered, is_windows_11,
        manifest::{build_manifest_staged_with_config, stage_base_icons_and_pkg},
        msix::{prune_old_staged_packages, register_staged_modern_package},
        registry::{
            ClassicRegistrySnapshot, classic_plan, classic_plan_without_position,
            has_owned_classic_keys,
        },
        remove_classic_registry_under, save_settings_to_path,
    },
    shell::{attributes::is_reparse_point_or_symlink, notify},
    storage::{
        db::{StorageStore, canonical_folder_key},
        library::LibraryQuery,
        paths::AppPaths,
    },
};
use serde::de::DeserializeOwned;
use std::{
    fs::{self, File},
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
};

const APP_ID: &str = "com.folderpainter.app";
const STABLE_EXE: &str = "folderpainter.exe";
const VERSION: &str = env!("CARGO_PKG_VERSION");

pub(super) struct Install {
    paths: AppPaths,
    exe: PathBuf,
    bundle: PathBuf,
}

impl Install {
    pub(super) fn bind(paths: &AppPaths) -> Result<Self, String> {
        let local = dirs::data_local_dir().ok_or("LocalAppData is unavailable.")?;
        // Check the already-admitted paths. Never recompute profile selection
        // from flags, force-portable environment, or a second process CWD.
        if paths.portable_ini_path.is_some()
            || !same_path(&paths.data_root, &local.join(APP_ID))
            || !same_path(&paths.legacy_root, &local.join("FolderPainter"))
        {
            return Err(
                "Explorer registration is unavailable in portable or isolated profiles.".into(),
            );
        }
        let exe =
            std::env::current_exe().map_err(|e| format!("Cannot locate the installed app: {e}"))?;
        if is_dev_executable(&exe)
            || !exe
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case(STABLE_EXE))
        {
            return Err(
                "Explorer registration is available only to the admitted installed executable."
                    .into(),
            );
        }
        local_path(&exe)?;
        let parent = exe
            .parent()
            .ok_or("The installed app has no parent directory.")?;
        let bundle = parent.join("context_menu_bundle");
        for path in [&paths.data_root, &paths.context_menu_dir(), &bundle] {
            local_path(path)?;
        }
        Ok(Self {
            paths: paths.clone(),
            exe,
            bundle,
        })
    }

    fn settings_path(&self) -> PathBuf {
        self.paths.data_root.join("settings.json")
    }

    fn settings(&self) -> Result<ContextMenuSettings, String> {
        if let Some(settings) = read_json(&self.settings_path(), 128 * 1024)? {
            return Ok(settings);
        }
        // The stable application could inherit these preferences without
        // migrating the file on every diagnostics check.
        Ok(
            read_json(&self.paths.legacy_root.join("settings.json"), 128 * 1024)?
                .unwrap_or_default(),
        )
    }

    fn menu(&self) -> Result<Option<ContextMenuManifest>, String> {
        read_json(
            &self.paths.context_menu_dir().join("menu.json"),
            2 * 1024 * 1024,
        )
    }

    fn modern_current_stage(&self) -> bool {
        let stage = self.paths.context_menu_dir().join("pkg").join(VERSION);
        ["AppxManifest.xml", SHELL_EXT_DLL_NAME].iter().all(|name| {
            let staged = stage.join(name);
            let packaged = self.bundle.join(name);
            local_path(&staged).is_ok()
                && local_path(&packaged).is_ok()
                && crate::commands::context_menu::msix::files_have_identical_bytes(
                    &staged, &packaged,
                )
        })
    }

    fn classic(&self) -> Result<ClassicSurface, String> {
        inspect_classic_state(
            has_owned_classic_keys(),
            || self.menu(),
            |menu| {
                let icons = self.paths.context_menu_dir().join("icons");
                let assets_complete = std::iter::once(menu.app_icon_path.as_str())
                    .chain(std::iter::once(menu.restore_icon_path.as_str()))
                    .chain(menu.items.iter().filter_map(|item| {
                        (!item.ico_path.is_empty()).then_some(item.ico_path.as_str())
                    }))
                    .all(|file| {
                        let file = Path::new(file);
                        file.parent()
                            .is_some_and(|parent| same_path(parent, &icons))
                            && local_path(file).is_ok()
                            && file.is_file()
                    });
                if menu.version != 2
                    || !same_path(Path::new(&menu.exe_path), &self.exe)
                    || !assets_complete
                {
                    return Ok(ClassicSurface::NeedsRepair);
                }
                if let Ok(expected) = classic_plan(CLASSES_BASE, &menu)
                    && expected.readback()?
                {
                    return Ok(ClassicSurface::Current);
                }
                if let Ok(legacy) = classic_plan_without_position(CLASSES_BASE, &menu)
                    && legacy.readback()?
                {
                    return Ok(ClassicSurface::Outdated);
                }
                Ok(ClassicSurface::NeedsRepair)
            },
        )
    }

    pub(super) fn status(&self, store: &StorageStore) -> Result<NativeExplorerStatus, String> {
        self.check_store(store)?;
        Ok(NativeExplorerStatus {
            classic: self.classic()?,
            modern_registered: is_win11_modern_registered(),
            modern_supported: is_windows_11(),
            modern_bundle_present: [
                "AppxManifest.xml",
                "FolderPainterShell.msix",
                SHELL_EXT_DLL_NAME,
            ]
            .iter()
            .all(|file| {
                let file = self.bundle.join(file);
                local_path(&file).is_ok() && file.is_file()
            }),
            modern_current_stage: self.modern_current_stage(),
            preference: preference(&self.settings()?)?,
            missing_pinned_icons: store.find_missing_pinned_icons()?.len(),
        })
    }

    fn check_store(&self, store: &StorageStore) -> Result<(), String> {
        if store.paths.portable_ini_path.is_some()
            || !same_path(&self.paths.data_root, &store.paths.data_root)
            || !same_path(&self.paths.legacy_root, &store.paths.legacy_root)
        {
            return Err("The Explorer menu did not receive the admitted storage profile.".into());
        }
        Ok(())
    }

    fn ensure_clean_icons_dir(&self) -> Result<(), String> {
        // The stable manifest compiler writes icon cache entries by basename.
        // Reject redirects in its existing writable cache before using it.
        let icons = self.paths.context_menu_dir().join("icons");
        match fs::read_dir(icons) {
            Ok(entries) => {
                for entry in entries {
                    let entry =
                        entry.map_err(|e| format!("Cannot inspect Explorer icon cache: {e}"))?;
                    if is_reparse_point_or_symlink(&entry.path()) {
                        return Err(
                            "The Explorer icon cache contains a filesystem redirect.".into()
                        );
                    }
                }
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(format!("Cannot read Explorer icon cache: {e}")),
        }
        Ok(())
    }

    fn rebuild(&self, store: Option<&StorageStore>) -> Result<ContextMenuManifest, String> {
        let store = store.ok_or("Explorer menu generation needs the admitted profile.")?;
        self.check_store(store)?;
        let ctx = self.paths.context_menu_dir();
        for path in [ctx.clone(), ctx.join("menu.json"), ctx.join("icons")] {
            local_path(&path)?;
        }
        self.ensure_clean_icons_dir()?;
        let config = store.get_context_menu_config()?;
        let icons = store.query_library_icons(&LibraryQuery::default())?;
        // Publish only the stable version-2 menu and icon catalog. Do not
        // copy, remove or prune packages, or switch AppX registration here.
        build_manifest_with_config(&ctx, &self.exe, None, VERSION, false, &config, &icons)
    }

    fn save_preference(&self, classic_opt_out: bool, preferred_mode: &str) -> Result<(), String> {
        local_path(&self.settings_path())?;
        save_settings_to_path(
            &self.settings_path(),
            &ContextMenuSettings {
                classic_opt_out,
                preferred_mode: preferred_mode.into(),
            },
        )
        .map_err(|e| format!("The Explorer menu changed, but saving its preference failed: {e}"))
    }

    fn remember(&self, enabled: bool) -> Result<(), String> {
        self.save_preference(!enabled, if enabled { "classic" } else { "off" })
    }

    fn perform_classic_write(&self, store: Option<&StorageStore>) -> Result<(), String> {
        let store = store.ok_or("Explorer menu generation needs the admitted profile.")?;
        self.check_store(store)?;
        let ctx = self.paths.context_menu_dir();
        for path in [ctx.clone(), ctx.join("menu.json"), ctx.join("icons")] {
            local_path(&path)?;
        }
        let live_icons = ctx.join("icons");
        match fs::read_dir(&live_icons) {
            Ok(entries) => {
                for entry in entries {
                    let entry =
                        entry.map_err(|e| format!("Cannot inspect Explorer icon cache: {e}"))?;
                    if is_reparse_point_or_symlink(&entry.path()) {
                        return Err(
                            "The Explorer icon cache contains a filesystem redirect.".into()
                        );
                    }
                }
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(format!("Cannot read Explorer icon cache: {e}")),
        }
        fs::create_dir_all(&ctx)
            .map_err(|e| format!("Cannot prepare Explorer data directory: {e}"))?;
        let nonce = uuid::Uuid::new_v4().simple().to_string();
        let stage_dir = ctx.join(format!(".fp_stage_{nonce}"));
        let backup_dir = ctx.join(format!(".fp_backup_{nonce}"));

        let config = store.get_context_menu_config()?;
        let library_icons = store.query_library_icons(&LibraryQuery::default())?;
        let stage_result =
            (|| -> Result<(ContextMenuManifest, ClassicRegistrySnapshot, _), String> {
                let menu = build_manifest_staged_with_config(
                    &stage_dir,
                    &ctx,
                    &self.exe,
                    VERSION,
                    &config,
                    &library_icons,
                )?;
                let expected = classic_plan(CLASSES_BASE, &menu)?;
                let snapshot = ClassicRegistrySnapshot::capture(CLASSES_BASE)?;
                expected.verify_staged(CLASSES_BASE)?;
                Ok((menu, snapshot, expected))
            })();
        let (_menu, snapshot, expected) = match stage_result {
            Ok(ok) => ok,
            Err(err) => {
                let _ = fs::remove_dir_all(&stage_dir);
                return Err(err);
            }
        };

        let swap = swap_staged_assets(&ctx, &stage_dir, &backup_dir);
        if let Err(err) = swap {
            let _ = fs::remove_dir_all(&stage_dir);
            return Err(err);
        }

        if let Err(err) = expected.write_with_snapshot(&snapshot, |_| Ok(())) {
            let restore_assets = restore_swapped_assets(&ctx, &backup_dir);
            let _ = fs::remove_dir_all(&stage_dir);
            return match restore_assets {
                Ok(()) => Err(err),
                Err(asset_err) => Err(format!(
                    "{err} Restoring previous Explorer assets failed (backup kept at {}): {asset_err}",
                    backup_dir.display()
                )),
            };
        }

        let _ = fs::remove_dir_all(&backup_dir);
        let _ = fs::remove_dir_all(&stage_dir);
        Ok(())
    }

    pub(super) fn perform(
        &self,
        plan: &Plan,
        store: Option<&StorageStore>,
    ) -> Result<NativeExplorerOutcome, String> {
        let result = match plan {
            Plan::NoChange(outcome) => return Ok(*outcome),
            Plan::WriteClassic { remember } => {
                if is_win11_modern_registered() {
                    return Err("Windows reports that a Modern menu is registered. Classic was not changed.".into());
                }
                // Hook and UI paths both recheck immediately before the first
                // effect and keep refusal of unverified existing registrations.
                self.classic()?.existing_before_change()?;
                self.perform_classic_write(store)?;
                if *remember {
                    self.remember(true)?;
                }
                NativeExplorerOutcome::ClassicRegistered
            }
            Plan::RemoveClassic { remember } => {
                if is_win11_modern_registered() {
                    return Err(
                        "The installer must clean up the registered Modern package first.".into(),
                    );
                }
                if self.classic()?.existing_before_change()? {
                    remove_classic_registry_under(CLASSES_BASE)?;
                }
                if has_owned_classic_keys()? {
                    return Err(
                        "Some of the Classic Explorer registration is still present.".into(),
                    );
                }
                if *remember {
                    self.remember(false)?;
                }
                // Keep the local icon cache and SQLite history: old folders
                // and the rollback candidate can still reference those files.
                NativeExplorerOutcome::ClassicRemoved
            }
            Plan::WriteModern { remove_classic } => {
                if !is_windows_11() {
                    return Err(
                        "Windows 11 top-level menu requires Windows 11 (build 22000 or newer)."
                            .into(),
                    );
                }
                if is_win11_modern_registered() {
                    return Err("The Windows 11 menu is already registered.".into());
                }
                let classic_present = self.classic()?.existing_before_change()?;
                let ctx = self.paths.context_menu_dir();
                let pkg_root = ctx.join("pkg");
                let pkg_dir = pkg_root.join(VERSION);
                for path in [
                    ctx.clone(),
                    pkg_root.clone(),
                    pkg_dir.clone(),
                    ctx.join("menu.json"),
                    ctx.join("icons"),
                ] {
                    local_path(&path)?;
                }
                self.ensure_clean_icons_dir()?;
                let store = store.ok_or("Explorer menu generation needs the admitted profile.")?;
                self.check_store(store)?;
                let config = store.get_context_menu_config()?;
                let icons = store.query_library_icons(&LibraryQuery::default())?;
                let snapshot = ClassicRegistrySnapshot::capture(CLASSES_BASE)?;
                fs::create_dir_all(&ctx)
                    .map_err(|e| format!("Cannot prepare Explorer data: {e}"))?;
                let stage = tempfile::Builder::new()
                    .prefix(".fp_modern_stage_")
                    .tempdir_in(&ctx)
                    .map_err(|e| format!("Cannot stage Explorer data: {e}"))?;
                let backup = ctx.join(format!(
                    ".fp_modern_backup_{}",
                    uuid::Uuid::new_v4().simple()
                ));
                build_manifest_staged_with_config(
                    stage.path(),
                    &ctx,
                    &self.exe,
                    VERSION,
                    &config,
                    &icons,
                )?;
                swap_staged_assets(&ctx, stage.path(), &backup)?;
                let classic_touched = std::cell::Cell::new(false);
                explorer_transaction(
                    || {
                        stage_base_icons_and_pkg(&ctx, self.exe.parent(), VERSION, false, true)?;
                        register_staged_modern_package(&pkg_dir, false)?;
                        if classic_present || *remove_classic {
                            classic_touched.set(true);
                            remove_classic_registry_under(CLASSES_BASE)?;
                            if has_owned_classic_keys()? {
                                return Err(
                                    "Some Classic Explorer registration keys are still present."
                                        .into(),
                                );
                            }
                        }
                        self.save_preference(false, "win11_modern")
                    },
                    || {
                        let mut failures = Vec::new();
                        if is_win11_modern_registered() {
                            if let Err(err) = disable_win11_modern_package() {
                                failures.push(err);
                            }
                            if is_win11_modern_registered() {
                                failures.push(
                                    "Windows still reports the Modern package as installed.".into(),
                                );
                            }
                        }
                        if let Err(err) = restore_swapped_assets(&ctx, &backup) {
                            failures
                                .push(format!("{err} (asset backup kept at {})", backup.display()));
                        } else {
                            let _ = fs::remove_dir_all(&backup);
                        }
                        if classic_touched.get()
                            && let Err(err) = snapshot.restore()
                        {
                            failures.push(err);
                        }
                        if failures.is_empty() {
                            Ok(())
                        } else {
                            Err(failures.join(" "))
                        }
                    },
                )?;
                let _ = fs::remove_dir_all(&backup);
                prune_old_staged_packages(&pkg_root, VERSION);
                NativeExplorerOutcome::ModernRegistered
            }
            Plan::RemoveModern => {
                if !is_win11_modern_registered() {
                    return Err("The Windows 11 menu is not registered.".into());
                }
                // Persist the opt-out before removing the package. A failed
                // preference write thus leaves the Windows package untouched.
                // If Windows refuses removal, restore the prior preference
                // without trying to reinstall a possibly older package.
                let settings_path = self.settings_path();
                let previous = read_json::<ContextMenuSettings>(&settings_path, 128 * 1024)?;
                self.save_preference(true, "off")?;
                explorer_transaction(
                    || {
                        disable_win11_modern_package()?;
                        if is_win11_modern_registered() {
                            return Err(
                                "Windows still reports that the FolderPainter Windows 11 package is registered."
                                    .into(),
                            );
                        }
                        Ok(())
                    },
                    || {
                        local_path(&settings_path)?;
                        match previous {
                            Some(settings) => save_settings_to_path(&settings_path, &settings),
                            None => fs::remove_file(&settings_path).map_err(|e| {
                                format!("Cannot restore inherited Explorer preference: {e}")
                            }),
                        }
                    },
                )?;
                NativeExplorerOutcome::ModernRemoved
            }
            Plan::RefreshModern => {
                if !is_win11_modern_registered()
                    || !self.modern_current_stage()
                    || has_owned_classic_keys()?
                {
                    return Err(
                        "Explorer registration changed before refresh. Check status again.".into(),
                    );
                }
                self.rebuild(store)?;
                NativeExplorerOutcome::ModernManifestRefreshed
            }
        };
        notify::broadcast_icon_repair();
        Ok(result)
    }

    pub(super) fn hook(&self, hook: NativeInstallerHook) -> Result<NativeExplorerOutcome, String> {
        let observed = Observed {
            preference: if hook == NativeInstallerHook::UninstallCleanup {
                // Only inspect registration, not profile settings or DB.
                MenuPreference::Automatic
            } else {
                preference(&self.settings()?)?
            },
            // Derive the hook's intent first so opt-out and Modern no-ops
            // don't need Classic evidence. Mutating paths check it below.
            classic: ClassicSurface::Absent,
            modern: is_win11_modern_registered(),
            modern_supported: false,
            modern_bundle_present: false,
            modern_stage: false,
        };
        let plan = plan(&observed, Request::Hook(hook))?;
        match plan {
            Plan::WriteClassic { .. } => {
                local_path(&self.paths.db_path())?;
                // Opening the store can initialize profile files. Reject an
                // uncertain existing registration before even opening it.
                self.classic()?.existing_before_change()?;
                let store = StorageStore::open(self.paths.clone())?;
                self.perform(&plan, Some(&store))
            }
            _ => self.perform(&plan, None),
        }
    }
}

fn same_path(left: &Path, right: &Path) -> bool {
    left.is_absolute()
        && right.is_absolute()
        && left
            .to_str()
            .zip(right.to_str())
            .is_some_and(|(a, b)| canonical_folder_key(a) == canonical_folder_key(b))
}

fn local_path(path: &Path) -> Result<(), String> {
    use std::path::{Component, Prefix};
    if !path.is_absolute()
        || path.to_str().is_none()
        || !matches!(path.components().next(), Some(Component::Prefix(prefix))
            if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
        || path.components().any(|p| p == Component::ParentDir)
    {
        return Err("Explorer integration needs an ordinary local drive path.".into());
    }
    for part in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
        if is_reparse_point_or_symlink(part) {
            return Err(
                "Explorer integration cannot use a redirected profile or packaged path.".into(),
            );
        }
    }
    Ok(())
}

fn read_json<T: DeserializeOwned>(path: &Path, limit: u64) -> Result<Option<T>, String> {
    local_path(path)?;
    let file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("Cannot read Explorer settings or manifest: {e}")),
    };
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("The Explorer settings or manifest are not a regular file.".into());
    }
    let mut data = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut data)
        .map_err(|e| format!("Cannot read Explorer settings or manifest: {e}"))?;
    if data.len() as u64 > limit {
        return Err("The Explorer settings or manifest exceed the file size limit.".into());
    }
    serde_json::from_slice(&data)
        .map(Some)
        .map_err(|e| format!("The Explorer settings or manifest are invalid: {e}"))
}
