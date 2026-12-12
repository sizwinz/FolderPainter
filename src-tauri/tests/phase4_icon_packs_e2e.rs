use folderpainter_lib::cli::{execute_cli_with_store, parse_cli_args};
use folderpainter_lib::commands::color_icons::encode_multi_res_ico;
use folderpainter_lib::commands::folder_icon::get_current_icon;
use folderpainter_lib::commands::packs::{
    PackAuthor, PackCollectionSpec, PackExportOptions, PackIconEntry, PackInstallOptions,
    PackLicense, PackManifest, detach_pack_icon_with_store, export_pack_with_store,
    inspect_export_with_store, install_pack_bytes_with_store, list_installed_packs_with_store,
    preview_pack_file_with_store, set_pack_state_with_store, uninstall_pack_with_store,
};
use folderpainter_lib::commands::providers::save_catalog_item_to_library;
use folderpainter_lib::commands::undo::execute_tracked_apply_with_store;
use folderpainter_lib::storage::db::StorageStore;
use folderpainter_lib::storage::library::{LibraryQuery, SaveIconInput, sha256_hex};
use folderpainter_lib::storage::paths::AppPaths;
use image::{Rgba, RgbaImage};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use tempfile::tempdir;
use zip::CompressionMethod;
use zip::write::{SimpleFileOptions, ZipWriter};

fn make_256_ico(r: u8, g: u8, b: u8) -> Vec<u8> {
    let img = RgbaImage::from_pixel(256, 256, Rgba([r, g, b, 255]));
    encode_multi_res_ico(&img).unwrap()
}

#[test]
fn test_docs_example_pack_and_community_index_match_real_validator() {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf();
    let examples_dir = repo_root.join("docs").join("examples");
    let pack_path = examples_dir.join("developer-essentials.folderpack");
    let unpacked_manifest = examples_dir
        .join("developer-essentials")
        .join("manifest.json");
    let unpacked_license = examples_dir.join("developer-essentials").join("LICENSE");
    let example_index = examples_dir.join("community-index.example.json");

    assert!(pack_path.is_file(), "missing checked-in example pack");
    assert!(unpacked_manifest.is_file(), "missing example manifest.json");
    assert!(unpacked_license.is_file(), "missing example LICENSE");
    assert!(example_index.is_file(), "missing example community index");

    let tmp = tempdir().unwrap();
    let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
    let store = StorageStore::open(paths).unwrap();

    // Validate checked-in .folderpack cleanly via public CLI validator
    let val_out = execute_cli_with_store(
        &parse_cli_args([
            "folderpainter-cli.exe",
            "--validate-pack",
            pack_path.to_str().unwrap(),
            "--json",
        ]),
        &store,
    );
    assert_eq!(val_out.exit_code, 0, "stderr: {}", val_out.stderr);
    let preview = preview_pack_file_with_store(&store, &pack_path).unwrap();
    assert!(preview.valid);
    assert_eq!(preview.icon_count, 6);

    let disk_manifest: PackManifest =
        serde_json::from_str(&fs::read_to_string(&unpacked_manifest).unwrap()).unwrap();
    assert_eq!(disk_manifest, preview.manifest);

    let pack_sha = sha256_hex(&fs::read(&pack_path).unwrap());
    let index_json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&example_index).unwrap()).unwrap();
    assert_eq!(index_json["catalog_version"], "1.0");
    assert_eq!(index_json["packs"][0]["sha256"], pack_sha);
}

