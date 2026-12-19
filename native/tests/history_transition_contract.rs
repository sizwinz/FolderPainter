//! Storage, native bridge and the production History presentation together.
//! Each test uses only its own temporary profile and folders; no installer,
//! Registry, user data, network, or interactive desktop is required.
#[path = "../src/history_rows.rs"]
mod history_rows;

use folderpainter_core::{
    commands::{
        color_icons::build_preset_ico_bytes,
        undo::{execute_tracked_apply_with_store, execute_undo_op_with_store},
    },
    native_bridge::NativeBridge,
    storage::{
        db::{NewOperationItem, StorageStore},
        paths::AppPaths,
    },
};
use history_rows::{HistoryMove, HistoryRows};
use std::{error::Error, fs, path::Path, sync::atomic::AtomicBool};

type Test = Result<(), Box<dyn Error>>;

fn profile(root: &Path) -> AppPaths {
    AppPaths::with_roots(root.join("data"), root.join("legacy"))
}

#[test]
fn a_pending_apply_can_be_reviewed_but_not_silently_kept() -> Test {
    let tmp = tempfile::tempdir()?;
    let paths = profile(tmp.path());
    let folder = tmp.path().join("unfinished");
    fs::create_dir(&folder)?;
    let store = StorageStore::open(paths.clone())?;
    store.migrate_legacy_history()?;
    let path = folder.to_str().ok_or("fixture path is not UTF-8")?;
    let id = store
        .begin_operation(
            "apply",
            path,
            "unfinished",
            None,
            false,
            None,
            &[NewOperationItem {
                folder_path: path.into(),
                ..Default::default()
            }],
        )?
        .operation_id;
    drop(store);

    let bridge = NativeBridge::open_with_paths(paths)?;
    let history = bridge.history()?;
    let rows = HistoryRows::new(&history);
    assert_eq!(rows.paused, None);
    assert!(rows.can_review(&id));
    // Offering Review does not imply the disk outcome was proven.
    assert!(bridge.recover_interrupted(&id, "keep").is_err());
    assert!(HistoryRows::new(&bridge.history()?).can_review(&id));
    assert!(folder.read_dir()?.next().is_none());
    Ok(())
}

#[test]
fn failed_undo_stack_commit_reopens_as_one_read_only_card() -> Test {
    let tmp = tempfile::tempdir()?;
    let paths = profile(tmp.path());
    let folder = tmp.path().join("painted");
    fs::create_dir(&folder)?;
    let icon = tmp.path().join("fixture.ico");
    fs::write(&icon, build_preset_ico_bytes(220.0, 0.8, 0.55)?)?;
    let store = StorageStore::open(paths.clone())?;
    store.migrate_legacy_history()?;
    let id = execute_tracked_apply_with_store(
        &store,
        &folder,
        icon.to_str().ok_or("fixture path is not UTF-8")?,
        false,
        &AtomicBool::new(false),
        |_| Ok(()),
        |_, _, _| {},
    )?
    .operation_id;
    let ini = folder.join("desktop.ini");
    assert!(ini.is_file());
    store.connect()?.execute_batch(
        "CREATE TRIGGER fail_test_undo_header BEFORE UPDATE OF stack_state ON operations
         WHEN OLD.stack_state='undo' AND NEW.stack_state='redo'
         BEGIN SELECT RAISE(ABORT,'fixture: interrupted Undo stack commit'); END;",
    )?;
    let error = execute_undo_op_with_store(&store, Some(&id), false).unwrap_err();
    assert!(
        error.contains("fixture: interrupted Undo stack commit"),
        "{error}"
    );
    assert!(
        !ini.exists(),
        "folder change must precede the failed stack commit"
    );
    drop(store);

    let bridge = NativeBridge::open_with_paths(paths)?;
    let history = bridge.history()?;
    assert_eq!(history.interrupted_operations.len(), 1);
    let rows = HistoryRows::new(&history);
    assert_eq!(rows.paused, Some((id.as_str(), HistoryMove::Undo)));
    assert_eq!(rows.paused.unwrap().1.name(), "Undo");
    // Do not present the stale completed entry or fetch its normal thumbnail.
    assert_eq!(rows.undo_count(), 0);
    assert_eq!(rows.undo_rows().count(), 0);
    assert!(rows.redo_row().is_none());
    assert!(!rows.can_review(&id));
    assert!(bridge.recover_interrupted(&id, "keep").is_err());
    assert!(bridge.undo(Some(&id)).is_err());
    assert!(bridge.redo().is_err());
    let still_paused = bridge.history()?;
    assert_eq!(
        HistoryRows::new(&still_paused).paused,
        Some((id.as_str(), HistoryMove::Undo))
    );
    assert!(!ini.exists());
    Ok(())
}

