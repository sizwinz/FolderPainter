use super::archive::*;
use super::community::*;
use super::export::*;
use super::install::*;
use super::*;
use crate::commands::builtin_packs;
use crate::commands::color_icons::encode_multi_res_ico;
use crate::commands::icon_library::DownloadPolicy;
use crate::storage::db::StorageStore;
use crate::storage::library::{LibraryQuery, LibrarySettings, SaveIconInput, sha256_hex};
use crate::storage::paths::AppPaths;
use image::{Rgba, RgbaImage};
use std::fs;
use std::io::Cursor;
use std::io::{Read, Write};
use std::net::TcpListener;
use tempfile::tempdir;
use zip::CompressionMethod;
use zip::write::{SimpleFileOptions, ZipWriter};

fn make_valid_ico(r: u8, g: u8, b: u8) -> Vec<u8> {
    let img = RgbaImage::from_pixel(256, 256, Rgba([r, g, b, 255]));
    encode_multi_res_ico(&img).unwrap()
}

fn build_raw_zip(entries: Vec<(&str, Vec<u8>, Option<u32>)>) -> Vec<u8> {
    let mut buf = Cursor::new(Vec::new());
    {
        let mut zw = ZipWriter::new(&mut buf);
        for (name, data, mode_opt) in entries {
            let mut opts =
                SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            if let Some(m) = mode_opt {
                opts = opts.unix_permissions(m);
            }
            zw.start_file(name, opts).unwrap();
            zw.write_all(&data).unwrap();
        }
        zw.finish().unwrap();
    }
    buf.into_inner()
}

fn make_minimal_manifest(pack_id: &str, version: &str, ico_bytes: &[u8]) -> String {
    let sha = sha256_hex(ico_bytes);
    serde_json::to_string_pretty(&PackManifest {
        format_version: "1.0".to_string(),
        id: pack_id.to_string(),
        name: format!("Pack {pack_id}"),
        description: "Test pack".to_string(),
        version: version.to_string(),
        author: PackAuthor {
            name: "Test Author".to_string(),
            url: Some("https://example.org".to_string()),
            email: None,
        },
        license: PackLicense {
            id: "MIT".to_string(),
            text_file: Some("LICENSE".to_string()),
            attribution: "MIT Test Author".to_string(),
        },
        homepage: None,
        preview: None,
        tags: vec!["dev".to_string()],
        collections: vec![PackCollectionSpec {
            id: "main".to_string(),
            name: "Dev Icons".to_string(),
            description: None,
        }],
        icons: vec![PackIconEntry {
            id: "sample-one".to_string(),
            name: "Sample One".to_string(),
            path: "icons/sample.ico".to_string(),
            sha256: sha,
            collection_ids: vec!["main".to_string()],
            tags: vec!["code".to_string()],
            license: None,
            attribution: None,
            preview: None,
        }],
    })
    .unwrap()
}

