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
        modern_supported: false,
        modern_bundle_present: false,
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
    state.classic = ClassicSurface::Current;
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
        assert!(plan.values.iter().any(|entry| {
            &entry.key == key
                && entry.name.as_deref() == Some("Position")
                && entry.value == ClassicValue::Text("Top".into())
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

#[test]
fn outdated_classic_allows_user_refresh_while_needs_repair_stays_blocked() {
    let mut prior = observed(MenuPreference::Classic);
    prior.classic = ClassicSurface::Outdated;
    assert_eq!(
        plan(&prior, Request::User(NativeExplorerAction::RefreshMenu)),
        Ok(Plan::WriteClassic { remember: false })
    );
    assert_eq!(
        plan(&prior, Request::User(NativeExplorerAction::DisableClassic)),
        Ok(Plan::RemoveClassic { remember: true })
    );
    assert_eq!(
        plan(&prior, Request::User(NativeExplorerAction::EnableClassic)),
        Ok(Plan::WriteClassic { remember: true })
    );
}

#[test]
fn modern_enable_and_disable_respect_support_bundle_and_classic_safety() {
    let mut state = observed(MenuPreference::Classic);
    assert!(plan(&state, Request::User(NativeExplorerAction::EnableModern)).is_err());
    assert!(plan(&state, Request::User(NativeExplorerAction::DisableModern)).is_err());

    state.modern_supported = true;
    assert!(plan(&state, Request::User(NativeExplorerAction::EnableModern)).is_err());

    state.modern_bundle_present = true;
    assert_eq!(
        plan(&state, Request::User(NativeExplorerAction::EnableModern)),
        Ok(Plan::WriteModern {
            remove_classic: false
        })
    );

    state.classic = ClassicSurface::Current;
    assert_eq!(
        plan(&state, Request::User(NativeExplorerAction::EnableModern)),
        Ok(Plan::WriteModern {
            remove_classic: true
        })
    );

    state.classic = ClassicSurface::NeedsRepair;
    assert!(plan(&state, Request::User(NativeExplorerAction::EnableModern)).is_err());

    state.classic = ClassicSurface::Absent;
    state.modern = true;
    assert!(plan(&state, Request::User(NativeExplorerAction::EnableModern)).is_err());
    assert_eq!(
        plan(&state, Request::User(NativeExplorerAction::DisableModern)),
        Ok(Plan::RemoveModern)
    );
}

#[test]
fn unverified_existing_classic_is_not_a_mutation_plan() {
    // NeedsRepair is the real host's classification when a named registration
    // remains but its prior v2 manifest or expected readback cannot be verified.
    let mut prior = observed(MenuPreference::Classic);
    prior.classic = ClassicSurface::NeedsRepair;
    for request in [
        Request::User(NativeExplorerAction::EnableClassic),
        Request::User(NativeExplorerAction::RefreshMenu),
        Request::User(NativeExplorerAction::DisableClassic),
        Request::Hook(NativeInstallerHook::PostInstall),
        Request::Hook(NativeInstallerHook::UninstallCleanup),
    ] {
        let effects = Cell::new(0);
        let decision = plan(&prior, request).map(|approved| {
            if matches!(
                approved,
                Plan::WriteClassic { .. } | Plan::RemoveClassic { .. }
            ) {
                effects.set(effects.get() + 1);
            }
        });
        assert_eq!(
            effects.get(),
            0,
            "unverified Classic state admitted a write/removal"
        );
        assert!(decision.is_err());
    }
}

#[test]
fn classic_evidence_fails_closed_before_effects_but_all_missing_is_fresh() {
    use std::fs;

    let scratch = tempfile::tempdir().unwrap();
    let prior_path = scratch.path().join("menu.json");
    let read_marker = || match fs::read(&prior_path) {
        Ok(bytes) => serde_json::from_slice::<ContextMenuManifest>(&bytes)
            .map(Some)
            .map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    };
    let fixture_menu = |version| {
        serde_json::to_vec(&ContextMenuManifest {
            version,
            title: "Test menu".into(),
            exe_path: r"C:\Fixture\FolderPainter.exe".into(),
            app_icon_path: "app.ico".into(),
            restore_icon_path: "restore.ico".into(),
            items: vec![ContextMenuItem {
                action_kind: MenuActionKind::OpenApp,
                ..Default::default()
            }],
        })
        .unwrap()
    };
    let verify = |menu: ContextMenuManifest| {
        Ok(menu.version == 2 && classic_plan(CLASSES_BASE, &menu).is_ok())
    };
    let effects = Cell::new(0);
    let effect = |result: Result<ClassicSurface, String>| {
        result
            .and_then(ClassicSurface::existing_before_change)
            .inspect(|_| effects.set(effects.get() + 1))
    };

    assert!(
        effect(inspect_classic(
            Err("Registry unreadable".into()),
            read_marker,
            verify
        ))
        .is_err()
    );
    assert!(
        effect(inspect_classic(Ok(true), read_marker, verify)).is_err(),
        "missing prior"
    );
    fs::write(&prior_path, b"invalid JSON").unwrap();
    assert!(
        effect(inspect_classic(Ok(true), read_marker, verify)).is_err(),
        "malformed prior"
    );
    assert!(
        effect(inspect_classic(
            Ok(true),
            || Err("access denied".into()),
            verify
        ))
        .is_err()
    );
    fs::write(&prior_path, fixture_menu(1)).unwrap();
    assert!(
        effect(inspect_classic(Ok(true), read_marker, verify)).is_err(),
        "unsupported prior"
    );
    fs::write(&prior_path, fixture_menu(2)).unwrap();
    assert!(
        effect(inspect_classic(Ok(true), read_marker, |_| Err(
            "readback failed".into()
        )))
        .is_err()
    );
    assert_eq!(effects.get(), 0);

    assert_eq!(
        effect(inspect_classic(Ok(true), read_marker, verify)),
        Ok(true)
    );
    assert_eq!(
        effect(inspect_classic(
            Ok(false),
            || panic!("fresh route read a missing prior"),
            verify
        )),
        Ok(false)
    );
}

#[test]
fn uncertain_classic_does_not_block_installer_noops() {
    let mut prior = observed(MenuPreference::Off);
    prior.classic = ClassicSurface::NeedsRepair;
    assert_eq!(
        plan(&prior, Request::Hook(NativeInstallerHook::PostInstall)),
        Ok(Plan::NoChange(NativeExplorerOutcome::LeftDisabled))
    );
    prior.preference = MenuPreference::Automatic;
    prior.modern = true;
    assert_eq!(
        plan(&prior, Request::Hook(NativeInstallerHook::PostInstall)),
        Ok(Plan::NoChange(NativeExplorerOutcome::ModernLeftToInstaller))
    );
}

#[test]
fn explorer_transaction_restores_every_failed_change() {
    use std::cell::Cell;
    let registered = Cell::new(false);
    for failure in ["Classic cleanup failed", "preference save failed"] {
        let result = explorer_transaction(
            || {
                registered.set(true);
                Err::<(), _>(failure.into())
            },
            || {
                registered.set(false);
                Ok(())
            },
        );
        assert_eq!(result.unwrap_err(), failure);
        assert!(!registered.get());
    }
}

#[test]
fn explorer_transaction_reports_recovery_failure_without_losing_primary_error() {
    let result = explorer_transaction(
        || Err::<(), _>("operation failed".into()),
        || Err("recovery failed".into()),
    );
    let error = result.unwrap_err();
    assert!(error.contains("operation failed") && error.contains("recovery failed"));
    assert_eq!(
        explorer_transaction(|| Ok(42), || panic!("unexpected rollback")),
        Ok(42)
    );
}
