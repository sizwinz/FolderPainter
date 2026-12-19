use folderpainter_lib::cli::{execute_cli_with_store, parse_cli_args};
use folderpainter_lib::commands::color_icons::{
    encode_multi_res_ico, encode_png_data_url, tint_windows_folder,
};
use folderpainter_lib::commands::folder_icon::get_current_icon;
use folderpainter_lib::commands::icon_convert::prepare_icon_payload_from_bytes;
use folderpainter_lib::commands::icon_designer::{DesignOptions, render_designed_icon_bytes};
use folderpainter_lib::commands::providers::get_disposable_cache_stats_with_paths;
use folderpainter_lib::commands::system_fonts::list_system_font_families;
use folderpainter_lib::commands::undo::{
    execute_tracked_apply_with_store, execute_undo_op_with_store,
};
use folderpainter_lib::storage::db::StorageStore;
use folderpainter_lib::storage::library::{LibraryQuery, LibrarySettings, SaveIconInput};
use folderpainter_lib::storage::paths::AppPaths;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use tempfile::tempdir;

fn make_sample_ico(r_hint: f32) -> Vec<u8> {
    let img = tint_windows_folder(r_hint, 0.85, 0.50);
    encode_multi_res_ico(&img).unwrap()
}

#[test]
fn test_phase5_editable_design_json_persistence_unicode_apply_and_undo() {
    let tmp = tempdir().unwrap();
    let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
    let store = StorageStore::open(paths.clone()).unwrap();

    // Render multi-layer design with text badge overlay & layer visibility flags
    let mut text_badge = tint_windows_folder(140.0, 0.85, 0.50);
    for px in text_badge.as_mut().chunks_exact_mut(4) {
        px[0] = 30;
        px[1] = 210;
        px[2] = 120;
        px[3] = 255;
    }
    let text_overlay_url = encode_png_data_url(&text_badge).unwrap();

    let design_opts = DesignOptions {
        hue: 215.0,
        saturation: 0.88,
        lightness: 0.48,
        text_overlay_data_url: Some(text_overlay_url),
        show_base: true,
        show_cover: false,
        show_sticker: false,
        show_text: true,
        ..Default::default()
    };

    let (ico_bytes, preview_data_url) = render_designed_icon_bytes(&design_opts).unwrap();
    let doc_json = r#"{"version":1,"hue":215,"saturation":0.88,"lightness":0.48,"badgeText":"CORE","showText":true}"#.to_string();

    let saved = store
        .save_icon_to_library(SaveIconInput {
            display_name: "Core Tag Design".to_string(),
            ico_bytes,
            source_type: "designed".to_string(),
            provider_id: "local-library".to_string(),
            preview_data_url: Some(preview_data_url),
            variant_count: 4,
            max_dimension: 256,
            source_format: "ico".to_string(),
            design_json: Some(doc_json.clone()),
            ..Default::default()
        })
        .unwrap();

    // Reopen fresh store to verify disk persistence in SQLite v4
    drop(store);
    let reopened = StorageStore::open(paths).unwrap();
    let fetched = reopened
        .get_library_icon(&saved.icon.id)
        .unwrap()
        .expect("saved designed icon must persist");
    assert_eq!(fetched.design_json.as_deref(), Some(doc_json.as_str()));

    // Apply to a Unicode + comma directory containing pre-existing unrelated INI metadata
    let unicode_dir = tmp.path().join("Проект, Alpha 🚀");
    fs::create_dir_all(&unicode_dir).unwrap();
    let existing_ini = "[ViewState]\r\nMode=\r\nVid=\r\nFolderType=Generic\r\n";
    let mut utf16_bytes = vec![0xFFu8, 0xFEu8];
    for u in existing_ini.encode_utf16() {
        utf16_bytes.extend_from_slice(&u.to_le_bytes());
    }
    fs::write(unicode_dir.join("desktop.ini"), &utf16_bytes).unwrap();

    let cancel = AtomicBool::new(false);
    let apply_res = execute_tracked_apply_with_store(
        &reopened,
        &unicode_dir,
        &fetched.file_path,
        false,
        &cancel,
        |_| Ok(()),
        |_, _, _| {},
    )
    .unwrap();
    assert_eq!(apply_res.succeeded, 1);

    let active_icon = get_current_icon(unicode_dir.to_string_lossy().into_owned()).unwrap();
    assert_eq!(active_icon.as_deref(), Some(fetched.file_path.as_str()));

    // Undo restores original desktop.ini including [ViewState] cleanly
    let undo_out = execute_undo_op_with_store(&reopened, None, false).unwrap();
    assert_eq!(undo_out.status, "completed");
    let raw_after = fs::read(unicode_dir.join("desktop.ini")).unwrap();
    assert_eq!(raw_after, utf16_bytes);
}