#[test]
fn interrupted_apply_with_replaced_folder_cannot_be_kept_or_modify_replacement() -> Test {
    let tmp = tempfile::tempdir()?;
    let paths = profile(tmp.path());
    let folder = tmp.path().join("target");
    let parked = tmp.path().join("original");
    fs::create_dir(&folder)?;
    let icon = tmp.path().join("fixture.ico");
    let ico_bytes = build_preset_ico_bytes(220.0, 0.8, 0.55)?;
    fs::write(&icon, &ico_bytes)?;
    let icon_str = icon.to_str().ok_or("fixture path is not UTF-8")?;

    let store = StorageStore::open(paths.clone())?;
    store.migrate_legacy_history()?;
    let op = store.begin_operation(
        "apply",
        folder.to_str().ok_or("fixture path is not UTF-8")?,
        "target",
        Some(icon_str),
        false,
        None,
        &[NewOperationItem {
            folder_path: folder.to_str().ok_or("fixture path is not UTF-8")?.into(),
            applied_icon: Some(icon_str.into()),
            ..Default::default()
        }],
    )?;
    let applied_ini = b"[.ShellClassInfo]\r\nIconResource=fixture.ico,0\r\n".to_vec();
    store.update_items_batch(&[(op.item_ids[0], "applied", Some(applied_ini.clone()), None)])?;
    drop(store);

    // Replace the directory at the recorded path before restart with an unrelated
    // folder carrying identical desktop.ini bytes.
    fs::rename(&folder, &parked)?;
    fs::create_dir(&folder)?;
    fs::write(folder.join("desktop.ini"), &applied_ini)?;

    let bridge = NativeBridge::open_with_paths(paths)?;
    let result = bridge.recover_interrupted(&op.operation_id, "keep");
    assert!(
        result.is_err(),
        "keep must refuse an interrupted apply without verified folder identity: {result:?}"
    );
    let history = bridge.history()?;
    assert_eq!(history.undo_count, 0);
    let row = history
        .interrupted_operations
        .iter()
        .find(|row| row.id == op.operation_id)
        .ok_or("interrupted operation missing")?;
    assert!(
        row.recovery_blocker.is_some(),
        "expected read-only blocker explanation"
    );
    assert_eq!(fs::read(folder.join("desktop.ini"))?, applied_ini);
    Ok(())
}

#[test]
fn interrupted_apply_rollback_never_restores_by_path_alone_and_preserves_attrs() -> Test {
    use folderpainter_core::commands::undo::recover_interrupted_with_store;

    let tmp = tempfile::tempdir()?;
    let paths = profile(tmp.path());
    let folder = tmp.path().join("target");
    let parked = tmp.path().join("original");
    fs::create_dir(&folder)?;
    let original_ini = b"[ViewState]\r\nMode=1\r\n".to_vec();
    let ini_path = folder.join("desktop.ini");
    fs::write(&ini_path, &original_ini)?;

    let store = StorageStore::open(paths.clone())?;
    store.migrate_legacy_history()?;
    let folder_str = folder.to_str().ok_or("fixture path is not UTF-8")?;
    let op = store.begin_operation(
        "apply",
        folder_str,
        "target",
        None,
        false,
        None,
        &[NewOperationItem {
            folder_path: folder_str.into(),
            original_desktop_ini_existed: true,
            original_desktop_ini_raw: Some(original_ini.clone()),
            ..Default::default()
        }],
    )?;
    let applied_ini = b"[.ShellClassInfo]\r\nIconResource=new.ico,0\r\n".to_vec();
    fs::write(&ini_path, &applied_ini)?;
    store.update_items_batch(&[(op.item_ids[0], "applied", Some(applied_ini.clone()), None)])?;

    // Without durable identity/post-write evidence, rollback must refuse.
    assert!(recover_interrupted_with_store(&store, &op.operation_id, "rollback").is_err());
    assert_eq!(fs::read(&ini_path)?, applied_ini);

    // Replace the directory at the same path; rollback must still refuse.
    fs::rename(&folder, &parked)?;
    fs::create_dir(&folder)?;
    fs::write(&ini_path, &applied_ini)?;
    assert!(recover_interrupted_with_store(&store, &op.operation_id, "rollback").is_err());
    assert_eq!(fs::read(&ini_path)?, applied_ini);

    // Schema stays v5 so v0.4.1 can still open the profile database.
    let version: i32 = store
        .connect()?
        .query_row("PRAGMA user_version", [], |row| row.get(0))?;
    assert_eq!(version, 5);
    Ok(())
}

#[test]
fn failed_redo_stack_commit_records_evidence_and_exposes_blocker_after_reopen() -> Test {
    use folderpainter_core::commands::undo::execute_redo_with_store;

    let tmp = tempfile::tempdir()?;
    let paths = profile(tmp.path());
    let folder = tmp.path().join("painted");
    fs::create_dir(&folder)?;
    let icon = tmp.path().join("fixture.ico");
    fs::write(&icon, build_preset_ico_bytes(140.0, 0.7, 0.5)?)?;

    let store = StorageStore::open(paths.clone())?;
    store.migrate_legacy_history()?;
    let id = execute_tracked_apply_with_store(
        &store,
        &folder,
        icon.to_str().ok_or("fixture path is not UTF-8")?,
        false,
        &AtomicBool::new(false),
        |_| Ok(()),
        |_, _, _| {},
    )?
    .operation_id;
    assert_eq!(
        execute_undo_op_with_store(&store, Some(&id), false)?.status,
        "completed"
    );
    store.connect()?.execute_batch(
        "CREATE TRIGGER fail_test_redo_header BEFORE UPDATE OF stack_state ON operations
         WHEN OLD.stack_state='redo' AND NEW.stack_state='undo'
         BEGIN SELECT RAISE(ABORT,'fixture: interrupted Redo stack commit'); END;",
    )?;
    let err = execute_redo_with_store(&store, false).unwrap_err();
    assert!(err.contains("interrupted Redo stack commit"), "{err}");
    let evidence_key = format!("folderpainter_recovery_evidence_v1:{id}");
    assert!(store.get_meta(&evidence_key)?.is_some());
    let version: i32 = store
        .connect()?
        .query_row("PRAGMA user_version", [], |row| row.get(0))?;
    assert_eq!(version, 5);
    drop(store);

    let bridge = NativeBridge::open_with_paths(paths)?;
    let history = bridge.history()?;
    let rows = HistoryRows::new(&history);
    assert_eq!(rows.paused, Some((id.as_str(), HistoryMove::Redo)));
    assert!(history.interrupted_operations[0].recovery_blocker.is_some());
    assert!(bridge.recover_interrupted(&id, "keep").is_err());
    assert!(bridge.redo().is_err());
    Ok(())
}
