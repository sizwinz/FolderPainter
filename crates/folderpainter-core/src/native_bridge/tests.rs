use super::scope::folder_stamp;
use super::*;
use crate::shell::desktop_ini;
use std::fs;
use tempfile::tempdir;

fn isolated() -> (tempfile::TempDir, NativeBridge, PathBuf) {
    let temp = tempdir().unwrap();
    let paths = AppPaths::with_roots(temp.path().join("db"), temp.path().join("old"));
    let target = temp.path().join("Project ૧");
    fs::create_dir_all(&target).unwrap();
    (temp, NativeBridge::open_with_paths(paths).unwrap(), target)
}

#[test]
fn preview_storage_is_isolated_in_portable_and_installed_modes() {
    let tmp = tempdir().unwrap();
    let main_ini = tmp.path().join("portable.ini");
    fs::write(&main_ini, "[Settings]\ntheme=dark\n").unwrap();
    for stable in [
        AppPaths::portable(tmp.path(), main_ini.clone()),
        AppPaths::with_roots(tmp.path().join("installed"), tmp.path().join("legacy")),
    ] {
        let paths = preview_paths(stable.clone());
        let bridge = NativeBridge::open_with_paths(paths.clone()).unwrap();
        assert!(bridge.settings().unwrap().disable_all_online_providers);
        assert_ne!(paths.legacy_root, stable.legacy_root);
        assert!(paths.db_path().exists());
        assert!(!stable.db_path().exists());
        assert_eq!(
            paths.portable_ini_path.is_some(),
            stable.portable_ini_path.is_some()
        );
        let mut settings = bridge.settings().unwrap();
        settings.reduced_motion = true;
        bridge.save_settings(&settings).unwrap();
        assert!(
            NativeBridge::open_with_paths(paths)
                .unwrap()
                .settings()
                .unwrap()
                .reduced_motion
        );
    }
    assert_eq!(
        fs::read_to_string(main_ini).unwrap(),
        "[Settings]\ntheme=dark\n"
    );
}

#[test]
fn preview_never_changes_target_and_invalid_input_never_mutates() {
    let (_tmp, bridge, folder) = isolated();
    let mut color = NativeBridge::presets()[1].clone();
    let bytes = NativeBridge::preview(&color).unwrap();
    assert_eq!(image::load_from_memory(&bytes).unwrap().width(), 256);
    assert_eq!(bridge.current_icon_preview(&folder).unwrap(), None);
    assert!(NativeBridge::validate(Path::new("relative")).is_err());
    assert!(
        bridge
            .apply_library(&folder, "absent", false, false)
            .is_err()
    );
    color.hue = f32::NAN;
    assert!(NativeBridge::preview(&color).is_err());
    assert!(bridge.apply_color(&folder, &color, false, false).is_err());
    assert_eq!(fs::read_dir(folder).unwrap().count(), 0);
    assert_eq!(
        fs::read_dir(bridge.store().paths.icons_dir())
            .unwrap()
            .count(),
        0
    );
    assert_eq!(bridge.history().unwrap().undo_count, 0);
}

#[test]
fn journal_and_editable_design_survive_restart_and_undo_is_not_restore() {
    let (_tmp, bridge, folder) = isolated();
    let child = folder.join("Not selected");
    fs::create_dir(&child).unwrap();
    let preset = &NativeBridge::presets()[3];
    let reviewed = NativeBridge::scope_snapshot(&folder, false).unwrap();
    assert_eq!(reviewed.0, 1);
    let result = bridge
        .for_scope(&reviewed.2)
        .apply_color(&folder, preset, false, false)
        .unwrap();
    assert_eq!(result.status, "completed");
    assert_eq!(result.succeeded, 1);
    assert!(!child.join("desktop.ini").exists());
    let paths = bridge.store().paths.clone();
    drop(bridge);
    let bridge = NativeBridge::open_with_paths(paths).unwrap();
    assert_eq!(
        bridge.history().unwrap().last_undo.unwrap().id,
        result.operation_id
    );
    let doc = bridge.current_design(&folder).unwrap().design_json.unwrap();
    assert_eq!(NativeBridge::load_design(&doc).unwrap().hue, preset.hue);
    assert_eq!(
        bridge.current_icon_preview(&folder).unwrap().unwrap(),
        NativeBridge::preview(preset).unwrap()
    );
    assert_eq!(bridge.restore(&folder, false).unwrap().status, "completed");
    assert!(!bridge.current_design(&folder).unwrap().has_custom_icon);
    assert_eq!(
        bridge.undo(Some(&result.operation_id)).unwrap().status,
        "conflict"
    );
    assert_eq!(bridge.undo(None).unwrap().status, "completed");
    assert!(bridge.current_design(&folder).unwrap().has_custom_icon);
    assert_eq!(bridge.redo().unwrap().status, "completed");
    assert!(!bridge.current_design(&folder).unwrap().has_custom_icon);
}

#[test]
fn recursive_portable_apply_and_undo_restore_previous_files() {
    let (_tmp, bridge, folder) = isolated();
    let child = folder.join("Nested");
    fs::create_dir(&child).unwrap();
    let original = desktop_ini::encode_utf16le_bom("[ViewState]\r\nMode=1\r\n");
    fs::write(child.join("desktop.ini"), &original).unwrap();
    let (count, skipped, digest) = NativeBridge::scope_snapshot(&folder, true).unwrap();
    assert_eq!((count, skipped), (2, 0));
    let result = bridge
        .for_scope(&digest)
        .apply_color(&folder, &NativeBridge::presets()[4], true, true)
        .unwrap();
    assert_eq!(result.succeeded, 2);
    for dir in [&folder, &child] {
        assert!(dir.join(undo::PORTABLE_ICON_FILENAME).is_file());
        assert_eq!(
            desktop_ini::read_icon_resource(dir).unwrap().as_deref(),
            Some(undo::PORTABLE_ICON_FILENAME)
        );
    }
    assert_eq!(
        bridge.undo(Some(&result.operation_id)).unwrap().status,
        "completed"
    );
    assert_eq!(fs::read(child.join("desktop.ini")).unwrap(), original);
    assert!(!folder.join("desktop.ini").exists());
    assert!(!child.join(undo::PORTABLE_ICON_FILENAME).exists());
}

#[test]
fn rejects_scope_changes_even_at_equal_count_and_remembers_early_cancel() {
    let (_tmp, bridge, folder) = isolated();
    fs::create_dir(folder.join("A")).unwrap();
    let (count, _, digest) = NativeBridge::scope_snapshot(&folder, true).unwrap();
    fs::rename(folder.join("A"), folder.join("B")).unwrap();
    let after = NativeBridge::scope_snapshot(&folder, true).unwrap();
    assert_eq!(count, after.0);
    assert_ne!(digest, after.2);
    let result =
        bridge
            .for_scope(&digest)
            .apply_color(&folder, &NativeBridge::presets()[2], true, false);
    assert!(result.unwrap_err().contains("Review"));
    let job = bridge.for_scope(&after.2);
    job.clone().cancel();
    assert!(
        job.restore(&folder, true)
            .unwrap_err()
            .contains("Cancelled")
    );
    assert!(!folder.join("desktop.ini").exists());
    assert!(!folder.join("B").join("desktop.ini").exists());
    assert!(!bridge.history().unwrap().can_undo);
}