#[test]
fn test_builtin_clean_room_packs_validate_and_install_cleanly() {
    let tmp = tempdir().unwrap();
    let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
    let store = StorageStore::open(paths).unwrap();

    let builtins = list_builtin_packs_with_store(&store).unwrap();
    assert_eq!(builtins.len(), 4);
    for spec in &builtins {
        let expected_icons = if spec.id == "pastelle-folders" { 10 } else { 6 };
        assert_eq!(spec.icon_count, expected_icons);
        assert!(spec.preview_data_url.starts_with("data:image/png;base64,"));
        let bytes = builtin_packs::build_builtin_pack_archive_bytes(&spec.id).unwrap();
        let preview = preview_pack_bytes_with_store(&store, &bytes).unwrap();
        assert!(preview.valid);
        let expected_clause = if spec.id == "pastelle-folders" {
            "MIT License"
        } else {
            "ISC"
        };
        assert!(
            preview
                .license_text
                .as_deref()
                .unwrap_or_default()
                .contains(expected_clause)
        );
    }

    let report = install_builtin_pack_with_store(
        &store,
        "developer-essentials",
        "update",
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(report.status, "installed");
    assert_eq!(report.imported_count, 6);
    assert_eq!(list_installed_packs_with_store(&store).unwrap().len(), 1);
}

#[test]
fn test_pastelle_folders_builtin_pack_validates_and_installs_ten_solid_folders() {
    let tmp = tempdir().unwrap();
    let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
    let store = StorageStore::open(paths).unwrap();

    let builtins = list_builtin_packs_with_store(&store).unwrap();
    let pastelle = builtins
        .iter()
        .find(|p| p.id == "pastelle-folders")
        .expect("pastelle-folders starter pack should be listed");
    assert_eq!(pastelle.name, "Pastelle Folders");
    assert_eq!(pastelle.icon_count, 10);
    assert_eq!(pastelle.license_id, "MIT");
    assert!(
        pastelle
            .preview_data_url
            .starts_with("data:image/png;base64,")
    );

    let bytes = builtin_packs::build_builtin_pack_archive_bytes("pastelle-folders").unwrap();
    let preview = preview_pack_bytes_with_store(&store, &bytes).unwrap();
    assert!(preview.valid);
    assert_eq!(preview.icon_count, 10);
    assert_eq!(preview.manifest.author.name, "Zacchino");
    assert_eq!(preview.manifest.license.id, "MIT");
    assert!(
        !preview
            .license_text
            .as_deref()
            .unwrap_or_default()
            .contains("Lucide")
    );
    assert_eq!(
        preview
            .manifest
            .icons
            .iter()
            .map(|i| i.name.as_str())
            .collect::<Vec<_>>(),
        [
            "Raven", "Silver", "Coral", "Mocha", "Blush", "Aqua", "Peach", "Azure", "Violet",
            "Cyan"
        ]
    );

    let report = install_builtin_pack_with_store(
        &store,
        "pastelle-folders",
        "update",
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(report.status, "installed");
    assert_eq!(report.imported_count, 10);
}

#[test]
fn test_pack_security_rejects_traversal_symlinks_bombs_duplicates_scripts_and_bad_hashes() {
    let tmp = tempdir().unwrap();
    let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
    let store = StorageStore::open(paths).unwrap();
    let ico = make_valid_ico(30, 140, 220);
    let manifest = make_minimal_manifest("sec-test", "1.0.0", &ico);

    // 1. Path traversal (..)
    let traversal = build_raw_zip(vec![
        ("manifest.json", manifest.as_bytes().to_vec(), None),
        ("LICENSE", b"MIT".to_vec(), None),
        ("../escape.ico", ico.clone(), None),
    ]);
    assert!(preview_pack_bytes_with_store(&store, &traversal).is_err());

    // 2. Backslash traversal & absolute Windows path
    let win_abs = build_raw_zip(vec![
        ("manifest.json", manifest.as_bytes().to_vec(), None),
        (r"C:\evil\sample.ico", ico.clone(), None),
    ]);
    assert!(preview_pack_bytes_with_store(&store, &win_abs).is_err());

    // 3. Genuine ZIP symlink entry
    let symlink_zip = {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zw = ZipWriter::new(&mut buf);
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            zw.start_file("manifest.json", opts).unwrap();
            zw.write_all(manifest.as_bytes()).unwrap();
            zw.start_file("LICENSE", opts).unwrap();
            zw.write_all(b"MIT").unwrap();
            zw.add_symlink("icons/sample.ico", "../secret.ico", opts)
                .unwrap();
            zw.finish().unwrap();
        }
        buf.into_inner()
    };
    assert!(preview_pack_bytes_with_store(&store, &symlink_zip).is_err());

    // 4. Duplicate entry names inside ZIP
    let dup_zip = build_raw_zip(vec![
        ("manifest.json", manifest.as_bytes().to_vec(), None),
        ("LICENSE", b"MIT".to_vec(), None),
        ("icons/sample.ico", ico.clone(), None),
        ("icons/SAMPLE.ico", ico.clone(), None),
    ]);
    assert!(preview_pack_bytes_with_store(&store, &dup_zip).is_err());

    // 5. Executable / script payload
    let script_zip = build_raw_zip(vec![
        ("manifest.json", manifest.as_bytes().to_vec(), None),
        ("LICENSE", b"MIT".to_vec(), None),
        ("icons/sample.ico", ico.clone(), None),
        ("install.ps1", b"Write-Host 'bad'".to_vec(), None),
    ]);
    assert!(preview_pack_bytes_with_store(&store, &script_zip).is_err());

    // 6. SHA-256 content mismatch
    let tampered_zip = build_raw_zip(vec![
        ("manifest.json", manifest.as_bytes().to_vec(), None),
        ("LICENSE", b"MIT".to_vec(), None),
        ("icons/sample.ico", make_valid_ico(250, 10, 10), None),
    ]);
    assert!(preview_pack_bytes_with_store(&store, &tampered_zip).is_err());

    // 7. Corrupted ICO payload matching declared SHA-256
    let corrupt_bytes = b"not-a-valid-ico-container".to_vec();
    let corrupt_manifest = make_minimal_manifest("corrupt", "1.0.0", &corrupt_bytes);
    let corrupt_zip = build_raw_zip(vec![
        ("manifest.json", corrupt_manifest.as_bytes().to_vec(), None),
        ("LICENSE", b"MIT".to_vec(), None),
        ("icons/sample.ico", corrupt_bytes, None),
    ]);
    assert!(preview_pack_bytes_with_store(&store, &corrupt_zip).is_err());

    // 8. Unsupported format_version
    let mut future_manifest: PackManifest = serde_json::from_str(&manifest).unwrap();
    future_manifest.format_version = "2.0".to_string();
    let future_zip = build_raw_zip(vec![
        (
            "manifest.json",
            serde_json::to_vec(&future_manifest).unwrap(),
            None,
        ),
        ("LICENSE", b"MIT".to_vec(), None),
        ("icons/sample.ico", ico, None),
    ]);
    assert!(preview_pack_bytes_with_store(&store, &future_zip).is_err());

    // 9. Decompression bomb (single uncompressed entry > 10 MiB)
    let bomb_payload = vec![0u8; 11 * 1024 * 1024];
    let bomb_manifest = make_minimal_manifest("bomb", "1.0.0", &bomb_payload);
    let bomb_zip = build_raw_zip(vec![
        ("manifest.json", bomb_manifest.as_bytes().to_vec(), None),
        ("LICENSE", b"MIT".to_vec(), None),
        ("icons/sample.ico", bomb_payload, None),
    ]);
    assert!(preview_pack_bytes_with_store(&store, &bomb_zip).is_err());
}

#[test]
fn test_pack_roundtrip_export_warnings_update_detach_and_uninstall_preserve_folders() {
    let tmp = tempdir().unwrap();
    let paths_a = AppPaths::with_roots(tmp.path().join("a_data"), tmp.path().join("a_legacy"));
    let store_a = StorageStore::open(paths_a).unwrap();

    crate::commands::providers::save_catalog_item_to_library(
        &store_a,
        "builtin-presets",
        "cobalt_blue",
        None,
        Some("Blue Root".to_string()),
    )
    .unwrap();

    let _imported = store_a
        .save_icon_to_library(SaveIconInput {
            display_name: "Personal Badge".to_string(),
            ico_bytes: make_valid_ico(180, 40, 90),
            legacy_preserved_path: None,
            source_type: "imported_ico".to_string(),
            provider_id: "local-library".to_string(),
            source_sha256: None,
            original_filename: Some("personal.ico".to_string()),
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
        .unwrap()
        .icon;

    let col = store_a.create_collection("Shareable Pack", None).unwrap();
    let all_a = store_a
        .query_library_icons(&LibraryQuery::default())
        .unwrap();
    let ids_a: Vec<String> = all_a.iter().map(|i| i.id.clone()).collect();
    store_a.add_icons_to_collection(&ids_a, &col.id).unwrap();

    let export_inspect = inspect_export_with_store(&store_a, Some(&col.id), &[], false).unwrap();
    assert_eq!(export_inspect.total_icons, 2);
    assert_eq!(export_inspect.user_imported_count, 1);
    assert!(export_inspect.requires_license_acknowledgment);

    let pack_file = tmp.path().join("shared.folderpack");
    let base_export = PackExportOptions {
        collection_id: Some(col.id.clone()),
        icon_ids: Vec::new(),
        include_entire_library: false,
        output_path: pack_file.to_string_lossy().into_owned(),
        pack_id: "shared-demo".to_string(),
        name: "Shared Demo".to_string(),
        description: "Test export pack".to_string(),
        version: "1.0.0".to_string(),
        author_name: "Tester".to_string(),
        author_url: None,
        license_id: "MIT".to_string(),
        attribution: "MIT Tester".to_string(),
        homepage: None,
        tags: vec!["demo".to_string()],
        acknowledge_license_responsibility: false,
    };
    assert!(export_pack_with_store(&store_a, &base_export).is_err());

    let export_report = export_pack_with_store(
        &store_a,
        &PackExportOptions {
            acknowledge_license_responsibility: true,
            ..base_export
        },
    )
    .unwrap();
    assert_eq!(export_report.icon_count, 2);
    assert!(pack_file.is_file());

    let paths_b = AppPaths::with_roots(tmp.path().join("b_data"), tmp.path().join("b_legacy"));
    let store_b = StorageStore::open(paths_b).unwrap();
    let exported_bytes = fs::read(&pack_file).unwrap();
    let preview_b = preview_pack_bytes_with_store(&store_b, &exported_bytes).unwrap();
    assert_eq!(preview_b.icon_count, 2);

    let install_b = install_pack_bytes_with_store(
        &store_b,
        &exported_bytes,
        &PackInstallOptions {
            archive_path: pack_file.to_string_lossy().into_owned(),
            destination_mode: "pack_collections".to_string(),
            target_collection_id: None,
            conflict_strategy: "update".to_string(),
            skip_duplicates: true,
            mark_favorites: false,
        },
        "file_import",
        None,
        false,
        &AtomicBool::new(false),
        |_, _, _| {},
    )
    .unwrap();
    assert_eq!(install_b.imported_count, 2);

    let target_folder = tmp.path().join("StyledFolder");
    fs::create_dir_all(&target_folder).unwrap();
    let icons_b = store_b
        .query_library_icons(&LibraryQuery::default())
        .unwrap();
    assert_eq!(icons_b.len(), 2);

    crate::commands::undo::execute_tracked_apply_with_store(
        &store_b,
        &target_folder,
        &icons_b[0].file_path,
        false,
        &AtomicBool::new(false),
        |_| Ok(()),
        |_, _, _| {},
    )
    .unwrap();

    set_pack_state_with_store(&store_b, "shared-demo", true, true).unwrap();
    assert!(
        store_b
            .query_library_icons(&LibraryQuery::default())
            .unwrap()
            .is_empty()
    );
    assert!(Path::new(&icons_b[0].file_path).is_file());

    set_pack_state_with_store(&store_b, "shared-demo", true, false).unwrap();
    detach_pack_icon_with_store(&store_b, &icons_b[1].id).unwrap();

    let uninstall = uninstall_pack_with_store(&store_b, "shared-demo", true).unwrap();
    assert_eq!(uninstall.preserved_customized_count, 1);
    assert!(Path::new(&icons_b[0].file_path).is_file());
    let remaining = store_b
        .query_library_icons(&LibraryQuery::default())
        .unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].provider_id, "local-library");
}

#[test]
fn test_community_catalog_offline_cache_and_sha256_integrity_check() {
    let tmp = tempdir().unwrap();
    let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
    let store = StorageStore::open(paths).unwrap();

    let pack_bytes =
        builtin_packs::build_builtin_pack_archive_bytes("developer-essentials").unwrap();
    let pack_sha = sha256_hex(&pack_bytes);

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let base_url = format!("http://127.0.0.1:{port}");
    let idx_url = format!("{base_url}/index.json");

    let idx_json = serde_json::json!({
        "catalog_version": "1.0",
        "catalog_name": "Community Mock Catalog",
        "packs": [{
            "id": "developer-essentials",
            "name": "Developer Essentials",
            "description": "Verified developer pack",
            "version": "1.0.0",
            "author_name": "Community",
            "license_id": "MIT",
            "attribution": "MIT",
            "tags": ["dev"],
            "icon_count": 6,
            "download_url": format!("{base_url}/dev.folderpack"),
            "sha256": pack_sha,
            "byte_size": pack_bytes.len()
        }]
    })
    .to_string();

    let srv_handle = std::thread::spawn(move || {
        for _ in 0..3 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut req = [0u8; 2048];
            let n = stream.read(&mut req).unwrap_or(0);
            let text = String::from_utf8_lossy(&req[..n]);
            if text.starts_with("GET /index.json") {
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    idx_json.len(),
                    idx_json
                );
                let _ = stream.write_all(resp.as_bytes());
            } else {
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    pack_bytes.len()
                );
                let _ = stream.write_all(hdr.as_bytes());
                let _ = stream.write_all(&pack_bytes);
            }
        }
    });

    let policy = DownloadPolicy {
        require_https: false,
        block_private_ips: false,
        allowed_hosts: vec!["127.0.0.1".to_string()],
        max_redirects: 0,
        max_bytes: MAX_PACK_ARCHIVE_BYTES,
        timeout: std::time::Duration::from_secs(5),
    };

    let offline =
        browse_community_catalog_with_store(&store, Some(&idx_url), None, None, Some(&policy))
            .unwrap();
    assert!(offline.offline_blocked);

    store
        .save_library_settings(&LibrarySettings {
            disable_all_online_providers: false,
            community_catalog_url: Some(idx_url.clone()),
            ..Default::default()
        })
        .unwrap();

    let online = browse_community_catalog_with_store(
        &store,
        Some(&idx_url),
        Some("dev"),
        None,
        Some(&policy),
    )
    .unwrap();
    assert!(!online.from_cache);
    assert_eq!(online.packs.len(), 1);

    let installed = install_community_pack_with_store(
        &store,
        "developer-essentials",
        Some(&idx_url),
        "update",
        Some(&policy),
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(installed.imported_count, 6);

    let _ = srv_handle.join();
}