#[test]
fn test_phase4_export_import_upgrade_detach_cancel_and_uninstall_preserve_applied_folders() {
    let tmp = tempdir().unwrap();
    let paths_src =
        AppPaths::with_roots(tmp.path().join("src_data"), tmp.path().join("src_legacy"));
    let store_src = StorageStore::open(paths_src).unwrap();

    // Seed workspace A with one MIT preset + one personal imported icon inside a collection
    save_catalog_item_to_library(
        &store_src,
        "builtin-presets",
        "emerald_green",
        None,
        Some("Green Folder".to_string()),
    )
    .unwrap();
    store_src
        .save_icon_to_library(SaveIconInput {
            display_name: "Personal Emblem".to_string(),
            ico_bytes: make_256_ico(70, 90, 210),
            legacy_preserved_path: None,
            source_type: "imported_ico".to_string(),
            provider_id: "local-library".to_string(),
            source_sha256: None,
            original_filename: Some("emblem.ico".to_string()),
            attribution: None,
            preview_data_url: None,
            variant_count: 4,
            max_dimension: 256,
            preserved_original_ico: true,
            source_format: "ico".to_string(),
            collection_id: None,
            skip_if_duplicate: false,
            design_json: None,
        })
        .unwrap();

    let col = store_src
        .create_collection("Studio Bundle", Some("Clean bundle"))
        .unwrap();
    let all_src = store_src
        .query_library_icons(&LibraryQuery::default())
        .unwrap();
    let ids_src: Vec<String> = all_src.iter().map(|i| i.id.clone()).collect();
    store_src
        .add_icons_to_collection(&ids_src, &col.id)
        .unwrap();

    let inspect = inspect_export_with_store(&store_src, Some(&col.id), &[], false).unwrap();
    assert!(inspect.requires_license_acknowledgment);

    let exported_path = tmp.path().join("studio-bundle-1.0.0.folderpack");
    let export_report = export_pack_with_store(
        &store_src,
        &PackExportOptions {
            collection_id: Some(col.id),
            icon_ids: Vec::new(),
            include_entire_library: false,
            output_path: exported_path.to_string_lossy().into_owned(),
            pack_id: "studio-bundle".to_string(),
            name: "Studio Bundle".to_string(),
            description: "Exported Studio Bundle".to_string(),
            version: "1.0.0".to_string(),
            author_name: "Creator".to_string(),
            author_url: Some("https://example.org".to_string()),
            license_id: "MIT".to_string(),
            attribution: "MIT Creator".to_string(),
            homepage: None,
            tags: vec!["studio".to_string()],
            acknowledge_license_responsibility: true,
        },
    )
    .unwrap();
    assert_eq!(export_report.icon_count, 2);

    // Target installation B tests cancellation rollback, install, folder apply, upgrade, detach, uninstall
    let paths_dst =
        AppPaths::with_roots(tmp.path().join("dst_data"), tmp.path().join("dst_legacy"));
    let store_dst = StorageStore::open(paths_dst).unwrap();
    let archive_v1 = fs::read(&exported_path).unwrap();

    // Simulate cancel inside progress callback: rollback must leave 0 packs and 0 orphan asset files
    let dst_clean = tempdir().unwrap();
    let clean_paths = AppPaths::with_roots(
        dst_clean.path().join("data"),
        dst_clean.path().join("legacy"),
    );
    let clean_store = StorageStore::open(clean_paths.clone()).unwrap();
    let mid_cancel = AtomicBool::new(false);
    let cancel_report = install_pack_bytes_with_store(
        &clean_store,
        &archive_v1,
        &PackInstallOptions {
            archive_path: exported_path.to_string_lossy().into_owned(),
            destination_mode: "pack_collections".to_string(),
            target_collection_id: None,
            conflict_strategy: "update".to_string(),
            skip_duplicates: false,
            mark_favorites: false,
        },
        "file_import",
        None,
        false,
        &mid_cancel,
        |processed, _, _| {
            if processed >= 1 {
                mid_cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        },
    )
    .unwrap();
    assert_eq!(cancel_report.status, "cancelled");
    assert!(
        list_installed_packs_with_store(&clean_store)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        fs::read_dir(clean_paths.library_assets_dir())
            .unwrap()
            .count(),
        0,
        "cancelled pack install must clean up uncommitted physical files"
    );

    // Full install of v1.0.0 into store_dst
    let installed_v1 = install_pack_bytes_with_store(
        &store_dst,
        &archive_v1,
        &PackInstallOptions {
            archive_path: exported_path.to_string_lossy().into_owned(),
            destination_mode: "pack_collections".to_string(),
            target_collection_id: None,
            conflict_strategy: "update".to_string(),
            skip_duplicates: false,
            mark_favorites: false,
        },
        "file_import",
        None,
        false,
        &AtomicBool::new(false),
        |_, _, _| {},
    )
    .unwrap();
    assert_eq!(installed_v1.status, "installed");
    assert_eq!(installed_v1.imported_count, 2);

    // Apply first icon to real Windows folder & mark second icon favorite + detached
    let icons_dst = store_dst
        .query_library_icons(&LibraryQuery::default())
        .unwrap();
    let applied_folder = tmp.path().join("UserAppliedDir");
    fs::create_dir_all(&applied_folder).unwrap();
    execute_tracked_apply_with_store(
        &store_dst,
        &applied_folder,
        &icons_dst[0].file_path,
        false,
        &AtomicBool::new(false),
        |_| Ok(()),
        |_, _, _| {},
    )
    .unwrap();
    assert!(
        get_current_icon(applied_folder.to_string_lossy().into_owned())
            .unwrap()
            .is_some()
    );

    detach_pack_icon_with_store(&store_dst, &icons_dst[1].id).unwrap();

    // Build v2.0.0 upgrade package (with updated icon asset + new third icon)
    let preview_v1 = preview_pack_file_with_store(&store_dst, &exported_path).unwrap();
    let ico_updated = make_256_ico(250, 180, 30);
    let ico_new = make_256_ico(30, 210, 220);
    let v2_bytes = {
        let mut cursor = std::io::Cursor::new(Vec::new());
        {
            let mut zw = ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            let v2_manifest = PackManifest {
                format_version: "1.0".to_string(),
                id: "studio-bundle".to_string(),
                name: "Studio Bundle".to_string(),
                description: "Updated Studio Bundle".to_string(),
                version: "2.0.0".to_string(),
                author: PackAuthor {
                    name: "Creator".to_string(),
                    url: Some("https://example.org".to_string()),
                    email: None,
                },
                license: PackLicense {
                    id: "MIT".to_string(),
                    text_file: Some("LICENSE".to_string()),
                    attribution: "MIT Creator".to_string(),
                },
                homepage: None,
                preview: None,
                tags: vec!["studio".to_string()],
                collections: vec![PackCollectionSpec {
                    id: "studio-bundle".to_string(),
                    name: "Studio Bundle".to_string(),
                    description: None,
                }],
                icons: vec![
                    PackIconEntry {
                        id: preview_v1.manifest.icons[0].id.clone(),
                        name: preview_v1.manifest.icons[0].name.clone(),
                        path: "icons/updated.ico".to_string(),
                        sha256: sha256_hex(&ico_updated),
                        collection_ids: vec!["studio-bundle".to_string()],
                        tags: Vec::new(),
                        license: None,
                        attribution: None,
                        preview: None,
                    },
                    PackIconEntry {
                        id: preview_v1.manifest.icons[1].id.clone(),
                        name: preview_v1.manifest.icons[1].name.clone(),
                        path: "icons/detached_target.ico".to_string(),
                        sha256: sha256_hex(&ico_updated),
                        collection_ids: vec!["studio-bundle".to_string()],
                        tags: Vec::new(),
                        license: None,
                        attribution: None,
                        preview: None,
                    },
                    PackIconEntry {
                        id: "extra-cyan".to_string(),
                        name: "Extra Cyan".to_string(),
                        path: "icons/extra.ico".to_string(),
                        sha256: sha256_hex(&ico_new),
                        collection_ids: vec!["studio-bundle".to_string()],
                        tags: Vec::new(),
                        license: None,
                        attribution: None,
                        preview: None,
                    },
                ],
            };
            zw.start_file("manifest.json", opts).unwrap();
            zw.write_all(&serde_json::to_vec_pretty(&v2_manifest).unwrap())
                .unwrap();
            zw.start_file("LICENSE", opts).unwrap();
            zw.write_all(b"MIT Creator").unwrap();
            zw.start_file("icons/updated.ico", opts).unwrap();
            zw.write_all(&ico_updated).unwrap();
            zw.start_file("icons/detached_target.ico", opts).unwrap();
            zw.write_all(&ico_updated).unwrap();
            zw.start_file("icons/extra.ico", opts).unwrap();
            zw.write_all(&ico_new).unwrap();
            zw.finish().unwrap();
        }
        cursor.into_inner()
    };

    let preview_v2 =
        folderpainter_lib::commands::packs::preview_pack_bytes_with_store(&store_dst, &v2_bytes)
            .unwrap();
    assert_eq!(preview_v2.conflict.as_ref().unwrap().relation, "upgrade");

    let upgrade_report = install_pack_bytes_with_store(
        &store_dst,
        &v2_bytes,
        &PackInstallOptions {
            archive_path: "upgrade.folderpack".to_string(),
            destination_mode: "pack_collections".to_string(),
            target_collection_id: None,
            conflict_strategy: "update".to_string(),
            skip_duplicates: false,
            mark_favorites: false,
        },
        "file_import",
        None,
        false,
        &AtomicBool::new(false),
        |_, _, _| {},
    )
    .unwrap();
    assert_eq!(upgrade_report.status, "updated");
    assert_eq!(upgrade_report.preserved_customized_count, 1);
    assert_eq!(upgrade_report.imported_count, 1);
    assert_eq!(upgrade_report.updated_count, 1);

    // Disable pack, uninstall pack -> detached icon preserved + applied folder icon remains intact
    set_pack_state_with_store(&store_dst, "studio-bundle", false, false).unwrap();
    let uninstall = uninstall_pack_with_store(&store_dst, "studio-bundle", true).unwrap();
    assert_eq!(uninstall.preserved_customized_count, 1);
    assert!(Path::new(&icons_dst[0].file_path).is_file());
    assert!(
        get_current_icon(applied_folder.to_string_lossy().into_owned())
            .unwrap()
            .is_some()
    );
}