#[test]
fn rejects_concurrent_writers_and_only_keeps_interrupted_records() {
    let (_tmp, bridge, folder) = isolated();
    let guard = bridge.lock().unwrap();
    assert!(bridge.clone().restore(&folder, false).is_err());
    drop(guard);
    let journal = bridge
        .store()
        .begin_operation(
            "restore",
            path_text(&folder).unwrap(),
            "Project",
            None,
            false,
            None,
            &[crate::storage::db::NewOperationItem {
                folder_path: path_text(&folder).unwrap().to_owned(),
                ..Default::default()
            }],
        )
        .unwrap();
    assert!(bridge.restore(&folder, false).is_err());
    assert!(
        bridge
            .recover_interrupted(&journal.operation_id, "typo")
            .is_err()
    );
    // A durable skip is known not to have started. A pending item is not.
    bridge
        .store()
        .update_items_batch(&[(journal.item_ids[0], "skipped", None, None)])
        .unwrap();
    let kept = bridge
        .recover_interrupted(&journal.operation_id, "keep")
        .unwrap();
    assert_eq!((kept.succeeded, kept.skipped), (0, 1));
    assert!(
        bridge
            .recover_interrupted(&journal.operation_id, "keep")
            .is_err()
    );
    assert!(bridge.history().unwrap().interrupted_operations.is_empty());
}

fn legacy_pending_item(folder: &Path, original_ini: &[u8]) -> crate::storage::db::NewOperationItem {
    crate::storage::db::NewOperationItem {
        folder_path: path_text(folder).unwrap().to_owned(),
        original_desktop_ini_existed: true,
        original_desktop_ini_raw: Some(original_ini.to_vec()),
        ..Default::default()
    }
}

fn assert_keep_is_quarantined(bridge: &NativeBridge, operation_id: &str) {
    let result = bridge.recover_interrupted(operation_id, "keep");
    assert!(
        result.is_err(),
        "unproven changes must not be finalized or counted as skipped: {result:?}"
    );
    let stored = bridge.store().get_operation(operation_id).unwrap().unwrap();
    assert_eq!(stored.status, "in_progress");
    assert_eq!(stored.stack_state, "journal");
    assert_eq!(
        (
            stored.succeeded_count,
            stored.failed_count,
            stored.skipped_count
        ),
        (0, 0, 0)
    );
    let history = bridge.history().unwrap();
    assert!(!history.can_undo);
    assert!(
        history
            .interrupted_operations
            .iter()
            .any(|op| op.id == operation_id)
    );
}

#[test]
fn interrupted_keep_retains_pending_ini_change_even_with_an_applied_sibling() {
    let (temp, bridge, folder) = isolated();
    let completed = temp.path().join("Already completed");
    fs::create_dir(&completed).unwrap();
    let path = folder.join("desktop.ini");
    let original = b"[.ShellClassInfo]\r\nIconResource=old.ico,0\r\n[ViewState]\r\nMode=1\r\n";
    let changed = b"[ViewState]\r\nMode=1\r\n";
    fs::write(&path, original).unwrap();
    let journal = bridge
        .store()
        .begin_operation(
            "restore",
            path_text(&folder).unwrap(),
            "Crash fixture",
            None,
            false,
            None,
            &[
                crate::storage::db::NewOperationItem {
                    folder_path: path_text(&completed).unwrap().to_owned(),
                    ..Default::default()
                },
                legacy_pending_item(&folder, original),
            ],
        )
        .unwrap();
    bridge
        .store()
        .update_items_batch(&[(journal.item_ids[0], "applied", None, None)])
        .unwrap();

    // A regular metadata write completed before its journal update.
    // There is no subprocess, Explorer call, or actual profile involved.
    fs::write(&path, changed).unwrap();
    assert_keep_is_quarantined(&bridge, &journal.operation_id);
    let items = bridge
        .store()
        .get_operation_items(&journal.operation_id)
        .unwrap();
    assert_eq!(
        (items[0].state.as_str(), items[1].state.as_str()),
        ("applied", "pending")
    );
    assert_eq!(
        items[1].original_desktop_ini_raw.as_deref(),
        Some(original.as_slice())
    );
    assert_eq!(fs::read(&path).unwrap(), changed);
}

#[test]
fn interrupted_keep_retains_unproven_directory_even_when_bytes_match() {
    for replace in [false, true] {
        let (temp, bridge, folder) = isolated();
        let path = folder.join("desktop.ini");
        let original = b"[ViewState]\r\nMode=1\r\n";
        fs::write(&path, original).unwrap();
        let journal = bridge
            .store()
            .begin_operation(
                "restore",
                path_text(&folder).unwrap(),
                "Crash fixture",
                None,
                false,
                None,
                &[legacy_pending_item(&folder, original)],
            )
            .unwrap();

        let parked = temp.path().join("Original directory");
        fs::rename(&folder, &parked).unwrap();
        if replace {
            fs::create_dir(&folder).unwrap();
            fs::write(&path, original).unwrap();
        }

        // A missing path and a replacement with identical bytes both
        // lack durable evidence that the journal names the same directory.
        assert_keep_is_quarantined(&bridge, &journal.operation_id);
        let items = bridge
            .store()
            .get_operation_items(&journal.operation_id)
            .unwrap();
        assert_eq!(items[0].state, "pending");
        assert_eq!(fs::read(parked.join("desktop.ini")).unwrap(), original);
        if replace {
            assert_eq!(fs::read(&path).unwrap(), original);
        } else {
            assert!(!folder.exists());
        }
    }
}

#[test]
fn test_profile_writer_independent_bridges_serialize_same_profile() {
    let (tmp, primary, target) = isolated();
    let paths = primary.store().paths.clone();
    let peer = NativeBridge::open_with_paths(paths.clone()).unwrap();
    let other_target = tmp.path().join("Another profile");
    fs::create_dir(&other_target).unwrap();
    let other = NativeBridge::open_with_paths(AppPaths::with_roots(
        tmp.path().join("other-db"),
        tmp.path().join("other-legacy"),
    ))
    .unwrap();
    let color = NativeBridge::presets()[2].clone();

    let writer = primary.lock().unwrap();
    let err = peer.apply_color(&target, &color, false, true).unwrap_err();
    assert!(err.contains("in progress"), "{err}");
    assert!(!target.join("desktop.ini").exists());
    assert!(!target.join(undo::PORTABLE_ICON_FILENAME).exists());
    assert_eq!(fs::read_dir(paths.icons_dir()).unwrap().count(), 0);
    assert!(peer.history().err().unwrap().contains("in progress"));
    assert!(
        NativeBridge::open_with_paths(paths.clone())
            .err()
            .unwrap()
            .contains("in progress")
    );
    assert!(
        peer.store()
            .list_interrupted_operations()
            .unwrap()
            .is_empty()
    );
    assert!(
        peer.store()
            .list_operations_by_stack("undo")
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        other
            .apply_color(&other_target, &color, false, true)
            .unwrap()
            .status,
        "completed"
    );

    drop(writer);
    assert_eq!(
        peer.apply_color(&target, &color, false, true)
            .unwrap()
            .status,
        "completed"
    );
    assert!(target.join("desktop.ini").is_file());
    assert_eq!(primary.history().unwrap().undo_count, 1);
}

#[test]
fn test_profile_writer_malformed_path_leaves_sqlite_uninitialized() {
    let tmp = tempdir().unwrap();
    let paths = AppPaths::with_roots(tmp.path().join("profile"), tmp.path().join("legacy"));
    fs::create_dir_all(paths.data_root.join(".folderpainter-writer.lock")).unwrap();
    let result = NativeBridge::open_with_paths(paths.clone());
    assert!(result.is_err());
    assert!(!paths.db_path().exists());
}

fn selected_roots(root: &Path) -> Vec<PathBuf> {
    let two = root.with_file_name("Separate \u{82b1}");
    std::fs::create_dir(&two).unwrap();
    vec![root.to_path_buf(), two]
}