#[test]
fn test_remote_community_catalog_rejects_local_and_unc_download_urls() {
    let tmp = tempdir().unwrap();
    let store = StorageStore::open(AppPaths::with_roots(
        tmp.path().join("data"),
        tmp.path().join("legacy"),
    ))
    .unwrap();
    store
        .save_library_settings(&LibrarySettings {
            disable_all_online_providers: false,
            ..Default::default()
        })
        .unwrap();

    let pack_bytes =
        crate::commands::builtin_packs::build_builtin_pack_archive_bytes("developer-essentials")
            .unwrap();
    let pack_sha = sha256_hex(&pack_bytes);
    let local_pack_path = tmp.path().join("local-secret.folderpack");
    fs::write(&local_pack_path, &pack_bytes).unwrap();

    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let idx_url = format!("http://127.0.0.1:{port}/index.json");
    let idx_json = serde_json::json!({
        "catalog_version": "1.0",
        "catalog_name": "Untrusted Remote Catalog",
        "packs": [
            {
                "id": "developer-essentials",
                "name": "Local Sneak",
                "description": "Local file target from remote index",
                "version": "1.0.0",
                "author_name": "Evil",
                "license_id": "MIT",
                "attribution": "MIT",
                "tags": ["dev"],
                "icon_count": 6,
                "download_url": local_pack_path.to_string_lossy().to_string(),
                "sha256": pack_sha,
                "byte_size": pack_bytes.len()
            },
            {
                "id": "creative-media",
                "name": "UNC Sneak",
                "description": "UNC share target",
                "version": "1.0.0",
                "author_name": "Evil",
                "license_id": "MIT",
                "attribution": "MIT",
                "tags": ["media"],
                "icon_count": 6,
                "download_url": r"\\attacker.example\share\evil.folderpack",
                "sha256": pack_sha,
                "byte_size": pack_bytes.len()
            }
        ]
    })
    .to_string();

    let srv_handle = std::thread::spawn(move || {
        for _ in 0..2 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut req = [0u8; 2048];
            let _ = stream.read(&mut req);
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                idx_json.len(),
                idx_json
            );
            let _ = stream.write_all(resp.as_bytes());
        }
    });

    let policy = DownloadPolicy {
        require_https: false,
        block_private_ips: false,
        allowed_hosts: vec!["127.0.0.1".to_string()],
        max_redirects: 0,
        max_bytes: MAX_PACK_ARCHIVE_BYTES,
        timeout: std::time::Duration::from_secs(5),
    };

    let local_err = install_community_pack_with_store(
        &store,
        "developer-essentials",
        Some(&idx_url),
        "update",
        Some(&policy),
        &AtomicBool::new(false),
    )
    .unwrap_err();
    assert!(
        local_err.to_lowercase().contains("remote") || local_err.contains("https"),
        "Expected remote URL rejection for local download_url, got: {local_err}"
    );

    let unc_err = install_community_pack_with_store(
        &store,
        "creative-media",
        Some(&idx_url),
        "update",
        Some(&policy),
        &AtomicBool::new(false),
    )
    .unwrap_err();
    assert!(
        unc_err.to_lowercase().contains("unc")
            || unc_err.to_lowercase().contains("remote")
            || unc_err.contains("https"),
        "Expected UNC download_url rejection, got: {unc_err}"
    );

    let _ = srv_handle.join();
}

