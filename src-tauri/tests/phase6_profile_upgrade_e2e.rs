//! Cold, same-path migration rehearsal. No user profile, executable, registry,
//! network or WebView input. The original and candidate are both fixtures.
use folderpainter_lib::{
    commands::{
        color_icons::encode_png_data_url,
        icon_designer::{DesignOptions, render_designed_icon_bytes},
        undo::{self, PORTABLE_ICON_FILENAME},
    },
    native_bridge::{NativeBridge, legacy_design::LegacyCopyMode},
    shell::attributes,
    storage::{
        db::{CURRENT_SCHEMA_VERSION, StorageStore},
        design::preserve_design_document_assets,
        library::{ContextMenuConfig, LibraryQuery, LibrarySettings, SaveIconInput, sha256_hex},
        paths::AppPaths,
    },
};
use rusqlite::{Connection, OpenFlags};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};
use tempfile::tempdir;

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;
type Inventory = BTreeMap<PathBuf, Option<String>>; // None = directory

// Only called on trees generated below. Keep the backup cold: no opening
// SQLite there, following links, or treating a live WAL as a complete DB.
fn inventory(root: &Path) -> Check<Inventory> {
    let mut entries = BTreeMap::new();
    let mut pending = vec![root.to_owned()];
    while let Some(path) = pending.pop() {
        let name = path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_ascii_lowercase();
        if attributes::is_reparse_point_or_symlink(&path)
            || name.contains("webview")
            || ["-shm", "-wal", "-journal"]
                .iter()
                .any(|s| name.ends_with(s))
        {
            return Err("unexpected link, browser storage or SQLite sidecar".into());
        }
        let digest = if path.is_dir() {
            for entry in fs::read_dir(&path)? {
                pending.push(entry?.path());
            }
            None
        } else if path.is_file() {
            Some(sha256_hex(&fs::read(&path)?))
        } else {
            return Err("unexpected fixture entry".into());
        };
        entries.insert(path.strip_prefix(root)?.to_owned(), digest);
    }
    Ok(entries)
}

fn verify(root: &Path, expected: &Inventory) -> Check {
    if inventory(root)? != *expected {
        return Err("changed snapshot".into());
    }
    Ok(())
}

// The original absolute paths must resolve into the *candidate*, including
// the target outside the data directory. No SQL/INI path substitution.
fn stage(current: &Path, backup: &Path, original: &Inventory) -> Check {
    verify(current, original)?;
    fs::rename(current, backup)?;
    for (relative, digest) in original {
        let from = backup.join(relative);
        let to = current.join(relative);
        if digest.is_some() {
            fs::copy(from, to)?;
        } else {
            fs::create_dir(&to)?;
            attributes::restore_folder_attributes(&to, attributes::get_folder_attributes(&from)?)?;
        }
    }
    verify(backup, original)?;
    verify(current, original)
}

// A data gate for this synthetic fixture, not the app's startup policy.
fn admit(current: &Path, backup: &Path, original: &Inventory, paths: &AppPaths) -> Check {
    verify(backup, original)?;
    verify(current, original)?;
    // Even a normal read-only connection can create WAL/SHM files.
    // immutable is valid only here, after a cold, sidecar-free inventory.
    let mut uri = url::Url::from_file_path(paths.db_path()).map_err(|_| "invalid fixture path")?;
    uri.set_query(Some("immutable=1"));
    let db = Connection::open_with_flags(
        uri.as_str(),
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
    )?;
    let schema: i32 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if schema != 5 || schema != CURRENT_SCHEMA_VERSION {
        return Err("unexpected schema".into());
    }
    let integrity: String = db.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    if integrity != "ok" || db.prepare("PRAGMA foreign_key_check")?.exists([])? {
        return Err("inconsistent database".into());
    }
    let ready: bool = db.query_row(
        "SELECT EXISTS (SELECT 1 FROM app_meta WHERE key='legacy_history_migrated' AND value='1')
         AND NOT EXISTS (SELECT 1 FROM app_meta WHERE key='last_migration_error')
         AND NOT EXISTS (SELECT 1 FROM operations WHERE status='in_progress')",
        [],
        |r| r.get(0),
    )?;
    if !ready {
        return Err("history needs recovery".into());
    }
    drop(db);
    verify(current, original)
}