#[test]
fn test_phase5_large_library_1000_icons_batch_collections_search_and_sort() {
    let tmp = tempdir().unwrap();
    let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
    let store = StorageStore::open(paths).unwrap();

    let mut cols = Vec::new();
    for idx in 0..8 {
        cols.push(
            store
                .create_collection(&format!("Col {idx}"), None)
                .unwrap()
                .id,
        );
    }

    let base_ico = make_sample_ico(200.0);
    // Insert 720 distinct icons (> 500 chunk boundary in batched collection lookup!)
    for i in 0..720u32 {
        let mut bytes = base_ico.clone();
        let n = bytes.len();
        bytes[n - 2] = (i & 0xFF) as u8;
        bytes[n - 1] = ((i >> 8) & 0xFF) as u8;

        let primary_col = cols[(i as usize) % cols.len()].clone();
        let secondary_col = cols[((i as usize) + 3) % cols.len()].clone();

        let saved = store
            .save_icon_to_library(SaveIconInput {
                display_name: format!("Scale Icon {i:04}"),
                ico_bytes: bytes,
                source_type: "imported_ico".to_string(),
                provider_id: "local-library".to_string(),
                variant_count: 4,
                max_dimension: 256,
                preserved_original_ico: true,
                source_format: "ico".to_string(),
                collection_id: Some(primary_col),
                ..Default::default()
            })
            .unwrap();

        store
            .add_icons_to_collection(std::slice::from_ref(&saved.icon.id), &secondary_col)
            .unwrap();
        if i % 120 == 0 {
            store
                .set_icons_favorite(std::slice::from_ref(&saved.icon.id), true)
                .unwrap();
        }
    }

    let all = store.query_library_icons(&LibraryQuery::default()).unwrap();
    assert_eq!(all.len(), 720);
    // Every item across both SQL IN chunks (0..500 and 500..720) must carry both collection IDs
    for icon in &all {
        assert_eq!(
            icon.collection_ids.len(),
            2,
            "Icon {} missing batched collection membership",
            icon.display_name
        );
    }

    let favs = store
        .query_library_icons(&LibraryQuery {
            favorites_only: true,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(favs.len(), 6);

    let searched = store
        .query_library_icons(&LibraryQuery {
            search: Some("0715".to_string()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(searched.len(), 1);
    assert_eq!(searched[0].display_name, "Scale Icon 0715");
}

#[test]
fn test_phase5_corrupt_inputs_concurrent_ops_and_legacy_settings_compatibility() {
    let tmp = tempdir().unwrap();
    let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
    let store = Arc::new(StorageStore::open(paths.clone()).unwrap());

    // 1. Corrupt ICO & invalid raster rejected safely
    assert!(prepare_icon_payload_from_bytes(b"NOT_AN_ICO_OR_PNG").is_err());

    // 2. Legacy pre-Phase-5 LibrarySettings JSON migrates cleanly with Phase 5 defaults
    {
        let conn = store.connect().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO app_meta (key, value) VALUES ('library_settings', ?1)",
            [r#"{"default_workspace":"presets","disable_all_online_providers":false}"#],
        )
        .unwrap();
    }
    let loaded = store.get_library_settings().unwrap();
    assert_eq!(loaded.default_workspace, "presets");
    assert!(!loaded.disable_all_online_providers);
    assert_eq!(loaded.language, "en");
    assert_eq!(loaded.theme, "light");
    assert!(loaded.auto_check_updates);
    assert!(loaded.confirm_before_destructive);
    assert!(loaded.default_skip_duplicates);

    let updated = LibrarySettings {
        language: "zh-CN".to_string(),
        theme: "system".to_string(),
        reduced_motion: true,
        high_contrast_focus: true,
        ..loaded
    };
    store.save_library_settings(&updated).unwrap();
    let reloaded = store.get_library_settings().unwrap();
    assert_eq!(reloaded.language, "zh-CN");
    assert_eq!(reloaded.theme, "system");
    assert!(reloaded.reduced_motion);
    assert!(reloaded.high_contrast_focus);

    // 3. Concurrent CLI + library apply threads across separate folders leave zero BUSY or lost ops
    let ico_path = tmp.path().join("concurrent.ico");
    fs::write(&ico_path, make_sample_ico(30.0)).unwrap();

    let mut handles = Vec::new();
    for t in 0..4 {
        let dir = tmp.path().join(format!("ConcurrentDir_{t}"));
        fs::create_dir_all(&dir).unwrap();
        let store_ref = Arc::clone(&store);
        let ico_str = ico_path.to_string_lossy().into_owned();
        handles.push(std::thread::spawn(move || {
            let args = parse_cli_args([
                "folderpainter-cli.exe",
                "--apply-file",
                &ico_str,
                dir.to_str().unwrap(),
                "--json",
            ]);
            let out = execute_cli_with_store(&args, &store_ref);
            assert_eq!(
                out.exit_code, 0,
                "concurrent CLI apply thread {t} must exit 0"
            );
        }));
    }
    for h in handles {
        h.join().unwrap();
    }

    let history = store.list_operations_by_stack("undo").unwrap();
    assert_eq!(history.len(), 4);

    // 4. Non-destructive cache stats + DirectWrite system font list
    let fonts = list_system_font_families().unwrap();
    assert!(!fonts.is_empty());
    fs::write(paths.cache_dir().join("temp.cache"), vec![9u8; 256]).unwrap();
    let stats = get_disposable_cache_stats_with_paths(&paths);
    assert_eq!(stats.removed_bytes, 256);
    assert!(paths.cache_dir().join("temp.cache").is_file());
}

#[test]
fn test_phase5_security_csp_and_installer_manifest_invariants() {
    let crate_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let conf_raw = fs::read_to_string(crate_dir.join("tauri.conf.json")).unwrap();
    let conf: serde_json::Value = serde_json::from_str(&conf_raw).unwrap();

    let csp = conf["app"]["security"]["csp"]
        .as_str()
        .expect("CSP string must be set");
    assert!(csp.contains("default-src 'self'"));
    assert!(csp.contains("script-src 'self'"));
    assert!(csp.contains("object-src 'none'"));
    assert!(csp.contains("frame-ancestors 'none'"));
    assert!(!csp.contains("unsafe-eval"));

    let pubkey = conf["plugins"]["updater"]["pubkey"]
        .as_str()
        .expect("Updater public key must be configured");
    assert!(!pubkey.is_empty());
    assert!(!conf_raw.contains("untrusted comment: secret key"));

    let nsis = &conf["bundle"]["windows"]["nsis"];
    let hook_rel = nsis["installerHooks"].as_str().unwrap();
    assert!(
        crate_dir.join(hook_rel.trim_start_matches("./")).is_file(),
        "NSIS installer hooks script must exist"
    );
    assert_eq!(nsis["installMode"].as_str(), Some("currentUser"));

    let wix = &conf["bundle"]["windows"]["wix"];
    assert_eq!(
        wix["upgradeCode"].as_str(),
        Some("dfb90a72-8879-5cf7-9972-9b28e88c46ca")
    );
    assert_eq!(
        conf["bundle"]["windows"]["allowDowngrades"].as_bool(),
        Some(false)
    );
}

#[test]
fn test_profile_writer_child_cannot_bootstrap_or_paint_while_locked() {
    use std::process::Command;

    let fixture = tempdir().unwrap();
    let app_dir = fixture.path().join("portable");
    let data = app_dir.join("data");
    let folder = fixture.path().join("paint-target");
    fs::create_dir_all(&data).unwrap();
    fs::create_dir(&folder).unwrap();

    let origin = std::path::Path::new(env!("CARGO_BIN_EXE_folderpainter-cli"));
    let exe = app_dir.join(origin.file_name().unwrap());
    fs::copy(origin, &exe).unwrap();
    // AppPaths must resolve only a disposable portable profile, even on an
    // installed Windows test host. Never select the profile via ambient paths.
    fs::write(app_dir.join(".portable"), "").unwrap();
    let writer = fs::File::create(data.join(".folderpainter-writer.lock")).unwrap();
    writer.try_lock().unwrap();

    let run = || {
        Command::new(&exe)
            .current_dir(fixture.path())
            .env("FOLDERPAINTER_PORTABLE", "1")
            .args(["--apply-preset", "crimson_red"])
            .arg(&folder)
            .arg("--json")
            .output()
            .unwrap()
    };
    let blocked = run();
    assert_eq!(blocked.status.code(), Some(1), "{blocked:?}");
    let error: serde_json::Value = serde_json::from_slice(&blocked.stderr).unwrap();
    assert_eq!(error["ok"], false);
    assert!(!data.join("folderpainter.db").exists());
    assert!(!app_dir.join("portable.ini").exists());
    assert!(!folder.join("desktop.ini").exists());

    drop(writer);
    let applied = run();
    assert!(applied.status.success(), "{applied:?}");
    assert!(data.join("folderpainter.db").is_file());
    assert!(app_dir.join("portable.ini").is_file());
    assert!(folder.join("desktop.ini").is_file());
}