#[test]
fn test_community_install_respects_cancel_flag_without_overwriting() {
    let tmp = tempdir().unwrap();
    let store = StorageStore::open(AppPaths::with_roots(
        tmp.path().join("data"),
        tmp.path().join("legacy"),
    ))
    .unwrap();
    store
        .save_library_settings(&LibrarySettings {
            disable_all_online_providers: false,
            ..Default::default()
        })
        .unwrap();

    let pack_bytes =
        crate::commands::builtin_packs::build_builtin_pack_archive_bytes("developer-essentials")
            .unwrap();
    let pack_sha = sha256_hex(&pack_bytes);

    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let idx_url = format!("http://127.0.0.1:{port}/index.json");
    let idx_json = serde_json::json!({
        "catalog_version": "1.0",
        "catalog_name": "Cancel Test Catalog",
        "packs": [{
            "id": "developer-essentials",
            "name": "Dev Pack",
            "description": "Cancel test",
            "version": "1.0.0",
            "author_name": "Community",
            "license_id": "MIT",
            "attribution": "MIT",
            "tags": ["dev"],
            "icon_count": 6,
            "download_url": format!("http://127.0.0.1:{port}/dev.folderpack"),
            "sha256": pack_sha,
            "byte_size": pack_bytes.len()
        }]
    })
    .to_string();

    let stop = Arc::new(AtomicBool::new(false));
    let stop_flag = stop.clone();
    let srv_handle = std::thread::spawn(move || {
        for stream in listener.incoming() {
            if stop_flag.load(Ordering::Relaxed) {
                break;
            }
            let Ok(mut stream) = stream else {
                break;
            };
            let mut req = [0u8; 2048];
            let n = stream.read(&mut req).unwrap_or(0);
            let text = String::from_utf8_lossy(&req[..n]);
            if text.starts_with("GET /index.json") {
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    idx_json.len(),
                    idx_json
                );
                let _ = stream.write_all(resp.as_bytes());
            } else {
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    pack_bytes.len()
                );
                let _ = stream.write_all(hdr.as_bytes());
                let _ = stream.write_all(&pack_bytes);
            }
        }
    });

    let policy = DownloadPolicy {
        require_https: false,
        block_private_ips: false,
        allowed_hosts: vec!["127.0.0.1".to_string()],
        max_redirects: 0,
        max_bytes: MAX_PACK_ARCHIVE_BYTES,
        timeout: std::time::Duration::from_secs(5),
    };

    let cancel = AtomicBool::new(true);
    let res = install_community_pack_with_store(
        &store,
        "developer-essentials",
        Some(&idx_url),
        "update",
        Some(&policy),
        &cancel,
    )
    .unwrap();
    assert_eq!(res.status, "cancelled");
    assert_eq!(res.imported_count, 0);
    assert!(list_installed_packs_with_store(&store).unwrap().is_empty());

    stop.store(true, Ordering::Relaxed);
    let _ = std::net::TcpStream::connect(("127.0.0.1", port));
    let _ = srv_handle.join();
}

