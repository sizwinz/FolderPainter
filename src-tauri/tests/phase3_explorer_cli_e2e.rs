use folderpainter_lib::cli::{execute_cli_with_store, parse_cli_args};
use folderpainter_lib::commands::context_menu::{
    ContextMenuManifest, ContextMenuMode, ContextMenuSettings, MenuActionKind,
    build_manifest_with_config, check_classic_registry_under, plan_mode_transition,
    remove_classic_registry_under, should_auto_enable_classic, should_refresh_active_menu,
    write_classic_registry_under,
};
use folderpainter_lib::commands::folder_icon::get_current_icon;
use folderpainter_lib::commands::undo::{
    execute_tracked_apply_with_store, execute_undo_op_with_store,
};
use folderpainter_lib::storage::db::StorageStore;
use folderpainter_lib::storage::library::{
    ContextMenuConfig, ContextMenuSectionConfig, LibraryQuery, SaveIconInput,
};
use folderpainter_lib::storage::paths::AppPaths;
use image::{Rgba, RgbaImage};
use std::collections::HashMap;
use std::fs;
use std::sync::atomic::AtomicBool;
use tempfile::tempdir;

struct IsolatedRegistryGuard {
    base_key: String,
}

impl IsolatedRegistryGuard {
    fn new(suffix: &str) -> Self {
        let pid = std::process::id();
        Self {
            base_key: format!(r"Software\Classes\FolderPainterTest_{suffix}_{pid}"),
        }
    }
}

impl Drop for IsolatedRegistryGuard {
    fn drop(&mut self) {
        let _ = remove_classic_registry_under(&self.base_key);
    }
}

#[cfg(windows)]
fn read_hkcu_string(subkey: &str, value_name: Option<&str>) -> Option<String> {
    use windows::Win32::System::Registry::{
        HKEY_CURRENT_USER, KEY_READ, REG_SZ, REG_VALUE_TYPE, RRF_RT_REG_SZ, RegCloseKey,
        RegGetValueW, RegOpenKeyExW,
    };
    use windows::core::{HSTRING, PCWSTR};

    unsafe {
        let subkey_w = HSTRING::from(subkey);
        let mut hkey = Default::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, &subkey_w, Some(0), KEY_READ, &mut hkey).is_err() {
            return None;
        }
        let val_w = value_name.map(HSTRING::from);
        let val_ptr = val_w
            .as_ref()
            .map(|s| PCWSTR(s.as_ptr()))
            .unwrap_or(PCWSTR::null());

        let mut data_type = REG_VALUE_TYPE::default();
        let mut cb_data: u32 = 0;
        let query_len = RegGetValueW(
            hkey,
            PCWSTR::null(),
            val_ptr,
            RRF_RT_REG_SZ,
            Some(&mut data_type),
            None,
            Some(&mut cb_data),
        );
        if query_len.is_err() || data_type != REG_SZ || cb_data < 2 {
            let _ = RegCloseKey(hkey);
            return None;
        }
        let mut buf = vec![0u16; (cb_data as usize).div_ceil(2)];
        let query_data = RegGetValueW(
            hkey,
            PCWSTR::null(),
            val_ptr,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut cb_data),
        );
        let _ = RegCloseKey(hkey);
        if query_data.is_err() {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]))
    }
}

#[cfg(windows)]
#[path = "support/private_test_hive.rs"]
mod private_test_hive;

#[test]
fn test_phase3_pinning_customization_manifest_v2_and_isolated_registry_lifecycle() {
    #[cfg(windows)]
    private_test_hive::run_for(
        stringify!(test_phase3_pinning_customization_manifest_v2_and_isolated_registry_lifecycle),
        || private_test_hive::with_private_hkcu(exercise_classic_lifecycle),
    );
    #[cfg(not(windows))]
    exercise_classic_lifecycle();
}