fn rollback(current: &Path, backup: &Path, parked: &Path, original: &Inventory) -> Check {
    verify(backup, original)?;
    let edited = inventory(current)?;
    fs::rename(current, parked)?;
    verify(parked, &edited)?;
    fs::rename(backup, current)?;
    verify(current, original)
}

struct Legacy {
    id: String,
    collection: String,
    operation: String,
    doc: String,
    sha: String,
    ini: Vec<u8>,
    settings: LibrarySettings,
}

// v0.4.1 shared storage contract and document, not the native save path.
fn seed(paths: &AppPaths, target: &Path) -> Check<Legacy> {
    let store = StorageStore::open(paths.clone())?;
    store.migrate_legacy_history()?;
    let mut settings = LibrarySettings {
        default_workspace: "designer".into(),
        theme: "dark".into(),
        language: "zh-CN".into(),
        high_contrast_focus: true,
        auto_check_updates: false,
        ..Default::default()
    };
    store.save_library_settings(&settings)?;
    if let Some(ini) = &paths.portable_ini_path {
        fs::write(
            ini,
            b"; test override\r\n[Settings]\r\ntheme=system\r\ndefault_workspace=my_library\r\n",
        )?;
        settings.theme = "system".into();
        settings.default_workspace = "my_library".into();
    }
    store.save_context_menu_config(&ContextMenuConfig {
        menu_title: "Color my folder".into(),
        ..Default::default()
    })?;
    let collection = store.create_collection("Projects", None)?.id;
    let cover = encode_png_data_url(&image::RgbaImage::from_pixel(
        24,
        32,
        image::Rgba([171, 50, 42, 220]),
    ))?;
    let (ico_bytes, preview) = render_designed_icon_bytes(&DesignOptions {
        hue: 151.,
        custom_cover_data_url: Some(cover.clone()),
        ..Default::default()
    })?;
    let document = json!({
        "version":1, "hue":151.0, "saturation":0.98, "lightness":0.725,
        "coverDataUrl":cover, "showBase":true, "showCover":true,
        "showText":true, "showSticker":true, "badgeText":""
    });
    let doc = preserve_design_document_assets(paths, &document.to_string())?;
    assert_eq!(fs::read_dir(paths.design_assets_dir())?.count(), 1);
    let icon = store
        .save_icon_to_library(SaveIconInput {
            display_name: "Project α".into(),
            ico_bytes,
            preview_data_url: Some(preview),
            design_json: Some(doc.clone()),
            collection_id: Some(collection.clone()),
            source_type: "designed".into(),
            provider_id: "local-library".into(),
            source_format: "ico".into(),
            variant_count: 4,
            max_dimension: 256,
            ..Default::default()
        })?
        .icon;
    store.set_icon_pinned(&icon.id, true)?;
    store.set_icons_favorite(std::slice::from_ref(&icon.id), true)?;
    fs::create_dir_all(target)?;
    let ini: Vec<u8> = "\u{feff}[ViewState]\r\nMode=1\r\n"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    fs::write(target.join("desktop.ini"), &ini)?;
    let applied = undo::execute_tracked_apply_with_design_and_store(
        &store,
        target,
        &icon.file_path,
        false,
        paths.portable_ini_path.is_some(),
        Some(&doc),
        Some(&icon.id),
        &AtomicBool::new(false),
        |_| Ok(()),
        |_, _, _| {},
    )?;
    assert_eq!(applied.status, "completed");
    assert_eq!(applied.succeeded, 1);
    Ok(Legacy {
        id: icon.id,
        collection,
        operation: applied.operation_id,
        doc,
        sha: icon.sha256,
        ini,
        settings,
    })
}

