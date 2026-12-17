use super::*;
use crate::commands::context_menu::{
    CLASSES_BASE, ContextMenuItem, ContextMenuManifest, MenuActionKind, build_manifest_with_config,
    registry::{ClassicValue, classic_plan},
};
use crate::storage::{library::LibraryQuery, paths::AppPaths};
use std::{cell::Cell, path::Path};

fn observed(preference: MenuPreference) -> Observed {
    Observed {
        preference,
        classic: ClassicSurface::Absent,
        modern: false,
        modern_stage: false,
    }
}

#[test]
fn installer_preserves_off_manual_and_existing_modern_choices() {
    for preference in [MenuPreference::Automatic, MenuPreference::Classic] {
        assert_eq!(
            plan(
                &observed(preference),
                Request::Hook(NativeInstallerHook::PostInstall)
            ),
            Ok(Plan::WriteClassic { remember: false })
        );
    }
    assert_eq!(
        plan(
            &observed(MenuPreference::Off),
            Request::Hook(NativeInstallerHook::PostInstall)
        ),
        Ok(Plan::NoChange(NativeExplorerOutcome::LeftDisabled))
    );
    let mut modern = observed(MenuPreference::Modern);
    assert!(plan(&modern, Request::Hook(NativeInstallerHook::PostInstall)).is_err());
    modern.modern = true;
    assert_eq!(
        plan(&modern, Request::Hook(NativeInstallerHook::PostInstall)),
        Ok(Plan::NoChange(NativeExplorerOutcome::ModernLeftToInstaller))
    );
    // Do not silently convert or unregister an active Modern installation.
    assert!(
        plan(
            &modern,
            Request::Hook(NativeInstallerHook::UninstallCleanup)
        )
        .is_err()
    );
    assert!(plan(&modern, Request::User(NativeExplorerAction::EnableClassic)).is_err());
    assert!(plan(&modern, Request::User(NativeExplorerAction::DisableClassic)).is_err());
}

#[test]
fn repair_never_implicitly_enables_or_switches_a_mode() {
    let mut state = observed(MenuPreference::Automatic);
    let refresh = Request::User(NativeExplorerAction::RefreshMenu);
    assert!(plan(&state, refresh).is_err());
    state.classic = ClassicSurface::NeedsRepair;
    assert_eq!(
        plan(&state, refresh),
        Ok(Plan::WriteClassic { remember: false })
    );
    state.preference = MenuPreference::Off;
    assert!(plan(&state, refresh).is_err());
    state.modern = true;
    state.modern_stage = true;
    assert!(plan(&state, refresh).is_err(), "conflicting registrations");
    state.classic = ClassicSurface::Absent;
    state.modern_stage = false;
    assert!(
        plan(&state, refresh).is_err(),
        "existing package isn't current"
    );
    state.modern_stage = true;
    assert_eq!(plan(&state, refresh), Ok(Plan::RefreshModern));
}

#[test]
fn preferences_conflicting_with_user_opt_out_never_reenable_classic() {
    for mode in ["auto", "classic", "win11_modern", "future"] {
        assert_eq!(
            preference(&ContextMenuSettings {
                classic_opt_out: true,
                preferred_mode: mode.into()
            }),
            Ok(MenuPreference::Off)
        );
    }
    let explicitly_off = ContextMenuSettings {
        classic_opt_out: false,
        preferred_mode: "off".into(),
    };
    assert_eq!(preference(&explicitly_off), Ok(MenuPreference::Off));
    assert!(
        preference(&ContextMenuSettings {
            preferred_mode: "unknown".into(),
            ..Default::default()
        })
        .is_err()
    );
}

