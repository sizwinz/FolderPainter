use super::manifest::*;
use super::msix::*;
use super::registry::*;
use super::*;
use std::fs;
#[cfg(windows)]
use windows::Win32::Foundation::ERROR_SUCCESS;
#[cfg(windows)]
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, RegCloseKey, RegOpenKeyExW, RegQueryValueExW,
};
#[cfg(windows)]
use windows::core::HSTRING;

#[test]
fn test_provision_context_menu_writes_manifest_icons_and_prunes_old_pkg() {
    let temp_dir = std::env::temp_dir().join(format!(
        "fp_ctx_prov_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let res_dir = temp_dir.join("resources");
    let ctx_res = res_dir.join("context_menu");
    fs::create_dir_all(ctx_res.join("Assets")).unwrap();
    fs::write(ctx_res.join("folderpainter_shell_ext.dll"), b"dll").unwrap();
    fs::write(ctx_res.join("AppxManifest.xml"), b"<Package/>").unwrap();
    fs::write(ctx_res.join("Assets").join("StoreLogo.png"), b"png").unwrap();

    let base_dir = temp_dir.join("context_menu");
    let stale_pkg = base_dir.join("pkg").join("0.2.3");
    fs::create_dir_all(&stale_pkg).unwrap();
    fs::write(stale_pkg.join("folderpainter_shell_ext.dll"), b"old").unwrap();

    let fake_exe = temp_dir.join("FolderPainter.exe");
    let manifest = provision_context_menu_files(&base_dir, &fake_exe, Some(&res_dir), "0.2.5")
        .expect("should provision menu files");

    assert!(base_dir.join("menu.json").exists());
    assert!(Path::new(&manifest.app_icon_path).exists());
    assert!(Path::new(&manifest.restore_icon_path).exists());
    assert_eq!(manifest.items.len(), 13);
    for item in &manifest.items {
        assert!(Path::new(&item.ico_path).exists());
    }
    assert!(
        base_dir
            .join("pkg")
            .join("0.2.5")
            .join(SHELL_EXT_DLL_NAME)
            .exists()
    );
    assert!(!stale_pkg.exists(), "Stale pkg directory should be pruned");

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_hkcu_registry_roundtrip_isolated_test_key() {
    let unique_base = format!(
        r"Software\Classes\FolderPainterTest_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let manifest = ContextMenuManifest {
        version: 1,
        title: "Change Folder Icon".to_string(),
        exe_path: r"C:\Apps\FolderPainter.exe".to_string(),
        app_icon_path: r"C:\Apps\app.ico".to_string(),
        restore_icon_path: r"C:\Apps\restore.ico".to_string(),
        items: vec![ContextMenuItem {
            id: "crimson_red".to_string(),
            title: "Crimson Red".to_string(),
            ico_path: r"C:\Apps\red.ico".to_string(),
            ..Default::default()
        }],
    };

    write_classic_registry_under(&unique_base, &manifest).expect("write test registry keys");
    assert!(check_classic_registry_under(&unique_base));

    remove_classic_registry_under(&unique_base).expect("cleanup test registry keys");
    assert!(!check_classic_registry_under(&unique_base));
}

#[test]
fn test_settings_opt_out_persists() {
    let temp_dir = std::env::temp_dir().join(format!(
        "fp_ctx_set_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&temp_dir).unwrap();
    let path = temp_dir.join("settings.json");

    let saved = ContextMenuSettings {
        classic_opt_out: true,
        preferred_mode: "off".to_string(),
    };
    save_settings_to_path(&path, &saved).unwrap();
    let loaded = load_settings_from_path(&path);
    assert_eq!(loaded, saved);

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_mode_transition_plan_suppresses_classic_for_win11() {
    let to_win11 = plan_mode_transition(&ContextMenuMode::Win11Modern);
    assert_eq!(
        to_win11,
        ModeTransitionPlan {
            write_classic: false,
            remove_classic: true,
            register_win11: true,
            unregister_win11: false,
            opt_out: false,
        }
    );

    let to_classic = plan_mode_transition(&ContextMenuMode::Classic);
    assert_eq!(
        to_classic,
        ModeTransitionPlan {
            write_classic: true,
            remove_classic: false,
            register_win11: false,
            unregister_win11: true,
            opt_out: false,
        }
    );

    let to_off = plan_mode_transition(&ContextMenuMode::Off);
    assert_eq!(
        to_off,
        ModeTransitionPlan {
            write_classic: false,
            remove_classic: true,
            register_win11: false,
            unregister_win11: true,
            opt_out: true,
        }
    );
}

#[test]
fn test_escape_powershell_single_quoted() {
    assert_eq!(
        escape_powershell_single_quoted(r"C:\Users\O'Connor\AppData\Local\pkg"),
        r"C:\Users\O''Connor\AppData\Local\pkg"
    );
}

#[test]
fn test_should_auto_enable_classic_guards() {
    let prod = Path::new(r"C:\Program Files\FolderPainter\FolderPainter.exe");
    let dev = Path::new(r"D:\Repo\src-tauri\target\debug\folderpainter.exe");
    let default_settings = ContextMenuSettings::default();
    let win11_settings = ContextMenuSettings {
        classic_opt_out: false,
        preferred_mode: "win11_modern".to_string(),
    };
    let opted_out = ContextMenuSettings {
        classic_opt_out: true,
        preferred_mode: "off".to_string(),
    };

    assert!(should_auto_enable_classic(
        false,
        prod,
        &default_settings,
        false,
        false
    ));
    assert!(!should_auto_enable_classic(
        true,
        prod,
        &default_settings,
        false,
        false
    ));
    assert!(!should_auto_enable_classic(
        false,
        dev,
        &default_settings,
        false,
        false
    ));
    assert!(!should_auto_enable_classic(
        false, prod, &opted_out, false, false
    ));
    assert!(!should_auto_enable_classic(
        false,
        prod,
        &win11_settings,
        false,
        false
    ));
    assert!(!should_auto_enable_classic(
        false,
        prod,
        &default_settings,
        true,
        false
    ));
    assert!(!should_auto_enable_classic(
        false,
        prod,
        &default_settings,
        false,
        true
    ));
}

#[test]
fn test_should_auto_enable_classic_skips_portable_directory() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("portable.ini"), "[Settings]\n").unwrap();
    let portable_exe = dir.path().join("FolderPainter.exe");
    assert!(!should_auto_enable_classic(
        false,
        &portable_exe,
        &ContextMenuSettings::default(),
        false,
        false
    ));
}

#[test]
fn test_should_refresh_active_menu_blocks_dev_builds_even_when_manifest_exists() {
    let prod = Path::new(r"C:\Program Files\FolderPainter\FolderPainter.exe");
    let dev = Path::new(r"D:\Repo\src-tauri\target\debug\folderpainter.exe");

    assert!(should_refresh_active_menu(false, prod, true, false));
    assert!(should_refresh_active_menu(false, prod, false, true));
    assert!(!should_refresh_active_menu(false, prod, false, false));
    assert!(!should_refresh_active_menu(true, prod, true, true));
    assert!(!should_refresh_active_menu(false, dev, true, true));
}

#[test]
fn test_provision_context_menu_can_defer_pruning_until_activation_succeeds() {
    let temp_dir = std::env::temp_dir().join(format!(
        "fp_ctx_defer_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let res_dir = temp_dir.join("resources");
    let ctx_res = res_dir.join("context_menu");
    fs::create_dir_all(ctx_res.join("Assets")).unwrap();
    fs::write(ctx_res.join(SHELL_EXT_DLL_NAME), b"dll").unwrap();
    fs::write(ctx_res.join("AppxManifest.xml"), b"<Package/>").unwrap();
    fs::write(ctx_res.join("Assets").join("StoreLogo.png"), b"png").unwrap();

    let base_dir = temp_dir.join("context_menu");
    let stale_pkg = base_dir.join("pkg").join("0.2.3");
    fs::create_dir_all(&stale_pkg).unwrap();
    fs::write(stale_pkg.join(SHELL_EXT_DLL_NAME), b"old").unwrap();

    let fake_exe = temp_dir.join("FolderPainter.exe");
    let _manifest = provision_context_menu_files_with_prune(
        &base_dir,
        &fake_exe,
        Some(&res_dir),
        "0.2.5",
        false,
    )
    .expect("should provision without pruning");

    assert!(
        base_dir
            .join("pkg")
            .join("0.2.5")
            .join(SHELL_EXT_DLL_NAME)
            .exists()
    );
    assert!(
        stale_pkg.exists(),
        "Deferred pruning must preserve old pkg until activation succeeds"
    );

    prune_old_staged_packages(&base_dir.join("pkg"), "0.2.5");
    assert!(!stale_pkg.exists());

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_resolve_context_menu_bundle_dir_prefers_isolated_bundle() {
    let temp_dir = std::env::temp_dir().join(format!(
        "fp_ctx_res_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let legacy = temp_dir.join("context_menu");
    let isolated = temp_dir.join("context_menu_bundle");
    fs::create_dir_all(&legacy).unwrap();
    assert_eq!(resolve_context_menu_bundle_dir(&temp_dir), Some(legacy));

    fs::create_dir_all(&isolated).unwrap();
    assert_eq!(resolve_context_menu_bundle_dir(&temp_dir), Some(isolated));

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_is_same_or_descendant_path_guards_against_self_recursion() {
    let root = Path::new(r"C:\Users\Test\AppData\Local\FolderPainter\context_menu");
    let pkg_entry = root.join("pkg");
    let nested_dst = pkg_entry.join("0.2.4");
    let assets = root.join("Assets");

    assert!(is_same_or_descendant_path(&pkg_entry, &nested_dst));
    assert!(is_same_or_descendant_path(&nested_dst, &nested_dst));
    assert!(!is_same_or_descendant_path(&assets, &nested_dst));
}

#[test]
fn test_pinned_library_icons_included_in_menu_and_cleaned_up_when_unpinned() {
    let tmp = tempfile::tempdir().unwrap();
    let base_dir = tmp.path().join("ctx");
    let fake_exe = tmp.path().join("FolderPainter.exe");
    fs::write(&fake_exe, b"exe").unwrap();

    let src_ico = tmp.path().join("pinned_one.ico");
    fs::write(&src_ico, b"\x00\x00\x01\x00\x01\x00demo").unwrap();

    let pins = vec![PinnedMenuIcon {
        id: "uuid-pin-1".to_string(),
        display_name: "Star Icon".to_string(),
        ico_path: src_ico,
    }];
    let manifest =
        provision_context_menu_files_with_pins(&base_dir, &fake_exe, None, "0.3.0", false, &pins)
            .unwrap();

    let pinned_item = manifest
        .items
        .iter()
        .find(|i| i.id == "lib_uuid-pin-1")
        .expect("manifest should include pinned library item");
    assert_eq!(pinned_item.title, "Star Icon");
    assert!(Path::new(&pinned_item.ico_path).is_file());

    // Re-provisioning with empty pins cleans up stale lib_*.ico file
    let manifest_after =
        provision_context_menu_files_with_pins(&base_dir, &fake_exe, None, "0.3.0", false, &[])
            .unwrap();
    assert!(
        !manifest_after
            .items
            .iter()
            .any(|i| i.id == "lib_uuid-pin-1")
    );
    assert!(!Path::new(&pinned_item.ico_path).exists());
}

#[test]
fn test_v2_manifest_from_config_sections_custom_labels_sync_and_missing_assets() {
    use crate::storage::library::{ContextMenuConfig, ContextMenuSectionConfig, LibraryIconView};

    let tmp = tempfile::tempdir().unwrap();
    let base_dir = tmp.path().join("ctx");
    let fake_exe = tmp.path().join("FolderPainter.exe");
    fs::write(&fake_exe, b"exe").unwrap();

    let pin_ok = tmp.path().join("pin_ok.ico");
    let fav_ok = tmp.path().join("fav_ok.ico");
    let recent_ok = tmp.path().join("recent_ok.ico");
    fs::write(&pin_ok, b"\x00\x00\x01\x00\x01\x00p").unwrap();
    fs::write(&fav_ok, b"\x00\x00\x01\x00\x01\x00f").unwrap();
    fs::write(&recent_ok, b"\x00\x00\x01\x00\x01\x00r").unwrap();

    let library_icons = vec![
        LibraryIconView {
            id: "pin-1".into(),
            asset_id: "a1".into(),
            display_name: "Original Pin Name".into(),
            source_type: "imported_ico".into(),
            provider_id: "local-library".into(),
            attribution: None,
            is_favorite: true, // Also favorite: must appear once under Pinned, not duplicated under Favorites!
            pinned_order: Some(1),
            preview_data_url: None,
            file_path: pin_ok.to_string_lossy().into_owned(),
            file_exists: true,
            sha256: "h1".into(),
            byte_size: 16,
            variant_count: 1,
            max_dimension: 16,
            preserved_original_ico: true,
            is_legacy_preserved: false,
            source_format: "ico".into(),
            use_count: 0,
            last_used_at: None,
            created_at: 1,
            updated_at: 1,
            collection_ids: Vec::new(),
            design_json: None,
        },
        LibraryIconView {
            id: "pin-missing".into(),
            asset_id: "a2".into(),
            display_name: "Deleted File".into(),
            source_type: "imported_ico".into(),
            provider_id: "local-library".into(),
            attribution: None,
            is_favorite: false,
            pinned_order: Some(2),
            preview_data_url: None,
            file_path: tmp.path().join("gone.ico").to_string_lossy().into_owned(),
            file_exists: false,
            sha256: "h2".into(),
            byte_size: 16,
            variant_count: 1,
            max_dimension: 16,
            preserved_original_ico: true,
            is_legacy_preserved: false,
            source_format: "ico".into(),
            use_count: 0,
            last_used_at: None,
            created_at: 2,
            updated_at: 2,
            collection_ids: Vec::new(),
            design_json: None,
        },
        LibraryIconView {
            id: "fav-2".into(),
            asset_id: "a3".into(),
            display_name: "Synced Star".into(),
            source_type: "imported_ico".into(),
            provider_id: "local-library".into(),
            attribution: None,
            is_favorite: true,
            pinned_order: None,
            preview_data_url: None,
            file_path: fav_ok.to_string_lossy().into_owned(),
            file_exists: true,
            sha256: "h3".into(),
            byte_size: 16,
            variant_count: 1,
            max_dimension: 16,
            preserved_original_ico: true,
            is_legacy_preserved: false,
            source_format: "ico".into(),
            use_count: 0,
            last_used_at: None,
            created_at: 3,
            updated_at: 3,
            collection_ids: Vec::new(),
            design_json: None,
        },
        LibraryIconView {
            id: "rec-3".into(),
            asset_id: "a4".into(),
            display_name: "Recent Gem".into(),
            source_type: "imported_ico".into(),
            provider_id: "local-library".into(),
            attribution: None,
            is_favorite: false,
            pinned_order: None,
            preview_data_url: None,
            file_path: recent_ok.to_string_lossy().into_owned(),
            file_exists: true,
            sha256: "h4".into(),
            byte_size: 16,
            variant_count: 1,
            max_dimension: 16,
            preserved_original_ico: true,
            is_legacy_preserved: false,
            source_format: "ico".into(),
            use_count: 4,
            last_used_at: Some(999),
            created_at: 4,
            updated_at: 4,
            collection_ids: Vec::new(),
            design_json: None,
        },
    ];

    let mut custom_titles = std::collections::HashMap::new();
    custom_titles.insert("pin-1".into(), "Custom Shortcut Label".into());
    let cfg = ContextMenuConfig {
        menu_title: "Custom Studio Menu".to_string(),
        section_order: vec![
            ContextMenuSectionConfig {
                id: "actions".into(),
                enabled: true,
                label: "Actions".into(),
            },
            ContextMenuSectionConfig {
                id: "pinned".into(),
                enabled: true,
                label: "Pinned".into(),
            },
            ContextMenuSectionConfig {
                id: "favorites".into(),
                enabled: true,
                label: "Favorites".into(),
            },
            ContextMenuSectionConfig {
                id: "recent".into(),
                enabled: true,
                label: "Recent".into(),
            },
            ContextMenuSectionConfig {
                id: "presets".into(),
                enabled: true,
                label: "Presets".into(),
            },
        ],
        sync_favorites_to_menu: true,
        enabled_presets: vec!["cobalt_blue".into(), "crimson_red".into()],
        custom_pin_titles: custom_titles,
        ..Default::default()
    };

    let manifest = build_manifest_with_config(
        &base_dir,
        &fake_exe,
        None,
        "0.3.1",
        false,
        &cfg,
        &library_icons,
    )
    .unwrap();

    assert_eq!(manifest.version, 2);
    assert_eq!(manifest.title, "Custom Studio Menu");
    // Actions section came first
    assert_eq!(
        manifest.items[0].action_kind,
        MenuActionKind::RestoreDefault
    );
    assert!(
        manifest
            .items
            .iter()
            .any(|i| i.action_kind == MenuActionKind::ImportIcon)
    );
    // Custom label honored; missing pin excluded; no duplicate of pin-1 under favorites
    let custom_pins: Vec<_> = manifest
        .items
        .iter()
        .filter(|i| i.action_kind == MenuActionKind::ApplySavedIcon)
        .collect();
    assert_eq!(custom_pins.len(), 3); // pin-1, fav-2, rec-3
    assert_eq!(custom_pins[0].title, "Custom Shortcut Label");
    assert_eq!(custom_pins[1].target_id.as_deref(), Some("fav-2"));
    assert_eq!(custom_pins[2].target_id.as_deref(), Some("rec-3"));
    assert!(
        !manifest
            .items
            .iter()
            .any(|i| i.target_id.as_deref() == Some("pin-missing"))
    );

    let presets: Vec<_> = manifest
        .items
        .iter()
        .filter(|i| i.action_kind == MenuActionKind::ApplyPreset)
        .collect();
    assert_eq!(presets.len(), 2);
    assert_eq!(presets[0].id, "cobalt_blue");
    assert_eq!(presets[1].id, "crimson_red");

    #[cfg(windows)]
    {
        let unique_base = format!(
            r"Software\Classes\FolderPainterTest_V2_{}",
            std::process::id()
        );
        write_classic_registry_under(&unique_base, &manifest).unwrap();
        assert!(check_classic_registry_under(&unique_base));

        // Verify Classic verbs expose MultiSelectModel = "Player" for multi-folder selection
        let parent_sub = format!(r"{}\Directory\shell\FolderPainter", unique_base);
        let subkey_w = HSTRING::from(parent_sub.as_str());
        let mut hkey = HKEY::default();
        assert_eq!(
            unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &subkey_w, None, KEY_READ, &mut hkey) },
            ERROR_SUCCESS
        );
        let name_w = HSTRING::from("MultiSelectModel");
        let mut buf = [0u8; 64];
        let mut len = buf.len() as u32;
        let status = unsafe {
            RegQueryValueExW(
                hkey,
                &name_w,
                None,
                None,
                Some(buf.as_mut_ptr()),
                Some(&mut len),
            )
        };
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        assert_eq!(
            status, ERROR_SUCCESS,
            "Classic FolderPainter parent verb must write MultiSelectModel"
        );
        let u16s: Vec<u16> = buf[..len as usize]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|&v| v != 0)
            .collect();
        assert_eq!(String::from_utf16_lossy(&u16s), "Player");

        remove_classic_registry_under(&unique_base).unwrap();
        assert!(!check_classic_registry_under(&unique_base));
    }

    // Verify stale icon assets are refreshed when package version changes
    let icons_dir = base_dir.join("icons");
    fs::write(icons_dir.join("app.ico"), b"stale_app_ico_bytes").unwrap();
    fs::write(icons_dir.join("restore.ico"), b"stale_restore_ico_bytes").unwrap();
    let cfg2 = ContextMenuConfig {
        menu_title: "Custom Studio Menu".to_string(),
        ..Default::default()
    };
    let _ = build_manifest_with_config(
        &base_dir,
        &fake_exe,
        None,
        "0.3.2",
        false,
        &cfg2,
        &library_icons,
    )
    .unwrap();
    assert_ne!(
        fs::read(icons_dir.join("app.ico")).unwrap(),
        b"stale_app_ico_bytes",
        "app.ico should refresh when app version changes"
    );
    assert!(has_package_prefix_in_names(
        &["FolderPainterContextMenu_0.2.5.0_x64__abc".to_string()],
        MSIX_PACKAGE_NAME
    ));
    assert!(!has_package_prefix_in_names(
        &["OtherPackage_1.0.0.0_x64__xyz".to_string()],
        MSIX_PACKAGE_NAME
    ));
}

#[cfg(windows)]
#[test]
fn test_build_manifest_with_config_succeeds_when_staged_shell_ext_dll_is_locked() {
    use std::os::windows::fs::OpenOptionsExt;

    let tmp = tempfile::tempdir().unwrap();
    let base_dir = tmp.path().join("ctx");
    let res_dir = tmp.path().join("res");
    let bundle_dir = res_dir.join("context_menu_bundle");
    fs::create_dir_all(&bundle_dir).unwrap();
    fs::write(bundle_dir.join(SHELL_EXT_DLL_NAME), b"dll_v1").unwrap();
    fs::write(bundle_dir.join("AppxManifest.xml"), b"<Package/>").unwrap();

    let target_pkg = base_dir.join("pkg").join("0.2.5");
    fs::create_dir_all(&target_pkg).unwrap();
    let staged_dll = target_pkg.join(SHELL_EXT_DLL_NAME);
    fs::write(&staged_dll, b"dll_v0_loaded_by_explorer").unwrap();

    // Simulate Windows Explorer holding an exclusive open handle to the staged COM DLL
    let _lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(0)
        .open(&staged_dll)
        .unwrap();

    let fake_exe = tmp.path().join("FolderPainter.exe");
    fs::write(&fake_exe, b"exe").unwrap();

    let cfg = ContextMenuConfig {
        menu_title: "My Custom Menu".to_string(),
        ..Default::default()
    };

    let manifest = build_manifest_with_config(
        &base_dir,
        &fake_exe,
        Some(&res_dir),
        "0.2.5",
        false,
        &cfg,
        &[],
    )
    .unwrap();
    assert_eq!(manifest.title, "My Custom Menu");
    assert!(base_dir.join("menu.json").is_file());
}

#[cfg(windows)]
#[test]
fn test_copy_dir_recursive_skips_identical_locked_shell_ext_dll() {
    use std::os::windows::fs::OpenOptionsExt;

    let tmp = tempfile::tempdir().unwrap();
    let src_dir = tmp.path().join("src");
    let dst_dir = tmp.path().join("dst");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&dst_dir).unwrap();

    let dll_bytes = b"identical_com_server_payload";
    fs::write(src_dir.join(SHELL_EXT_DLL_NAME), dll_bytes).unwrap();
    fs::write(src_dir.join("AppxManifest.xml"), b"<Package v='2'/>").unwrap();
    fs::write(dst_dir.join(SHELL_EXT_DLL_NAME), dll_bytes).unwrap();
    fs::write(dst_dir.join("AppxManifest.xml"), b"<Package v='1'/>").unwrap();

    // Simulate LoadLibrary / Explorer holding read access (deny write, allow read).
    let _mapped_handle = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(dst_dir.join(SHELL_EXT_DLL_NAME))
        .unwrap();

    copy_dir_recursive(&src_dir, &dst_dir).unwrap();
    assert_eq!(
        fs::read(dst_dir.join("AppxManifest.xml")).unwrap(),
        b"<Package v='2'/>"
    );
}

#[cfg(windows)]
#[test]
fn test_copy_dir_recursive_reports_actionable_error_when_modified_dll_is_locked() {
    use std::os::windows::fs::OpenOptionsExt;

    let tmp = tempfile::tempdir().unwrap();
    let src_dir = tmp.path().join("src");
    let dst_dir = tmp.path().join("dst");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&dst_dir).unwrap();

    fs::write(src_dir.join(SHELL_EXT_DLL_NAME), b"new_dll_payload").unwrap();
    fs::write(dst_dir.join(SHELL_EXT_DLL_NAME), b"old_dll_payload").unwrap();

    let _mapped_handle = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(dst_dir.join(SHELL_EXT_DLL_NAME))
        .unwrap();

    let err = copy_dir_recursive(&src_dir, &dst_dir).unwrap_err();
    assert!(err.contains("Windows Explorer"));
    assert!(err.contains("os error 32"));
}