fn exercise_native(paths: &AppPaths, target: &Path, seed: &Legacy) -> Check<String> {
    let bridge = NativeBridge::open_with_paths(paths.clone())?;
    assert_eq!(json!(bridge.settings()?), json!(seed.settings));
    let icons = bridge.library(&LibraryQuery {
        pinned_only: true,
        favorites_only: true,
        collection_id: Some(seed.collection.clone()),
        ..Default::default()
    })?;
    assert_eq!(icons.len(), 1);
    assert_eq!(icons[0].id, seed.id);
    let current = bridge.current_design(target)?;
    assert_eq!(current.source_icon_id.as_ref(), Some(&seed.id));
    assert_eq!(current.design_json.as_ref(), Some(&seed.doc));
    assert_eq!(current.ico_sha256.as_ref(), Some(&seed.sha));
    let review = bridge.review_tracked_legacy_saved_design(&seed.id, &seed.doc, &seed.sha, None)?;
    let copy = review.copy.expect("verified legacy cover");
    assert_eq!(copy.mode, LegacyCopyMode::EditableLayers);
    assert_eq!(copy.verified_ico_sizes, [256, 48, 32, 16]);
    let history = bridge.history()?;
    assert!(history.storage_warning.is_none());
    assert_eq!(history.last_undo.unwrap().id, seed.operation);
    let before = inventory(target)?;
    assert_eq!(bridge.undo(Some(&seed.operation))?.status, "completed");
    assert_eq!(fs::read(target.join("desktop.ini"))?, seed.ini);
    assert_eq!(bridge.redo()?.status, "completed");
    verify(target, &before)?;

    let (mut edited, _) = copy.into_copy_options();
    edited.hue = 239.;
    let new = bridge.save_design(&edited)?;
    assert_ne!(new.id, seed.id);
    assert_ne!(new.sha256, seed.sha);
    assert_eq!(bridge.open_saved_design(&seed.id)?.0, seed.doc);
    let portable = paths.portable_ini_path.is_some();
    assert_eq!(
        bridge
            .apply_library(target, &new.id, false, portable)?
            .status,
        "completed"
    );
    drop(bridge);
    let reopened = NativeBridge::open_with_paths(paths.clone())?;
    assert_eq!(
        reopened.current_design(target)?.ico_sha256,
        Some(new.sha256)
    );
    assert_eq!(reopened.history()?.undo_count, 2);
    Ok(new.id)
}

fn rehearse(portable: bool) -> Check {
    let lab = tempdir()?;
    let current = lab.path().join("current");
    let backup = lab.path().join("rollback");
    let parked = lab.path().join("native-edits");
    let target = current.join("Folders/Project, α");
    let paths = if portable {
        AppPaths::portable(
            &current.join("Portable"),
            current.join("Portable/portable.ini"),
        )
    } else {
        AppPaths::with_roots(
            current.join("Local/com.folderpainter.app"),
            current.join("Local/FolderPainter"),
        )
    };
    let legacy = seed(&paths, &target)?;
    let original = inventory(&current)?;
    let old_target = inventory(&target)?;
    assert_eq!(target.join(PORTABLE_ICON_FILENAME).exists(), portable);
    stage(&current, &backup, &original)?;
    admit(&current, &backup, &original, &paths)?;
    let new_id = exercise_native(&paths, &target, &legacy)?;
    assert_ne!(inventory(&target)?, old_target);
    let after = inventory(&current)?;
    rollback(&current, &backup, &parked, &original)?;
    verify(&parked, &after)?;
    // Confirm old data is usable, not just byte-identical before reopen.
    let restored = StorageStore::open(paths)?;
    assert_eq!(
        restored.get_context_menu_config()?.menu_title,
        "Color my folder"
    );
    assert_eq!(
        json!(restored.get_library_settings()?),
        json!(legacy.settings)
    );
    assert!(restored.get_library_icon(&new_id)?.is_none());
    let source = restored.get_library_icon(&legacy.id)?.unwrap();
    assert_eq!(source.design_json.as_ref(), Some(&legacy.doc));
    assert_eq!(sha256_hex(&fs::read(source.file_path)?), legacy.sha);
    assert_eq!(restored.list_operations_by_stack("undo")?.len(), 1);
    assert_eq!(
        undo::execute_undo_op_with_store(&restored, Some(&legacy.operation), false)?.status,
        "completed"
    );
    assert_eq!(fs::read(target.join("desktop.ini"))?, legacy.ini);
    assert_eq!(
        undo::execute_redo_with_store(&restored, false)?.status,
        "completed"
    );
    verify(&target, &old_target)?;
    verify(&parked, &after)?;
    println!(
        "PROFILE_REHEARSAL {}",
        json!({
            "layout": if portable { "portable" } else { "installed" },
            "source": "v0.4.1-generated", "schema": CURRENT_SCHEMA_VERSION,
            "files_checked": original.values().flatten().count(),
            "backup_verified": true, "data_rehearsal": "passed",
            "rollback_bytes_verified": true, "native_edits_parked": true,
            "webview": "unknown", "unverified_keys": webview_keys(), "production_admitted": false
        })
    );
    Ok(())
}