fn exercise_classic_lifecycle() {
    let tmp = tempdir().unwrap();
    let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
    let store = StorageStore::open(paths).unwrap();

    // Create two durable icons and one missing-on-disk pinned entry
    let make_input = |name: &str, byte: u8| SaveIconInput {
        display_name: name.to_string(),
        ico_bytes: vec![0x00, 0x00, 0x01, 0x00, 0x01, 0x00, byte, 0x20],
        legacy_preserved_path: None,
        source_type: "imported_ico".to_string(),
        provider_id: "local-library".to_string(),
        source_sha256: None,
        original_filename: Some(format!("{name}.ico")),
        attribution: None,
        preview_data_url: None,
        variant_count: 1,
        max_dimension: 32,
        preserved_original_ico: true,
        source_format: "ico".to_string(),
        collection_id: None,
        skip_if_duplicate: false,
        design_json: None,
    };

    let pin_a = store
        .save_icon_to_library(make_input("Alpha", 1))
        .unwrap()
        .icon;
    let pin_b = store
        .save_icon_to_library(make_input("Beta", 2))
        .unwrap()
        .icon;
    let ghost = store
        .save_icon_to_library(make_input("Ghost", 3))
        .unwrap()
        .icon;
    let fav_only = store
        .save_icon_to_library(make_input("FavoriteStar", 4))
        .unwrap()
        .icon;

    store.set_icon_pinned(&pin_a.id, true).unwrap();
    store.set_icon_pinned(&pin_b.id, true).unwrap();
    store.set_icon_pinned(&ghost.id, true).unwrap();
    store
        .set_icons_favorite(std::slice::from_ref(&fav_only.id), true)
        .unwrap();

    // Delete ghost file on disk to verify missing-asset handling
    fs::remove_file(&ghost.file_path).unwrap();
    assert_eq!(store.find_missing_pinned_icons().unwrap().len(), 1);

    // Reorder pin_b ahead of pin_a + customize label + configure sections
    store
        .reorder_pinned_icons(&[pin_b.id.clone(), pin_a.id.clone()])
        .unwrap();

    let mut custom_titles = HashMap::new();
    custom_titles.insert(pin_b.id.clone(), "Beta Priority".to_string());
    let config = ContextMenuConfig {
        menu_title: "Paint Folder".to_string(),
        section_order: vec![
            ContextMenuSectionConfig {
                id: "pinned".to_string(),
                enabled: true,
                label: "Pinned Icons".to_string(),
            },
            ContextMenuSectionConfig {
                id: "favorites".to_string(),
                enabled: false,
                label: "Favorite Icons".to_string(),
            },
            ContextMenuSectionConfig {
                id: "presets".to_string(),
                enabled: true,
                label: "Color Presets".to_string(),
            },
            ContextMenuSectionConfig {
                id: "actions".to_string(),
                enabled: true,
                label: "Folder Actions".to_string(),
            },
        ],
        max_pinned_icons: 10,
        max_favorite_icons: 5,
        max_recent_icons: 5,
        sync_favorites_to_menu: true,
        enabled_presets: vec!["cobalt_blue".to_string(), "crimson_red".to_string()],
        include_restore_action: true,
        include_open_app_action: true,
        include_import_action: true,
        custom_pin_titles: custom_titles,
    };
    store.save_context_menu_config(&config).unwrap();

    let all_icons = store.query_library_icons(&LibraryQuery::default()).unwrap();
    let ctx_dir = tmp.path().join("context_menu");
    let exe_v1 = tmp.path().join("v1").join("FolderPainter.exe");
    let manifest_v1 = build_manifest_with_config(
        &ctx_dir,
        &exe_v1,
        None,
        "0.3.1",
        false,
        &store.get_context_menu_config().unwrap(),
        &all_icons,
    )
    .unwrap();

    assert_eq!(manifest_v1.version, 2);
    assert_eq!(manifest_v1.title, "Paint Folder");
    let manifest_disk: ContextMenuManifest =
        serde_json::from_str(&fs::read_to_string(ctx_dir.join("menu.json")).unwrap()).unwrap();
    assert_eq!(manifest_disk, manifest_v1);

    let saved_titles: Vec<&str> = manifest_v1
        .items
        .iter()
        .filter(|i| i.action_kind == MenuActionKind::ApplySavedIcon)
        .map(|i| i.title.as_str())
        .collect();
    // Pinned order Beta Priority -> Alpha, plus FavoriteStar via sync, Ghost omitted safely
    assert_eq!(saved_titles, vec!["Beta Priority", "Alpha", "FavoriteStar"]);
    assert!(
        manifest_v1
            .items
            .iter()
            .any(|i| i.action_kind == MenuActionKind::Separator)
    );
    assert!(
        manifest_v1
            .items
            .iter()
            .any(|i| i.action_kind == MenuActionKind::ImportIcon)
    );

    // Unpin missing ghost item cleans up DB state cleanly
    assert_eq!(store.unpin_missing_icons().unwrap(), 1);
    assert!(store.find_missing_pinned_icons().unwrap().is_empty());

    // Isolated Classic HKCU write, upgrade relocation check, opt-out guard, and uninstall cleanup
    let guard = IsolatedRegistryGuard::new("Lifecycle");
    write_classic_registry_under(&guard.base_key, &manifest_v1).unwrap();
    assert!(check_classic_registry_under(&guard.base_key));

    #[cfg(windows)]
    {
        let root_title = read_hkcu_string(
            &format!(r"{}\Directory\shell\FolderPainter", guard.base_key),
            Some("MUIVerb"),
        );
        assert_eq!(root_title.as_deref(), Some("Paint Folder"));

        let first_cmd = read_hkcu_string(
            &format!(
                r"{}\Directory\ContextMenus\FolderPainter\shell\000_lib_{}\command",
                guard.base_key, pin_b.id
            ),
            None,
        );
        assert!(
            first_cmd
                .as_deref()
                .unwrap_or_default()
                .contains("--apply-icon"),
            "unexpected command string: {first_cmd:?}"
        );
    }

    // Relocated exe path (simulating upgrade) triggers refresh and removes stale verbs cleanly
    let exe_v2 = tmp.path().join("v2").join("FolderPainter.exe");
    let exe_changed = manifest_v1.exe_path != exe_v2.to_string_lossy().as_ref();
    assert!(should_refresh_active_menu(
        false,
        &exe_v2,
        exe_changed,
        false
    ));
    let mut cfg_reordered = config.clone();
    cfg_reordered.enabled_presets = vec!["emerald_green".to_string()];
    let manifest_v2 = build_manifest_with_config(
        &ctx_dir,
        &exe_v2,
        None,
        "0.3.2",
        false,
        &cfg_reordered,
        &all_icons,
    )
    .unwrap();
    write_classic_registry_under(&guard.base_key, &manifest_v2).unwrap();

    #[cfg(windows)]
    {
        let old_preset = read_hkcu_string(
            &format!(
                r"{}\Directory\ContextMenus\FolderPainter\shell\005_cobalt_blue\command",
                guard.base_key
            ),
            None,
        );
        assert!(
            old_preset.is_none(),
            "stale preset registry entry must not survive update: {old_preset:?}"
        );
    }

    // Opted-out settings never auto-enable classic mode
    let opt_out = ContextMenuSettings {
        classic_opt_out: true,
        preferred_mode: "off".to_string(),
    };
    assert!(!should_auto_enable_classic(
        false, &exe_v2, &opt_out, false, false
    ));
    assert!(plan_mode_transition(&ContextMenuMode::Off).remove_classic);

    // Uninstall removes all isolated HKCU keys cleanly
    remove_classic_registry_under(&guard.base_key).unwrap();
    assert!(!check_classic_registry_under(&guard.base_key));
}

