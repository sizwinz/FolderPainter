//! Storage, native bridge and the production History presentation together.
//! Each test uses only its own temporary profile and folders; no installer,
//! Registry, user data, network, or interactive desktop is required.
#[path = "../src/history_rows.rs"]
mod history_rows;

use folderpainter_lib::{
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