#[test]
fn current_manifest_plans_real_folder_and_background_verbs_without_registration() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let store = StorageStore::open(AppPaths::with_roots(
        root.join("fixture"),
        root.join("legacy"),
    ))
    .unwrap();
    let context = store.paths.context_menu_dir();
    let exe = Path::new(r"C:\Apps & Design\空 FolderPainter\folderpainter.exe");
    let mut config = store.get_context_menu_config().unwrap();
    config.menu_title = "My folder designs".into();
    config.enabled_presets = vec!["cobalt_blue".into()];
    store.save_context_menu_config(&config).unwrap();
    let menu = build_manifest_with_config(
        &context,
        exe,
        None,
        "0.4.1-fixture",
        false,
        &store.get_context_menu_config().unwrap(),
        &store.query_library_icons(&LibraryQuery::default()).unwrap(),
    )
    .unwrap();
    let plan = classic_plan(CLASSES_BASE, &menu).unwrap();
    assert_eq!(
        plan.parent_keys,
        [
            r"Software\Classes\Directory\shell\FolderPainter",
            r"Software\Classes\Directory\Background\shell\FolderPainter",
        ]
    );
    assert_eq!(
        plan.shell_root,
        r"Software\Classes\Directory\ContextMenus\FolderPainter\shell"
    );
    let command = |flag: &str| {
        plan.values.iter().any(|value| {
            value.key.ends_with(r"\command")
                && value.name.is_none()
                && value.value == ClassicValue::Text(format!("\"{}\" {flag} \"%V\"", exe.display()))
        })
    };
    assert!(command("--folder"));
    assert!(command("--import-folder"));
    assert!(command("--context-apply cobalt_blue"));
    assert!(command("--context-restore"));
    for key in &plan.parent_keys {
        assert!(plan.values.iter().any(|entry| {
            &entry.key == key
                && entry.name.as_deref() == Some("MUIVerb")
                && entry.value == ClassicValue::Text("My folder designs".into())
        }));
    }
    assert!(plan.matches(|_| Ok(true)).unwrap());
    assert!(
        !plan
            .matches(|entry| Ok(!entry.key.contains(r"\Background\")))
            .unwrap()
    );
    assert!(
        !plan
            .matches(|entry| Ok(!entry.key.ends_with(r"\command")))
            .unwrap()
    );
    assert!(
        plan.matches(|_| Err("Registry read access denied".into()))
            .is_err()
    );
    assert!(context.join("menu.json").is_file());
    assert!(
        !context.join("pkg").exists(),
        "repair never stages or prunes MSIX"
    );
}

#[test]
fn invalid_saved_selector_is_rejected_before_parent_registration_or_any_writes() {
    let readback = Cell::new(0);
    let mut menu = ContextMenuManifest {
        version: 2,
        title: "Fixture".into(),
        exe_path: r"C:\Apps\FolderPainter\folderpainter.exe".into(),
        app_icon_path: "app.ico".into(),
        restore_icon_path: "reset.ico".into(),
        items: vec![ContextMenuItem {
            id: "test".into(),
            title: "Pinned".into(),
            target_id: Some("lib:stable-id_3".into()),
            action_kind: MenuActionKind::ApplySavedIcon,
            ..Default::default()
        }],
    };
    let plan = classic_plan(CLASSES_BASE, &menu).unwrap();
    assert!(plan.matches(|entry| {
        readback.set(readback.get() + 1);
        Ok(!matches!(&entry.value, ClassicValue::Text(command) if command.contains("lib:stable-id_3")))
    }).is_ok_and(|matched| !matched));
    assert!(readback.get() > 0);
    menu.items[0].target_id = Some("not a single id".into());
    assert!(classic_plan(CLASSES_BASE, &menu).is_err());
    menu.items[0].target_id = Some("-bad-id".into());
    assert!(classic_plan(CLASSES_BASE, &menu).is_err());
}

#[cfg(not(windows))]
#[test]
fn non_windows_hook_fails_before_creating_any_profile() {
    let temp = tempfile::tempdir().unwrap();
    let paths = AppPaths::with_roots(temp.path().join("profile"), temp.path().join("legacy"));
    for hook in [
        NativeInstallerHook::PostInstall,
        NativeInstallerHook::UninstallCleanup,
    ] {
        assert!(run_admitted_explorer_hook(&paths, hook).is_err());
    }
    assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 0);
}

#[test]
fn an_empty_v2_manifest_cannot_be_reported_as_a_working_menu() {
    let manifest = ContextMenuManifest {
        version: 2,
        title: "Folder Menu".into(),
        exe_path: r"C:\Apps\FolderPainter.exe".into(),
        app_icon_path: "app.ico".into(),
        restore_icon_path: "restore.ico".into(),
        items: Vec::new(),
    };
    assert!(classic_plan(CLASSES_BASE, &manifest).is_err());
}