#[test]
fn test_phase3_cli_unicode_quoting_concurrent_gui_and_partial_failures() {
    let tmp = tempdir().unwrap();
    let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
    let store_a = StorageStore::open(paths.clone()).unwrap();
    let store_b = StorageStore::open(paths.clone()).unwrap();

    let dir_unicode = tmp.path().join("Проекты 2026 & Notes");
    let dir_sub = dir_unicode.join("Nested Sub");
    let dir_spaces = tmp.path().join("Folder With Spaces");
    let dir_missing = tmp.path().join("Missing Target");
    fs::create_dir_all(&dir_sub).unwrap();
    fs::create_dir_all(&dir_spaces).unwrap();

    // Generate genuine image and verify --apply-file offline durability after source removal
    let src_img = tmp.path().join("source icon.png");
    RgbaImage::from_pixel(48, 48, Rgba([16, 150, 120, 255]))
        .save_with_format(&src_img, image::ImageFormat::Png)
        .unwrap();

    let apply_file_action = parse_cli_args([
        "folderpainter-cli.exe",
        "--apply-file",
        src_img.to_str().unwrap(),
        dir_unicode.to_str().unwrap(),
        "--recursive",
        "--json",
    ]);
    let apply_res = execute_cli_with_store(&apply_file_action, &store_a);
    assert_eq!(apply_res.exit_code, 0, "stderr: {}", apply_res.stderr);
    fs::remove_file(&src_img).unwrap();

    assert!(
        get_current_icon(dir_sub.to_string_lossy().into_owned())
            .unwrap()
            .is_some()
    );

    // Concurrent GUI apply (store_b) + CLI read (store_a) over SQLite WAL must not error
    std::thread::scope(|s| {
        let t1 = s.spawn(|| {
            let dummy_ico = tmp.path().join("direct.ico");
            fs::write(&dummy_ico, b"\x00\x00\x01\x00\x01\x00concurrent").unwrap();
            execute_tracked_apply_with_store(
                &store_b,
                &dir_spaces,
                dummy_ico.to_str().unwrap(),
                false,
                &AtomicBool::new(false),
                |_| Ok(()),
                |_, _, _| {},
            )
            .unwrap()
        });
        let t2 = s.spawn(|| {
            execute_cli_with_store(
                &parse_cli_args([
                    "folderpainter-cli.exe",
                    "--get-current-icon",
                    dir_unicode.to_str().unwrap(),
                    "--json",
                ]),
                &store_a,
            )
        });
        assert_eq!(t1.join().unwrap().status, "completed");
        assert_eq!(t2.join().unwrap().exit_code, 0);
    });

    // CLI history shares SQLite undo stack cleanly with GUI store
    assert_eq!(store_b.list_operations_by_stack("undo").unwrap().len(), 2);
    let undo_res = execute_undo_op_with_store(&store_b, None, false).unwrap();
    assert_eq!(undo_res.status, "completed");

    // Multi-folder partial failure exits 1 while STILL succeeding on valid folder
    let partial = execute_cli_with_store(
        &parse_cli_args([
            "folderpainter-cli.exe",
            "--apply-preset",
            "blue",
            dir_spaces.to_str().unwrap(),
            dir_missing.to_str().unwrap(),
            "--json",
        ]),
        &store_a,
    );
    assert_eq!(partial.exit_code, 1);
    let parsed: serde_json::Value = serde_json::from_str(&partial.stdout).unwrap();
    assert_eq!(parsed["succeeded_folders"], 1);
    assert_eq!(parsed["failed_folders"], 1);
    assert!(
        get_current_icon(dir_spaces.to_string_lossy().into_owned())
            .unwrap()
            .is_some()
    );

    // Invalid syntax fails cleanly with exit code 2
    let bad = execute_cli_with_store(
        &parse_cli_args(["folderpainter-cli.exe", "--invalid-unknown-flag"]),
        &store_a,
    );
    assert_eq!(bad.exit_code, 2);

    // Offline restore cleans up nested dir
    let restore = execute_cli_with_store(
        &parse_cli_args([
            "folderpainter-cli.exe",
            "--restore",
            dir_unicode.to_str().unwrap(),
            "--recursive",
        ]),
        &store_a,
    );
    assert_eq!(restore.exit_code, 0);
    assert_eq!(
        get_current_icon(dir_sub.to_string_lossy().into_owned()).unwrap(),
        None
    );
}

