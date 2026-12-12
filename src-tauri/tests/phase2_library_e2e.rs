use folderpainter_lib::cli::{CliAction, execute_headless_action_with_store};
use folderpainter_lib::commands::context_menu::{
    pinned_menu_icons_from_store, provision_context_menu_files_with_pins,
};
use folderpainter_lib::commands::folder_icon::get_current_icon;
use folderpainter_lib::commands::icon_import::{BulkImportOptions, execute_bulk_import_with_store};
use folderpainter_lib::commands::providers::{
    browse_catalog_with_store, clear_disposable_cache_with_paths, discover_legacy_icons_with_store,
    import_legacy_icons_with_store, save_catalog_item_to_library,
};
use folderpainter_lib::commands::undo::{
    execute_redo_with_store, execute_tracked_apply_portable_with_store,
    execute_tracked_apply_with_store, execute_tracked_restore_with_store,
    execute_undo_op_with_store,
};
use folderpainter_lib::shell::desktop_ini;
use folderpainter_lib::storage::db::StorageStore;
use folderpainter_lib::storage::library::LibraryQuery;
use folderpainter_lib::storage::paths::AppPaths;
use image::{Rgba, RgbaImage};
use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use tempfile::tempdir;

#[test]
fn test_phase2_full_local_first_library_portable_pinning_cli_and_migration_e2e() {
    let tmp = tempdir().unwrap();
    let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
    let store = StorageStore::open(paths.clone()).unwrap();

    // 1. Offline catalog works out-of-the-box using MIT presets with FolderIco blocked
    let settings = store.get_library_settings().unwrap();
    assert!(settings.disable_all_online_providers);
    let catalog = browse_catalog_with_store(&store, None, None, None).unwrap();
    assert!(!catalog.items.is_empty());

    // 2. Bulk directory import with subfolder->collection mapping + deletion of original sources
    let src_dir = tmp.path().join("UserDownloads");
    let games_dir = src_dir.join("Games");
    fs::create_dir_all(&games_dir).unwrap();
    let src_png = games_dir.join("arcade.png");
    RgbaImage::from_pixel(48, 48, Rgba([240, 80, 30, 255]))
        .save_with_format(&src_png, image::ImageFormat::Png)
        .unwrap();

    let import_report = execute_bulk_import_with_store(
        &store,
        &BulkImportOptions {
            paths: vec![src_dir.to_string_lossy().into_owned()],
            recursive: true,
            preserve_folder_collections: true,
            target_collection_id: None,
            skip_duplicates: true,
        },
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    assert_eq!(import_report.imported_count, 1);
    assert_eq!(import_report.created_collections, vec!["Games".to_string()]);
    let imported_id = import_report.items[0].icon_id.clone().unwrap();

    // Original file deletion must NOT break durable library asset
    fs::remove_dir_all(&src_dir).unwrap();
    let icon_rec = store.get_library_icon(&imported_id).unwrap().unwrap();
    assert!(Path::new(&icon_rec.file_path).is_file());

    // 3. Assign same icon to a second collection without duplicating physical file on disk
    let work_col = store.create_collection("Workspaces", None).unwrap();
    store
        .add_icons_to_collection(std::slice::from_ref(&imported_id), &work_col.id)
        .unwrap();
    let multi = store.get_library_icon(&imported_id).unwrap().unwrap();
    assert_eq!(multi.collection_ids.len(), 2);

    // Deleting a collection does not delete the icon or file
    store.delete_collection(&work_col.id).unwrap();
    assert!(store.get_library_icon(&imported_id).unwrap().is_some());
    assert!(Path::new(&icon_rec.file_path).is_file());

    // 4. Pin custom icon to Explorer context menu independently from Favorites, apply via CLI
    store.set_icon_pinned(&imported_id, true).unwrap();
    let ctx_dir = tmp.path().join("ctx");
    let fake_exe = tmp.path().join("FolderPainter.exe");
    fs::write(&fake_exe, b"exe").unwrap();
    let pins = pinned_menu_icons_from_store(&store);
    assert_eq!(pins.len(), 1);
    let manifest =
        provision_context_menu_files_with_pins(&ctx_dir, &fake_exe, None, "0.3.0", false, &pins)
            .unwrap();
    let menu_item_id = manifest
        .items
        .iter()
        .find(|i| i.id == format!("lib_{imported_id}"))
        .expect("pinned icon should appear in context menu manifest")
        .id
        .clone();

    let cli_folder = tmp.path().join("CliFolder");
    fs::create_dir_all(&cli_folder).unwrap();
    assert!(
        execute_headless_action_with_store(
            &CliAction::ContextApply {
                preset_id: menu_item_id,
                folders: vec![cli_folder.to_string_lossy().into_owned()],
            },
            &store
        )
        .unwrap()
    );
    assert!(
        get_current_icon(cli_folder.to_string_lossy().into_owned())
            .unwrap()
            .is_some()
    );
    let after_cli = store.get_library_icon(&imported_id).unwrap().unwrap();
    assert_eq!(after_cli.use_count, 1);
    assert!(!after_cli.is_favorite);

    // 5. Save built-in preset to library and apply in Portable Mode
    let first_preset_id = catalog.items[0].id.clone();
    let saved_preset =
        save_catalog_item_to_library(&store, "builtin-presets", &first_preset_id, None, None)
            .unwrap();
    let portable_dir = tmp.path().join("PortableFolder");
    fs::create_dir_all(&portable_dir).unwrap();
    let apply_p = execute_tracked_apply_portable_with_store(
        &store,
        &portable_dir,
        &saved_preset.icon.file_path,
        false,
        true,
        &AtomicBool::new(false),
        |_| Ok(()),
        |_, _, _| {},
    )
    .unwrap();
    assert_eq!(apply_p.status, "completed");
    assert!(portable_dir.join(".folderpainter.ico").is_file());
    assert_eq!(
        desktop_ini::read_icon_resource(&portable_dir).unwrap(),
        Some(".folderpainter.ico".to_string())
    );

    // Undo/Redo & Restore in portable mode keep folder clean and consistent
    assert_eq!(
        execute_undo_op_with_store(&store, None, false)
            .unwrap()
            .status,
        "completed"
    );
    assert!(!portable_dir.join(".folderpainter.ico").exists());
    assert_eq!(
        execute_redo_with_store(&store, false).unwrap().status,
        "completed"
    );
    assert!(portable_dir.join(".folderpainter.ico").is_file());
    assert_eq!(
        execute_tracked_restore_with_store(
            &store,
            &portable_dir,
            false,
            &AtomicBool::new(false),
            |_| Ok(()),
            |_, _, _| {}
        )
        .unwrap()
        .status,
        "completed"
    );
    assert!(!portable_dir.join(".folderpainter.ico").exists());

    // 6. Clearing disposable cache preserves durable assets & applied CLI folder
    fs::create_dir_all(paths.cache_dir()).unwrap();
    let temp_cache = paths.cache_dir().join("catalog.json");
    fs::write(&temp_cache, b"{}").unwrap();
    let cache_res = clear_disposable_cache_with_paths(&paths).unwrap();
    assert!(cache_res.removed_files >= 1);
    assert!(Path::new(&icon_rec.file_path).is_file());

    // 7. History-referenced asset cannot be purged even if metadata removed with purge=true
    let del_res = store
        .delete_library_icons(std::slice::from_ref(&imported_id), true)
        .unwrap();
    assert_eq!(del_res.deleted_metadata_count, 1);
    assert_eq!(del_res.purged_files_count, 0);
    assert!(Path::new(&icon_rec.file_path).is_file());

    // 8. Legacy icon discovery & non-destructive migration keeps original paths intact
    fs::create_dir_all(paths.legacy_icons_dir()).unwrap();
    let legacy_path = paths.legacy_icons_dir().join("legacy_amber.ico");
    let preset_ico_bytes = fs::read(&saved_preset.icon.file_path).unwrap();
    let mut distinct_bytes = preset_ico_bytes.clone();
    if let Some(last) = distinct_bytes.last_mut() {
        *last ^= 0x01;
    }
    // Use valid distinct 256px RGBA multi-res ICO instead of flipping random PNG/DIB CRC
    let distinct_ico =
        folderpainter_lib::commands::color_icons::build_preset_ico_bytes(25.0, 0.9, 0.5).unwrap();
    fs::write(&legacy_path, &distinct_ico).unwrap();

    let leg_folder = tmp.path().join("LegacyCustomized");
    fs::create_dir_all(&leg_folder).unwrap();
    execute_tracked_apply_with_store(
        &store,
        &leg_folder,
        legacy_path.to_str().unwrap(),
        false,
        &AtomicBool::new(false),
        |_| Ok(()),
        |_, _, _| {},
    )
    .unwrap();

    let disc = discover_legacy_icons_with_store(&store).unwrap();
    assert!(disc.eligible_new_count >= 1);
    let imp = import_legacy_icons_with_store(&store, None).unwrap();
    assert!(imp.imported_count >= 1);
    assert!(legacy_path.is_file());

    let all = store.query_library_icons(&LibraryQuery::default()).unwrap();
    assert!(
        all.iter()
            .any(|i| i.file_path == legacy_path.to_string_lossy() && i.is_legacy_preserved)
    );
}