// v0.4.1 stores these separately from the database. Inventory literal
// application keys in the four old writers, never a WebView directory.
fn webview_keys() -> BTreeSet<&'static str> {
    [
        include_str!("../../src/App.tsx"),
        include_str!("../../src/hooks/useTheme.ts"),
        include_str!("../../src/lib/i18n.tsx"),
        include_str!("../../src/lib/designerPresets.ts"),
    ]
    .into_iter()
    .flat_map(|source| source.split(['"', '\'', '\x60']))
    .filter(|key| key.starts_with("folderpainter_"))
    .collect()
}

#[test]
fn browser_only_state_is_not_sqlite_evidence() {
    assert_eq!(
        webview_keys(),
        BTreeSet::from([
            "folderpainter_theme",
            "folderpainter_language",
            "folderpainter_sidebar_width",
            "folderpainter_preview_size",
            "folderpainter_icon_grid_size",
            "folderpainter_custom_design_presets",
        ])
    );
}

#[test]
fn installed_upgrade_and_rollback() -> Check {
    rehearse(false)
}

#[test]
fn portable_upgrade_and_rollback() -> Check {
    rehearse(true)
}

#[test]
fn refuses_ambiguous_or_changed_inputs_before_switching() -> Check {
    let lab = tempdir()?;
    let current = lab.path().join("current");
    let backup = lab.path().join("rollback");
    let parked = lab.path().join("native-edits");
    let paths = AppPaths::portable(&current, current.join("portable.ini"));
    seed(&paths, &current.join("Folders/Project"))?;
    let original = inventory(&current)?;
    stage(&current, &backup, &original)?;
    let ini = paths.portable_ini_path.as_ref().unwrap();
    fs::write(ini, b"altered")?;
    assert!(admit(&current, &backup, &original, &paths).is_err());
    let active = inventory(&current)?;
    fs::write(backup.join("portable.ini"), b"altered backup")?;
    assert!(rollback(&current, &backup, &parked, &original).is_err());
    verify(&current, &active)?;
    assert!(!parked.exists());
    Ok(())
}

#[test]
fn refuses_stale_writes_unsupported_schema_or_browser_tree() -> Check {
    for (change, expected) in [
        (
            "UPDATE operations SET status='in_progress'",
            "history needs recovery",
        ),
        ("PRAGMA user_version=99", "unexpected schema"),
    ] {
        let lab = tempdir()?;
        let current = lab.path().join("current");
        let backup = lab.path().join("rollback");
        let paths = AppPaths::portable(&current, current.join("portable.ini"));
        seed(&paths, &current.join("Folders/Project"))?;
        Connection::open(paths.db_path())?.execute_batch(change)?;
        let snapshot = inventory(&current)?;
        stage(&current, &backup, &snapshot)?;
        assert_eq!(
            admit(&current, &backup, &snapshot, &paths)
                .unwrap_err()
                .to_string(),
            expected
        );
        verify(&current, &snapshot)?;
        verify(&backup, &snapshot)?;
    }
    for name in [
        "webview2",
        "EBWebView",
        "folderpainter.db-wal",
        "folderpainter.db-shm",
        "folderpainter.db-journal",
    ] {
        let lab = tempdir()?;
        fs::create_dir(lab.path().join(name))?;
        assert!(inventory(lab.path()).is_err());
    }
    Ok(())
}