#[test]
fn multiple_targets_are_one_operation_and_history_survives_reopen() {
    let (_tmp, bridge, first) = isolated();
    let mut roots = selected_roots(&first);
    let second = roots[1].clone();
    let nested = first.join("Nested");
    fs::create_dir(&nested).unwrap();
    roots.extend([nested.clone(), first.clone()]);
    let outside = first.with_file_name("Unselected");
    fs::create_dir(&outside).unwrap();
    let ini = desktop_ini::encode_utf16le_bom("[ViewState]\r\nMode=1\r\n");
    fs::write(nested.join("desktop.ini"), &ini).unwrap();

    let (eligible, skipped, fingerprint) = NativeBridge::scope_snapshot_many(&roots, true).unwrap();
    assert_eq!((eligible, skipped), (3, 0));
    let design = DesignOptions {
        hue: 125.,
        ..Default::default()
    };
    let result = bridge
        .for_targets(&roots, &fingerprint)
        .apply_design(&first, &design, true, true)
        .unwrap();
    assert_eq!((result.succeeded, result.failed), (3, 0));
    assert!(!outside.join("desktop.ini").exists());
    let journal = bridge.batch_results(&result.operation_id).unwrap();
    assert_eq!(journal.len(), 3);
    assert!(journal.iter().all(|item| item.status == "applied"));
    let paths = bridge.store().paths.clone();
    drop(bridge);

    let bridge = NativeBridge::open_with_paths(paths).unwrap();
    let before = bridge.history().unwrap();
    assert_eq!(before.undo_count, 1);
    let entry = before.last_undo.unwrap();
    assert_eq!(entry.id, result.operation_id);
    assert_eq!(entry.affected_count, 3);
    assert!(entry.folder_name.ends_with("(+2)"));
    for folder in [&first, &nested, &second] {
        assert!(folder.join(undo::PORTABLE_ICON_FILENAME).exists());
        let raw = bridge.current_design(folder).unwrap().design_json.unwrap();
        assert_eq!(NativeBridge::load_design(&raw).unwrap().hue, design.hue);
    }

    assert_eq!(bridge.undo(Some(&entry.id)).unwrap().status, "completed");
    assert_eq!(fs::read(nested.join("desktop.ini")).unwrap(), ini);
    for folder in [&first, &nested, &second] {
        assert!(!folder.join(undo::PORTABLE_ICON_FILENAME).exists());
        assert!(desktop_ini::read_icon_resource(folder).unwrap().is_none());
    }
    assert_eq!(bridge.redo().unwrap().status, "completed");
    let (_, _, review) = NativeBridge::scope_snapshot_many(&roots, true).unwrap();
    let restore = bridge
        .for_targets(&roots, &review)
        .restore(&first, true)
        .unwrap();
    assert_eq!(restore.succeeded, 3);
    assert_eq!(bridge.history().unwrap().undo_count, 2);
    assert_eq!(
        bridge.undo(Some(&restore.operation_id)).unwrap().status,
        "completed"
    );
    for folder in [&first, &nested, &second] {
        assert!(folder.join(undo::PORTABLE_ICON_FILENAME).exists());
    }
}

#[test]
fn multiple_targets_require_same_root_order_and_reviewed_membership() {
    let (_tmp, bridge, first) = isolated();
    let roots = selected_roots(&first);
    let second = &roots[1];
    fs::create_dir(second.join("Old child")).unwrap();
    let (eligible, _, review) = NativeBridge::scope_snapshot_many(&roots, true).unwrap();
    assert_eq!(eligible, 3);
    let job = bridge.for_targets(&roots, &review);
    let color = &NativeBridge::presets()[0];

    assert!(
        job.apply_color(second, color, true, false)
            .unwrap_err()
            .contains("Review")
    );
    assert!(
        job.apply_color(&first, color, false, false)
            .unwrap_err()
            .contains("Review")
    );
    let reversed = [second.clone(), first.clone()];
    assert!(
        bridge
            .for_targets(&reversed, &review)
            .apply_color(second, color, true, false)
            .unwrap_err()
            .contains("Review")
    );

    fs::rename(second.join("Old child"), second.join("New child")).unwrap();
    let (next_count, _, next) = NativeBridge::scope_snapshot_many(&roots, true).unwrap();
    assert_eq!(next_count, eligible);
    assert_ne!(next, review);
    assert!(
        job.apply_color(&first, color, true, false)
            .unwrap_err()
            .contains("Review")
    );

    let cancelled = bridge.for_targets(&roots, &next);
    cancelled.clone().cancel();
    assert!(
        cancelled
            .restore(&first, true)
            .unwrap_err()
            .contains("Cancelled")
    );
    for folder in [&first, second, &second.join("New child")] {
        assert!(!folder.join("desktop.ini").exists());
    }
    assert!(NativeBridge::scope_snapshot_many(&[], false).is_err());
    assert!(!bridge.history().unwrap().can_undo);
}

#[test]
fn older_multi_target_undo_refuses_to_overwrite_newer_single_edit() {
    let (_tmp, bridge, first) = isolated();
    let roots = selected_roots(&first);
    let second = &roots[1];
    let original = &NativeBridge::presets()[0];
    let (_, _, review) = NativeBridge::scope_snapshot_many(&roots, false).unwrap();
    let applied = bridge
        .for_targets(&roots, &review)
        .apply_color(&first, original, false, false)
        .unwrap();
    let newer = bridge
        .apply_color(second, &NativeBridge::presets()[2], false, false)
        .unwrap();
    let before_first = bridge.current_icon_preview(&first).unwrap().unwrap();
    let before_second = bridge.current_icon_preview(second).unwrap().unwrap();
    let clash = bridge.undo(Some(&applied.operation_id)).unwrap();
    assert_eq!(clash.status, "conflict");
    assert_eq!(clash.conflicts.len(), 1);
    // On Windows the temp directory may be spelled with an 8.3 alias.
    // Compare resolved destinations, not lexical Windows path keys.
    assert_eq!(
        folder_stamp(Path::new(&clash.conflicts[0].folder_path)).unwrap(),
        folder_stamp(second).unwrap(),
    );
    assert!(
        bridge.current_icon_preview(&first).unwrap().as_deref() == Some(before_first.as_slice()),
        "a conflicted undo must leave the other folder untouched"
    );
    assert!(
        bridge.current_icon_preview(second).unwrap().as_deref() == Some(before_second.as_slice()),
        "a conflicted undo must not overwrite the newer icon"
    );
    assert_eq!(
        bridge.undo(Some(&newer.operation_id)).unwrap().status,
        "completed"
    );
    assert_eq!(
        bridge.undo(Some(&applied.operation_id)).unwrap().status,
        "completed"
    );
    assert!(bridge.current_icon_preview(&first).unwrap().is_none());
    assert!(bridge.current_icon_preview(second).unwrap().is_none());
}