#[test]
fn test_classic_registry_repair_preserves_prior_tree_on_mid_write_failure() {
    #[cfg(windows)]
    private_test_hive::run_for(
        stringify!(test_classic_registry_repair_preserves_prior_tree_on_mid_write_failure),
        || private_test_hive::with_private_hkcu(exercise_failed_classic_repair),
    );
    #[cfg(not(windows))]
    exercise_failed_classic_repair();
}

fn exercise_failed_classic_repair() {
    use folderpainter_lib::commands::context_menu::ContextMenuItem;

    let base_key = r"Software\Classes";
    let original = ContextMenuManifest {
        version: 2,
        title: "Original Classic Menu".to_string(),
        exe_path: r"C:\Fixture\folderpainter.exe".to_string(),
        app_icon_path: r"C:\Fixture\app.ico".to_string(),
        restore_icon_path: r"C:\Fixture\restore.ico".to_string(),
        items: vec![
            ContextMenuItem {
                id: "cobalt_blue".to_string(),
                title: "Cobalt Blue".to_string(),
                ico_path: r"C:\Fixture\cobalt.ico".to_string(),
                action_kind: MenuActionKind::ApplyPreset,
                target_id: Some("cobalt_blue".to_string()),
                group: Some("presets".to_string()),
            },
            ContextMenuItem {
                id: "action_restore".to_string(),
                title: "Restore Default Icon".to_string(),
                ico_path: r"C:\Fixture\restore.ico".to_string(),
                action_kind: MenuActionKind::RestoreDefault,
                target_id: None,
                group: Some("actions".to_string()),
            },
        ],
    };
    write_classic_registry_under(base_key, &original).unwrap();
    assert!(check_classic_registry_under(base_key));

    // A 300-char ASCII ID passes require_id (<= 512) yet exceeds the Windows
    // 255-char registry key name limit, forcing a real mid-write failure.
    let overlong_id = "x".repeat(300);
    let broken = ContextMenuManifest {
        version: 2,
        title: "Replacement Menu".to_string(),
        exe_path: r"C:\Fixture\folderpainter.exe".to_string(),
        app_icon_path: r"C:\Fixture\app.ico".to_string(),
        restore_icon_path: r"C:\Fixture\restore.ico".to_string(),
        items: vec![ContextMenuItem {
            id: overlong_id.clone(),
            title: "Broken Entry".to_string(),
            ico_path: r"C:\Fixture\broken.ico".to_string(),
            action_kind: MenuActionKind::ApplySavedIcon,
            target_id: Some(overlong_id),
            group: Some("pinned".to_string()),
        }],
    };
    assert!(
        write_classic_registry_under(base_key, &broken).is_err(),
        "overlong registry subkey name must fail"
    );
    assert!(
        check_classic_registry_under(base_key),
        "prior Classic menu shell tree must survive a failed replacement"
    );
    #[cfg(windows)]
    {
        assert_eq!(
            read_hkcu_string(
                &format!(r"{base_key}\Directory\shell\FolderPainter"),
                Some("MUIVerb")
            ),
            Some("Original Classic Menu".to_string())
        );
        assert_eq!(
            read_hkcu_string(
                &format!(r"{base_key}\Directory\ContextMenus\FolderPainter\shell\000_cobalt_blue"),
                Some("MUIVerb")
            ),
            Some("Cobalt Blue".to_string())
        );

        // Also inject a failure AFTER shell_root has been cleared and partial
        // replacement values were written, verifying exact snapshot rollback.
        let replacement = ContextMenuManifest {
            version: 2,
            title: "New Valid Menu".to_string(),
            exe_path: r"C:\Fixture\folderpainter.exe".to_string(),
            app_icon_path: r"C:\Fixture\app.ico".to_string(),
            restore_icon_path: r"C:\Fixture\restore.ico".to_string(),
            items: vec![
                ContextMenuItem {
                    id: "ruby_red".to_string(),
                    title: "Ruby Red".to_string(),
                    ico_path: r"C:\Fixture\ruby.ico".to_string(),
                    action_kind: MenuActionKind::ApplyPreset,
                    target_id: Some("ruby_red".to_string()),
                    group: Some("presets".to_string()),
                },
                ContextMenuItem {
                    id: "action_restore".to_string(),
                    title: "Restore Default Icon".to_string(),
                    ico_path: r"C:\Fixture\restore.ico".to_string(),
                    action_kind: MenuActionKind::RestoreDefault,
                    target_id: None,
                    group: Some("actions".to_string()),
                },
            ],
        };
        let err = folderpainter_lib::commands::context_menu::write_classic_registry_with_failure_hook_under(
            base_key,
            &replacement,
            |idx| {
                if idx == 2 {
                    Err("injected mid-commit failure".to_string())
                } else {
                    Ok(())
                }
            },
        )
        .unwrap_err();
        assert!(err.contains("injected mid-commit failure"), "{err}");
        assert_eq!(
            read_hkcu_string(
                &format!(r"{base_key}\Directory\shell\FolderPainter"),
                Some("MUIVerb")
            ),
            Some("Original Classic Menu".to_string())
        );
        assert_eq!(
            read_hkcu_string(
                &format!(r"{base_key}\Directory\ContextMenus\FolderPainter\shell\000_cobalt_blue"),
                Some("MUIVerb")
            ),
            Some("Cobalt Blue".to_string())
        );
        assert_eq!(
            read_hkcu_string(
                &format!(r"{base_key}\Directory\ContextMenus\FolderPainter\shell\000_ruby_red"),
                Some("MUIVerb")
            ),
            None
        );
    }
}