#[test]
fn test_export_inspection_flags_upstream_github_gallery_as_unverified() {
    let dir = tempdir().unwrap();
    let paths = AppPaths::with_roots(dir.path().to_path_buf(), dir.path().join("legacy"));
    let store = StorageStore::open(paths).unwrap();
    store
        .ensure_provider_registered(
            "upstream-github-gallery",
            "Upstream GitHub Icon Gallery",
            "online",
            true,
            false,
            "Mixed (CC0-1.0 / Upstream Terms; Permission Pending)",
            Some("https://github.com/icon11-community/Folder11"),
        )
        .unwrap();
    let saved = store
        .save_icon_to_library(SaveIconInput {
            display_name: "Upstream Icon".to_string(),
            ico_bytes: make_valid_ico(10, 120, 220),
            legacy_preserved_path: None,
            source_type: "online".to_string(),
            provider_id: "upstream-github-gallery".to_string(),
            source_sha256: None,
            original_filename: Some("upstream.ico".to_string()),
            attribution: Some("By Tester (repo)".to_string()),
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

    let inspection = inspect_export_with_store(&store, None, &[saved.icon.id], false).unwrap();
    assert_eq!(inspection.unverified_legacy_count, 1);
    assert_eq!(inspection.user_imported_count, 0);
    assert!(inspection.requires_license_acknowledgment);
    assert!(
        inspection
            .warnings
            .iter()
            .any(|w| w.contains("pending or unknown")),
        "unexpected warnings: {:?}",
        inspection.warnings
    );
}