#[cfg(unix)]
#[test]
fn exact_scope_rejects_replacement_and_deduplicates_excluded_symlinks() {
    use std::os::unix::fs::symlink;
    let (_tmp, bridge, first) = isolated();
    let child = first.join("Child");
    let extra = first.with_file_name("Out of scope");
    fs::create_dir(&child).unwrap();
    fs::create_dir(&extra).unwrap();
    symlink(&extra, child.join("Link")).unwrap();
    let roots = [first.clone(), child.clone(), first.clone()];
    let (eligible, skipped, before) = NativeBridge::scope_snapshot_many(&roots, true).unwrap();
    assert_eq!((eligible, skipped), (2, 1));
    let skipped_job = bridge
        .for_targets(&roots, &before)
        .apply_color(&first, &NativeBridge::presets()[4], true, false)
        .unwrap();
    assert_eq!(skipped_job.skipped, 1);
    assert!(!extra.join("desktop.ini").exists());
    assert_eq!(bridge.undo(None).unwrap().status, "completed");

    fs::rename(&child, extra.join("Old child")).unwrap();
    fs::create_dir(&child).unwrap();
    symlink(&extra, child.join("Link")).unwrap();
    let (eligible, skipped, after) = NativeBridge::scope_snapshot_many(&roots, true).unwrap();
    assert_eq!((eligible, skipped), (2, 1));
    assert_ne!(before, after);
    assert!(
        bridge
            .for_targets(&roots, &before)
            .apply_color(&first, &NativeBridge::presets()[4], true, false)
            .unwrap_err()
            .contains("Review")
    );
    assert!(!child.join("desktop.ini").exists());
}

#[test]
fn preflight_names_unwritable_target_without_touching_another() {
    let (_tmp, bridge, first) = isolated();
    let roots = selected_roots(&first);
    let denied = &roots[1];
    // A directory where Windows expects the ini file fails the snapshot
    // before either of the selected folders is changed.
    fs::create_dir(denied.join("desktop.ini")).unwrap();
    let (_, _, review) = NativeBridge::scope_snapshot_many(&roots, false).unwrap();
    let err = bridge
        .for_targets(&roots, &review)
        .apply_color(&first, &NativeBridge::presets()[0], false, true)
        .unwrap_err();
    assert!(err.contains(denied.file_name().unwrap().to_str().unwrap()));
    assert!(!first.join("desktop.ini").exists());
    assert!(!first.join(undo::PORTABLE_ICON_FILENAME).exists());
    assert!(!bridge.history().unwrap().can_undo);
    assert!(bridge.history().unwrap().interrupted_operations.is_empty());
}

#[test]
fn saved_colors_and_imported_ico_use_durable_library_and_favorites() {
    let (tmp, bridge, folder) = isolated();
    bridge.save_color(&NativeBridge::presets()[1]).unwrap();
    let ico = color_icons::build_preset_ico_bytes(201., 0.9, 0.46).unwrap();
    let path = tmp.path().join("User.ico");
    fs::write(&path, &ico).unwrap();
    let imported = bridge.import_file(&path).unwrap();
    assert!(imported.preserved_original_ico);
    assert_eq!(bridge.import_file(&path).unwrap().id, imported.id);
    fs::remove_file(&path).unwrap();
    assert_eq!(fs::read(&imported.file_path).unwrap(), ico);
    assert_eq!(bridge.library(&LibraryQuery::default()).unwrap().len(), 2);
    bridge.set_favorite(&imported.id, true).unwrap();
    let favorites = bridge
        .library(&LibraryQuery {
            favorites_only: true,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(favorites[0].id, imported.id);
    assert_eq!(
        bridge
            .apply_library(&folder, &imported.id, false, false)
            .unwrap()
            .succeeded,
        1
    );
    fs::write(&imported.file_path, b"not an icon").unwrap();
    assert!(
        bridge
            .apply_library(&folder, &imported.id, false, false)
            .is_err()
    );
}

#[test]
fn reviewed_library_update_preserves_previous_asset_and_rejects_stale_editors() {
    let t = tempfile::tempdir().unwrap();
    let b = NativeBridge::open_with_paths(AppPaths::with_roots(
        t.path().join("data"),
        t.path().join("legacy"),
    ))
    .unwrap();
    let mut options = DesignOptions::default();
    let saved = b.save_design(&options).unwrap();
    let mut legacy = saved.clone();
    let mut legacy_doc: Value =
        serde_json::from_str(saved.design_json.as_deref().unwrap()).unwrap();
    legacy_doc
        .as_object_mut()
        .unwrap()
        .remove("nativeDesignerVersion");
    legacy.design_json = Some(legacy_doc.to_string());
    assert!(NativeBridge::saved_design_revision(&legacy).is_none());
    let (_, rev) = b.open_saved_design(&saved.id).unwrap();
    let rev = rev.unwrap();
    let bytes = std::fs::read(&saved.file_path).unwrap();
    options.hue = 199.25;
    let updated = b.update_reviewed_design(&rev, &options, "").unwrap();
    assert_eq!(saved.id, updated.id);
    assert_ne!(saved.asset_id, updated.asset_id);
    assert_eq!(std::fs::read(&saved.file_path).unwrap(), bytes);
    options.hue = 23.75;
    assert!(
        b.update_reviewed_design(&rev, &options, "")
            .unwrap_err()
            .contains("changed")
    );
    assert_eq!(b.library_icon(&saved.id).unwrap().sha256, updated.sha256);
}

#[test]
fn design_keeps_its_label_and_exact_preview_when_original_image_moves() {
    let (tmp, bridge, folder) = isolated();
    let image_path = tmp.path().join("sticker.png");
    let sticker = image::RgbaImage::from_pixel(40, 40, image::Rgba([255, 64, 22, 255]));
    sticker.save(&image_path).unwrap();
    let options = NativeBridge::prepare_design(&DesignOptions {
        sticker_path: Some(path_text(&image_path).unwrap().to_owned()),
        sticker_scale: 0.4,
        sticker_opacity: 0.85,
        sticker_offset_x: -3.,
        text_overlay_data_url: Some(color_icons::encode_png_data_url(&sticker).unwrap()),
        ..Default::default()
    })
    .unwrap();
    fs::remove_file(&image_path).unwrap();
    assert!(options.sticker_path.is_none());
    let expected = NativeBridge::preview_design(&options).unwrap();
    let icon = bridge.save_design_with_badge(&options, "v1").unwrap();
    let raw = icon.design_json.as_deref().unwrap();
    assert_eq!(NativeBridge::badge_text(raw).as_deref(), Some("v1"));
    let reloaded = NativeBridge::load_design(raw).unwrap();
    assert_eq!(NativeBridge::preview_design(&reloaded).unwrap(), expected);
    assert_eq!(
        bridge
            .apply_library(&folder, &icon.id, false, false)
            .unwrap()
            .succeeded,
        1
    );
    let design = bridge.current_design(&folder).unwrap();
    assert_eq!(design.source_icon_id.as_deref(), Some(icon.id.as_str()));
    assert_eq!(
        NativeBridge::decode_preview(&design.preview_data_url).unwrap(),
        expected
    );
    assert_eq!(
        bridge
            .apply_design_with_badge(&folder, &options, "v1", false, false)
            .unwrap()
            .succeeded,
        1
    );
    let doc = bridge.current_design(&folder).unwrap().design_json.unwrap();
    assert_eq!(NativeBridge::badge_text(&doc).as_deref(), Some("v1"));
}

fn synthetic_badge_design(color: Option<&str>, ink: image::Rgba<u8>) -> DesignOptions {
    let mut raster = image::RgbaImage::new(256, 256);
    raster.put_pixel(116, 154, ink);
    raster.put_pixel(125, 171, image::Rgba([0, 0, 0, 96])); // Existing shadow.
    raster.put_pixel(138, 156, image::Rgba([253, 198, 54, 255])); // Other embedded ink.
    DesignOptions {
        show_base: false,
        show_cover: false,
        show_sticker: false,
        text_color_hex: color.map(str::to_owned),
        text_overlay_data_url: Some(color_icons::encode_png_data_url(&raster).unwrap()),
        ..Default::default()
    }
}

#[test]
fn native_text_fill_round_trips_through_preview_save_reopen_update_apply_and_undo() {
    let (_tmp, bridge, folder) = isolated();
    let blue = image::Rgba([0x12, 0xA4, 0xEF, 255]);
    let design = synthetic_badge_design(Some("  #12a4ef  "), blue);
    assert_eq!(
        NativeBridge::prepare_design(&design)
            .unwrap()
            .text_color_hex
            .as_deref(),
        Some("#12A4EF")
    );
    let preview = NativeBridge::preview_design_canvas(&design).unwrap();
    assert_eq!(*preview.get_pixel(116, 154), blue);
    assert_eq!(*preview.get_pixel(125, 171), image::Rgba([0, 0, 0, 96]));
    assert_eq!(
        *preview.get_pixel(138, 156),
        image::Rgba([253, 198, 54, 255])
    );

    let saved = bridge.save_design_with_badge(&design, "Roadmap").unwrap();
    let (raw, revision) = bridge.open_saved_design(&saved.id).unwrap();
    let document: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(document["version"], 1);
    assert_eq!(document["nativeBadgeVersion"], 2);
    assert_eq!(document["badgeColor"], "#12A4EF");
    assert_eq!(NativeBridge::badge_text(&raw).as_deref(), Some("Roadmap"));
    let restored = NativeBridge::load_design(&raw).unwrap();
    assert_eq!(restored.text_overlay_data_url, design.text_overlay_data_url);
    assert_eq!(restored.text_color_hex.as_deref(), Some("#12A4EF"));
    assert_eq!(
        NativeBridge::preview_design_canvas(&restored).unwrap(),
        preview
    );
    let original = fs::read(&saved.file_path).unwrap();
    assert_eq!(
        icon_convert::decode_image_bytes_sniffed(&original).unwrap(),
        preview
    );

    let applied = bridge
        .apply_design_with_badge(&folder, &restored, "Roadmap", false, true)
        .unwrap();
    assert_eq!(applied.status, "completed");
    let current = bridge.current_design(&folder).unwrap().design_json.unwrap();
    assert_eq!(
        NativeBridge::load_design(&current)
            .unwrap()
            .text_color_hex
            .as_deref(),
        Some("#12A4EF")
    );
    let folder_ico = folder.join(undo::PORTABLE_ICON_FILENAME);
    assert_eq!(fs::read(&folder_ico).unwrap(), original);

    let green = image::Rgba([20, 180, 120, 255]);
    let recolored = synthetic_badge_design(Some("14b478"), green);
    let changes = bridge
        .update_reviewed_design(&revision.unwrap(), &recolored, "Roadmap")
        .unwrap();
    assert_eq!(changes.id, saved.id);
    let reloaded = NativeBridge::load_design(changes.design_json.as_deref().unwrap()).unwrap();
    assert_eq!(reloaded.text_color_hex.as_deref(), Some("#14B478"));
    assert_eq!(
        *NativeBridge::preview_design_canvas(&reloaded)
            .unwrap()
            .get_pixel(116, 154),
        green
    );
    assert_eq!(fs::read(&folder_ico).unwrap(), original);
    assert_eq!(
        bridge.undo(Some(&applied.operation_id)).unwrap().status,
        "completed"
    );
    assert!(!folder_ico.exists());
}

#[test]
fn text_fill_keeps_old_white_badges_editable_and_frozen_rasters_unchanged() {
    let white = image::Rgba([255, 255, 255, 255]);
    let existing = synthetic_badge_design(None, white);
    let old_native = design_document(&existing, "Existing white").unwrap();
    let parsed: Value = serde_json::from_str(&old_native).unwrap();
    assert_eq!(parsed["nativeBadgeVersion"], 1);
    assert!(parsed.get("badgeColor").is_none());
    assert_eq!(
        NativeBridge::badge_text(&old_native).as_deref(),
        Some("Existing white")
    );
    assert_eq!(
        NativeBridge::load_design(&old_native)
            .unwrap()
            .text_color_hex,
        None
    );
    let selected_white =
        design_document(&synthetic_badge_design(Some("#ffffff"), white), "White").unwrap();
    let selected_white: Value = serde_json::from_str(&selected_white).unwrap();
    assert_eq!(selected_white["nativeBadgeVersion"], 1);
    assert_eq!(selected_white["badgeColor"], "#FFFFFF");

    // Legacy docs carry a historical style field. It is not an
    // instruction to recolor an exact recovered PNG without editable text.
    let baked = synthetic_badge_design(None, image::Rgba([150, 21, 42, 255]));
    let mut frozen: Value = serde_json::from_str(&design_document(&baked, "").unwrap()).unwrap();
    frozen["badgeColor"] = json!("#FFF000");
    let recovered = NativeBridge::load_design(&frozen.to_string()).unwrap();
    assert!(recovered.text_color_hex.is_none());
    assert_eq!(recovered.text_overlay_data_url, baked.text_overlay_data_url);
    assert_eq!(
        NativeBridge::preview_design_canvas(&recovered).unwrap(),
        NativeBridge::preview_design_canvas(&baked).unwrap()
    );
    frozen["badgeText"] = json!("Styled WebView badge");
    frozen
        .as_object_mut()
        .unwrap()
        .remove("nativeDesignerVersion");
    assert!(
        NativeBridge::load_design(&frozen.to_string())
            .unwrap_err()
            .contains("original editor")
    );
}

#[test]
fn invalid_or_missing_colored_text_fill_never_falls_back_to_white() {
    for bad in ["#abc", "#ff000080", "white", "rgb(1, 2, 3)", "#ababag"] {
        assert!(NativeBridge::normalize_text_color(bad).is_err());
        let options = synthetic_badge_design(Some(bad), image::Rgba([255, 0, 0, 255]));
        assert!(NativeBridge::prepare_design(&options).is_err());
    }
    let red = synthetic_badge_design(Some("#ff0000"), image::Rgba([255, 0, 0, 255]));
    let mut doc: Value =
        serde_json::from_str(&design_document(&red, "Red label").unwrap()).unwrap();
    doc.as_object_mut().unwrap().remove("badgeColor");
    assert!(
        NativeBridge::load_design(&doc.to_string())
            .unwrap_err()
            .contains("missing its fill")
    );
    doc["badgeColor"] = json!("#FF0000");
    doc["nativeBadgeVersion"] = json!(3);
    assert!(
        NativeBridge::load_design(&doc.to_string())
            .unwrap_err()
            .contains("newer native editor")
    );
}

fn png_pixels(data: &[u8]) -> image::RgbaImage {
    image::load_from_memory(data).unwrap().to_rgba8()
}

#[test]
fn legacy_sticker_promotes_once_without_changing_pixels_and_can_be_deleted() {
    let image = image::RgbaImage::from_pixel(93, 59, image::Rgba([170, 44, 200, 255]));
    let url = color_icons::encode_png_data_url(&image).unwrap();
    let old = json!({
        "version": 1, "nativeDesignerVersion": 1, "hue": 170.0,
        "customStickerDataUrl": url,
        "selectedEmoji": "🧪",
        "stickerScale": 0.62,
        "stickerOffsetX": 13.5,
        "stickerOffsetY": -11.25,
        "stickerOpacity": 0.59,
        "stickerRotationDeg": -27.0,
        "stickerTintHex": "#ffffff",
        "showBase": false
    });
    let mut loaded = NativeBridge::load_design(&old.to_string()).unwrap();
    assert!(loaded.sticker_layers.is_none());
    let before = NativeBridge::preview_design_canvas(&loaded).unwrap();
    let sticker_layers = NativeBridge::editable_sticker_layers(&loaded).unwrap();
    assert_eq!(sticker_layers.len(), 1);
    assert_eq!(sticker_layers[0].selected_emoji.as_deref(), Some("🧪"));
    assert_eq!(sticker_layers[0].opacity, 0.59);
    assert_eq!(sticker_layers[0].rotation_deg, Some(-27.0));
    loaded.sticker_layers = Some(sticker_layers.clone());
    // A leftover untrusted path must neither be read nor override the
    // stack. The opaque icon and the legacy input document are unchanged.
    loaded.sticker_path = Some("unused-legacy-path.png".into());
    assert_eq!(
        NativeBridge::preview_design_canvas(&loaded).unwrap(),
        before
    );
    let saved = design_document(&loaded, "").unwrap();
    let doc: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(doc["version"], 2);
    assert!(
        !doc.as_object()
            .unwrap()
            .contains_key("customStickerDataUrl")
    );
    let reopened = NativeBridge::load_design(&saved).unwrap();
    assert_eq!(reopened.sticker_layers, Some(sticker_layers));

    loaded.sticker_layers = Some(vec![]);
    let erased = design_document(&loaded, "").unwrap();
    let reopened = NativeBridge::load_design(&erased).unwrap();
    assert_eq!(reopened.sticker_layers, Some(vec![]));
    let empty = NativeBridge::preview_design_canvas(&reopened).unwrap();
    assert!(empty.pixels().all(|p| p[3] == 0));

    let mut old_no_opacity = old;
    old_no_opacity
        .as_object_mut()
        .unwrap()
        .remove("stickerOpacity");
    let migrated = NativeBridge::load_design(&old_no_opacity.to_string()).unwrap();
    assert_eq!(
        NativeBridge::editable_sticker_layers(&migrated).unwrap()[0].opacity,
        1.0
    );
}

#[test]
fn stack_requires_native_v2_and_never_accepts_paths_or_unreadable_hidden_layers() {
    let image = image::RgbaImage::from_pixel(16, 16, image::Rgba([1, 2, 3, 255]));
    let data_url = color_icons::encode_png_data_url(&image).unwrap();
    let mut doc = json!({
        "version": 1, "nativeDesignerVersion": 1, "hue": 44.0,
        "stickerLayers": [{"name":"Sticker","dataUrl":data_url}]
    });
    assert!(
        NativeBridge::load_design(&doc.to_string())
            .unwrap_err()
            .contains("Unsupported")
    );
    doc["version"] = 2.into();
    doc["nativeDesignerVersion"] = 2.into();
    assert!(NativeBridge::load_design(&doc.to_string()).is_ok());
    doc["stickerLayers"][0]["path"] = json!("should-not-read.png");
    assert!(NativeBridge::load_design(&doc.to_string()).is_err());
    let (_temp, bridge, target) = isolated();
    let options = DesignOptions {
        sticker_layers: Some(vec![StickerLayer {
            data_url: "data:image/png;base64,AAAA".into(),
            ..Default::default()
        }]),
        show_sticker: false,
        ..Default::default()
    };
    assert!(
        bridge
            .save_design(&options)
            .unwrap_err()
            .contains("readable PNG")
    );
    assert!(
        bridge
            .apply_design(&target, &options, false, true)
            .unwrap_err()
            .contains("readable PNG")
    );
    assert!(!target.join("desktop.ini").exists());
    assert!(!bridge.history().unwrap().can_undo);
}

#[test]
fn sticker_stack_roundtrips_preview_library_apply_update_and_undo() {
    let (temp, bridge, folder) = isolated();
    let path = temp.path().join("First art.png");
    image::RgbaImage::from_pixel(70, 52, image::Rgba([220, 51, 49, 255]))
        .save(&path)
        .unwrap();
    let mut first = NativeBridge::sticker_layer_from_file(&path).unwrap();
    assert_eq!(first.name, "First art");
    fs::remove_file(path).unwrap();
    first.offset_x = -10.5;
    first.offset_y = 2.5;
    first.rotation_deg = Some(-37.0);
    first.opacity = 0.81;
    let second = NativeBridge::prepare_sticker_layer(&StickerLayer {
        name: "Test emoji".into(),
        data_url: color_icons::encode_png_data_url(&image::RgbaImage::from_pixel(
            56,
            76,
            image::Rgba([63, 69, 224, 255]),
        ))
        .unwrap(),
        selected_emoji: Some("🧪".into()),
        scale: 0.29,
        offset_x: 8.0,
        offset_y: 0.5,
        rotation_deg: Some(63.0),
        ..Default::default()
    })
    .unwrap();
    let mut design = DesignOptions {
        sticker_layers: Some(vec![first, second]),
        ..Default::default()
    };
    let before = NativeBridge::preview_design_canvas(&design).unwrap();
    let saved = bridge.save_design(&design).unwrap();
    let ico_bytes = fs::read(&saved.file_path).unwrap();
    assert_eq!(
        icon_convert::decode_image_bytes_sniffed(&ico_bytes).unwrap(),
        before
    );
    let applied = bridge.apply_design(&folder, &design, false, true).unwrap();
    assert_eq!(applied.succeeded, 1);
    assert_eq!(
        fs::read(folder.join(undo::PORTABLE_ICON_FILENAME)).unwrap(),
        ico_bytes
    );
    let paths = bridge.store().paths.clone();
    drop(bridge);

    let bridge = NativeBridge::open_with_paths(paths).unwrap();
    let applied_state = bridge.current_design(&folder).unwrap();
    let reloaded =
        NativeBridge::load_design(applied_state.design_json.as_deref().unwrap()).unwrap();
    assert_eq!(reloaded.sticker_layers, design.sticker_layers);
    assert_eq!(
        NativeBridge::preview_design_canvas(&reloaded).unwrap(),
        before
    );

    let stack = design.sticker_layers.as_mut().unwrap();
    stack.swap(0, 1);
    stack[1].offset_x = -18.0;
    let after = NativeBridge::preview_design_canvas(&design).unwrap();
    assert_ne!(after, before);
    let updated = bridge.update_saved_design(&saved.id, &design, "").unwrap();
    assert_eq!(updated.id, saved.id);
    assert_eq!(fs::read(&saved.file_path).unwrap(), ico_bytes);
    assert_eq!(
        fs::read(folder.join(undo::PORTABLE_ICON_FILENAME)).unwrap(),
        ico_bytes
    );
    let result = bridge
        .apply_library(&folder, &updated.id, false, true)
        .unwrap();
    assert_eq!(
        png_pixels(&bridge.current_icon_preview(&folder).unwrap().unwrap()),
        after
    );
    assert_eq!(
        bridge.undo(Some(&result.operation_id)).unwrap().status,
        "completed"
    );
    assert_eq!(
        png_pixels(&bridge.current_icon_preview(&folder).unwrap().unwrap()),
        before
    );
}

#[test]
fn native_layers_reopen_with_exact_preview_save_apply_and_undo_pixels() {
    let (temp, bridge, folder) = isolated();
    let cover_path = temp.path().join("wide cover.png");
    let cover = image::RgbaImage::from_fn(80, 40, |x, y| {
        image::Rgba([x as u8 * 3, y as u8 * 6, 170, 255])
    });
    cover.save(&cover_path).unwrap();
    let sticker = image::RgbaImage::from_pixel(40, 40, image::Rgba([240, 150, 22, 245]));
    let text = image::RgbaImage::from_fn(256, 256, |x, y| {
        if (140..157).contains(&x) && (125..155).contains(&y) {
            image::Rgba([245, 249, 255, 255])
        } else {
            image::Rgba([0, 0, 0, 0])
        }
    });
    let design = NativeBridge::prepare_design(&DesignOptions {
        custom_cover_path: Some(path_text(&cover_path).unwrap().to_owned()),
        cover_fit_mode: Some("contain".into()),
        cover_scale: Some(1.25),
        cover_offset_x: Some(5.0),
        cover_rotation_deg: Some(35.5),
        sticker_data_url: Some(color_icons::encode_png_data_url(&sticker).unwrap()),
        selected_emoji: Some("🧪".into()),
        sticker_rotation_deg: Some(22.0),
        text_overlay_data_url: Some(color_icons::encode_png_data_url(&text).unwrap()),
        text_scale: Some(1.7),
        text_offset_x: Some(4.5),
        text_offset_y: Some(12.75),
        text_rotation_deg: Some(-47.0),
        ..Default::default()
    })
    .unwrap();
    fs::remove_file(cover_path).unwrap();

    let before = NativeBridge::preview_design_canvas(&design).unwrap();
    assert_eq!(
        png_pixels(&NativeBridge::preview_design(&design).unwrap()),
        before
    );
    let saved = bridge.save_design_with_badge(&design, "Roadmap").unwrap();
    bridge.set_favorite(&saved.id, true).unwrap();
    let saved_ico = fs::read(&saved.file_path).unwrap();
    assert_eq!(
        icon_convert::decode_image_bytes_sniffed(&saved_ico).unwrap(),
        before
    );
    let applied = bridge
        .apply_library(&folder, &saved.id, false, true)
        .unwrap();
    assert_eq!(applied.status, "completed");
    assert_eq!(
        fs::read(folder.join(undo::PORTABLE_ICON_FILENAME)).unwrap(),
        saved_ico
    );
    let paths = bridge.store().paths.clone();
    drop(bridge);

    let bridge = NativeBridge::open_with_paths(paths).unwrap();
    let reopened = bridge.current_design(&folder).unwrap();
    let document = reopened.design_json.as_deref().unwrap();
    let mut reloaded = NativeBridge::load_design(document).unwrap();
    assert_eq!(
        NativeBridge::badge_text(document).as_deref(),
        Some("Roadmap")
    );
    assert_eq!(reloaded.selected_emoji.as_deref(), Some("🧪"));
    assert_eq!(reloaded.cover_rotation_deg, Some(35.5));
    assert_eq!(reloaded.sticker_rotation_deg, Some(22.0));
    assert_eq!(reloaded.text_offset_y, Some(12.75));
    assert_eq!(reloaded.text_rotation_deg, Some(-47.0));
    assert_eq!(reloaded.text_overlay_data_url, design.text_overlay_data_url);
    assert_eq!(
        NativeBridge::preview_design_canvas(&reloaded).unwrap(),
        before
    );

    reloaded.text_rotation_deg = Some(75.0);
    reloaded.text_scale = Some(2.2);
    let after = NativeBridge::preview_design_canvas(&reloaded).unwrap();
    assert_ne!(before, after);
    let updated = bridge
        .update_saved_design(&saved.id, &reloaded, "Roadmap")
        .unwrap();
    assert_eq!(updated.id, saved.id);
    assert!(updated.is_favorite);
    assert_ne!(updated.file_path, saved.file_path);
    assert_eq!(fs::read(&saved.file_path).unwrap(), saved_ico);
    assert_eq!(
        fs::read(folder.join(undo::PORTABLE_ICON_FILENAME)).unwrap(),
        saved_ico
    );
    let current = bridge.current_design(&folder).unwrap().design_json.unwrap();
    assert_eq!(
        NativeBridge::load_design(&current)
            .unwrap()
            .text_rotation_deg,
        Some(-47.0)
    );

    let applied = bridge
        .apply_library(&folder, &updated.id, false, true)
        .unwrap();
    assert_eq!(
        png_pixels(&bridge.current_icon_preview(&folder).unwrap().unwrap()),
        after
    );
    assert_eq!(
        bridge.undo(Some(&applied.operation_id)).unwrap().status,
        "completed"
    );
    assert_eq!(
        png_pixels(&bridge.current_icon_preview(&folder).unwrap().unwrap()),
        before
    );
    let restored = bridge.current_design(&folder).unwrap().design_json.unwrap();
    assert_eq!(
        NativeBridge::load_design(&restored)
            .unwrap()
            .text_rotation_deg,
        Some(-47.0)
    );
    assert_eq!(bridge.redo().unwrap().status, "completed");
    assert_eq!(
        png_pixels(&bridge.current_icon_preview(&folder).unwrap().unwrap()),
        after
    );
}

#[test]
fn legacy_transform_defaults_remain_neutral_without_inventing_legacy_text_art() {
    let image = image::RgbaImage::from_pixel(20, 30, image::Rgba([170, 44, 200, 255]));
    let url = color_icons::encode_png_data_url(&image).unwrap();
    let mut doc = json!({
        "version": 1, "hue": 170.0,
        "coverDataUrl": url,
        "coverScale": 1.4, "coverOffsetX": 17.0, "coverOffsetY": -12.0,
        "selectedEmoji": null
    });
    let legacy = NativeBridge::load_design(&doc.to_string()).unwrap();
    assert_eq!(legacy.cover_scale, Some(1.4));
    assert_eq!(legacy.cover_offset_x, Some(17.0));
    assert_eq!(legacy.cover_offset_y, Some(-12.0));
    assert_eq!(legacy.cover_rotation_deg, None);
    assert_eq!(legacy.text_scale, None);
    assert_eq!(legacy.text_rotation_deg, None);
    doc["badgeText"] = json!("Legacy Type");
    doc["badgeFont"] = json!("A user-selected system font");
    doc["badgeItalic"] = json!(true);
    assert!(
        NativeBridge::load_design(&doc.to_string())
            .unwrap_err()
            .contains("original editor")
    );

    let native_emoji_without_raster = json!({
        "version": 1, "nativeDesignerVersion": 1, "hue": 170.0,
        "selectedEmoji": "🧪"
    });
    assert!(
        NativeBridge::load_design(&native_emoji_without_raster.to_string())
            .unwrap_err()
            .contains("Render the emoji")
    );
}

#[test]
fn invalid_transforms_do_not_create_an_icon_or_an_undo_entry() {
    let (_tmp, bridge, folder) = isolated();
    let design = DesignOptions {
        text_scale: Some(0.0),
        ..Default::default()
    };
    assert!(bridge.apply_design(&folder, &design, false, true).is_err());
    assert!(bridge.save_design(&design).is_err());
    assert!(!folder.join("desktop.ini").exists());
    assert!(!folder.join(undo::PORTABLE_ICON_FILENAME).exists());
    assert!(!bridge.history().unwrap().can_undo);
    assert!(bridge.library(&LibraryQuery::default()).unwrap().is_empty());
}

#[test]
fn legacy_brush_color_is_not_a_raster_tint_but_native_tint_roundtrips() {
    let legacy = json!({
        "version": 1, "hue": 240.0, "stickerTintHex": "#FFFFFF",
        "customStickerDataUrl": color_icons::get_default_folder_preview().unwrap()
    });
    let mut design = NativeBridge::load_design(&legacy.to_string()).unwrap();
    assert!(design.sticker_tint_hex.is_none());
    design.sticker_tint_hex = Some("#FF5533".to_owned());
    let saved = design_document(&design, "").unwrap();
    let loaded = NativeBridge::load_design(&saved).unwrap();
    assert_eq!(loaded.sticker_tint_hex, design.sticker_tint_hex);
}

#[test]
fn stored_design_never_dereferences_paths_or_fetches_urls() {
    let mut doc = json!({"version":1,"hue":44.0,"customCoverPath":"not-allowed.png"});
    assert!(NativeBridge::load_design(&doc.to_string()).is_err());
    assert!(inline_snapshot(&doc.to_string()).is_err());
    doc["coverDataUrl"] = json!("https://example.invalid/photo.png");
    assert!(NativeBridge::load_design(&doc.to_string()).is_err());
    doc["coverDataUrl"] = json!(color_icons::get_default_folder_preview().unwrap());
    let design = NativeBridge::load_design(&doc.to_string()).unwrap();
    assert!(design.custom_cover_path.is_none());
    assert!(
        !inline_snapshot(&doc.to_string())
            .unwrap()
            .contains("not-allowed")
    );
    doc["badgeText"] = json!("Legacy layout");
    assert!(NativeBridge::load_design(&doc.to_string()).is_err());
}

#[test]
fn offline_lock_still_allows_local_pack_with_provenance() {
    let (_tmp, bridge, _folder) = isolated();
    assert!(bridge.settings().unwrap().disable_all_online_providers);
    let dir = bridge.store().paths.offline_packs_dir().join("offline");
    fs::create_dir(&dir).unwrap();
    let path = dir.join("art.ico");
    fs::write(
        &path,
        color_icons::build_preset_ico_bytes(168., 0.5, 0.5).unwrap(),
    )
    .unwrap();
    let mut manifest = json!({
        "collection_id":"saved", "title":"Offline pack", "folder_path":dir, "downloaded_at":0, "icon_count":1,
        "source_name":"Original artwork", "license_note":"MIT", "icons":[
            {"id":"art","name":"Art","file_name":"art.ico","file_path":path}
        ]
    });
    fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
    let saved = bridge.save_offline_icon("saved", "art").unwrap();
    assert!(saved.attribution.unwrap().contains("MIT"));
    assert!(bridge.settings().unwrap().disable_all_online_providers);
    manifest["icons"][0]["file_name"] = json!("../art.ico");
    fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
    assert!(bridge.save_offline_icon("saved", "art").is_err());
}

#[test]
fn bulk_import_cancel_before_worker_start_keeps_library_unchanged() {
    let (tmp, bridge, _) = isolated();
    let source = tmp.path().join("incoming");
    fs::create_dir(&source).unwrap();
    let icon = source.join("work.png");
    image::RgbaImage::from_pixel(32, 32, image::Rgba([40, 80, 120, 255]))
        .save(&icon)
        .unwrap();
    let options = BulkImportOptions {
        paths: vec![path_text(&source).unwrap().to_owned()],
        preserve_folder_collections: true,
        ..Default::default()
    };
    let initial_collections = bridge.collections().unwrap().len();

    // Model an immediate UI click before the background worker is polled.
    let job = bridge.for_library_job();
    job.clone().cancel();
    let report = job.import_files(&options).unwrap();
    assert!(
        report.cancelled,
        "worker ignored early cancellation: {report:?}"
    );
    assert_eq!(report.total_discovered, 0);
    assert_eq!(report.imported_count, 0);
    assert!(report.created_collections.is_empty());
    assert!(bridge.library(&LibraryQuery::default()).unwrap().is_empty());
    assert_eq!(bridge.collections().unwrap().len(), initial_collections);

    // A previously cancelled job must not poison a fresh request.
    let next = bridge.for_library_job().import_files(&options).unwrap();
    assert!(!next.cancelled);
    assert_eq!(next.imported_count, 1);
}

#[test]
fn builtin_install_cancel_before_worker_start_keeps_packs_unchanged() {
    let (_tmp, bridge, _) = isolated();
    let pack_id = "developer-essentials";
    let initial_collections = bridge.collections().unwrap().len();

    let job = bridge.for_library_job();
    job.clone().cancel();
    let report = job.install_builtin(pack_id).unwrap();
    assert_eq!(report.status, "cancelled");
    assert_eq!(report.imported_count, 0);
    assert!(bridge.installed_packs().unwrap().is_empty());
    assert!(bridge.library(&LibraryQuery::default()).unwrap().is_empty());
    assert_eq!(bridge.collections().unwrap().len(), initial_collections);

    let next = bridge.for_library_job().install_builtin(pack_id).unwrap();
    assert_eq!(next.status, "installed");
    assert!(next.imported_count > 0);
}

#[test]
fn installing_a_builtin_twice_does_not_duplicate_the_collection() {
    let (_tmp, bridge, _folder) = isolated();
    let packs = bridge.builtin_packs().unwrap();
    let pack = &packs[0];
    assert_eq!(
        bridge.install_builtin(&pack.id).unwrap().status,
        "installed"
    );
    assert_eq!(bridge.install_builtin(&pack.id).unwrap().status, "skipped");
    assert_eq!(
        bridge.library(&LibraryQuery::default()).unwrap().len(),
        pack.icon_count
    );
    assert!(!bridge.collections().unwrap().is_empty());
}

#[test]
fn context_menu_config_and_pins_roundtrip_through_bridge() {
    let (_tmp, bridge, _folder) = isolated();
    let presets = NativeBridge::presets();
    bridge.save_color(&presets[0]).unwrap();
    bridge.save_color(&presets[1]).unwrap();
    let saved_icons = bridge.library(&LibraryQuery::default()).unwrap();
    let first = &saved_icons[0];
    let second = &saved_icons[1];
    let mut cfg = bridge.context_menu_config().unwrap();
    cfg.menu_title = "Studio Folder Menu".into();
    cfg.max_pinned_icons = 12;
    cfg.enabled_presets = vec![crate::cli::preset_id_from_name(&presets[0].name)];
    cfg.include_import_action = false;
    cfg.custom_pin_titles
        .insert(first.id.clone(), "Primary".into());
    let saved = bridge.save_context_menu_config(&cfg).unwrap();
    assert_eq!(saved.menu_title, "Studio Folder Menu");
    assert_eq!(saved.max_pinned_icons, 12);
    assert!(!saved.include_import_action);
    assert_eq!(
        saved.custom_pin_titles.get(&first.id).map(String::as_str),
        Some("Primary")
    );
    bridge.set_icon_pinned(&first.id, true).unwrap();
    bridge.set_icon_pinned(&second.id, true).unwrap();
    bridge
        .reorder_pinned_icons(&[second.id.clone(), first.id.clone()])
        .unwrap();
    let listed = bridge.library(&LibraryQuery::default()).unwrap();
    let first_order = listed
        .iter()
        .find(|i| i.id == first.id)
        .unwrap()
        .pinned_order;
    let second_order = listed
        .iter()
        .find(|i| i.id == second.id)
        .unwrap()
        .pinned_order;
    assert_eq!((second_order, first_order), (Some(1), Some(2)));
    bridge.set_icon_pinned(&second.id, false).unwrap();
    let listed = bridge.library(&LibraryQuery::default()).unwrap();
    assert!(
        listed
            .iter()
            .find(|i| i.id == second.id)
            .unwrap()
            .pinned_order
            .is_none()
    );
}

#[test]
fn export_icons_as_png_writes_unique_files_and_skips_non_exportable() {
    let (dir, bridge, _folder) = isolated();
    let presets = NativeBridge::presets();
    bridge.save_color(&presets[0]).unwrap();
    bridge.save_color(&presets[1]).unwrap();
    let listed = bridge.library(&LibraryQuery::default()).unwrap();
    assert_eq!(listed.len(), 2);
    let ids: Vec<String> = listed.iter().map(|i| i.id.clone()).collect();
    let out_dir = dir.path().join("exported_pngs");
    let report = bridge.export_icons_as_png(&ids, &out_dir).unwrap();
    assert_eq!(report.exported, 2);
    assert_eq!(report.skipped, 0);
    let pngs: Vec<_> = fs::read_dir(&out_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("png"))
        .collect();
    assert_eq!(pngs.len(), 2);
}
