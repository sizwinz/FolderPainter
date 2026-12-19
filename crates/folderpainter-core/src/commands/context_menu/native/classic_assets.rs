//! Classic menu asset replacement. The registry is not touched here.
use std::{fs, path::Path};

/// Keep the primary failure, and give the user the recovery copy's location
/// if the attempted repair also fails. The backup must not be discarded.
fn activation_error(primary: String, backup: &Path, restore: Result<(), String>) -> String {
    match restore {
        Ok(()) => primary,
        Err(reason) => format!(
            "{primary}. Restoring previous Explorer assets failed (backup kept at {}): {reason}",
            backup.display()
        ),
    }
}

pub(super) fn swap_staged_assets(
    ctx: &Path,
    stage_dir: &Path,
    backup_dir: &Path,
) -> Result<(), String> {
    fs::create_dir_all(backup_dir)
        .map_err(|e| format!("Cannot create Explorer asset backup directory: {e}"))?;
    let live_icons = ctx.join("icons");
    let backup_icons = backup_dir.join("icons");
    let staged_icons = stage_dir.join("icons");
    let live_menu = ctx.join("menu.json");
    let backup_menu = backup_dir.join("menu.json");
    let staged_menu = stage_dir.join("menu.json");

    if live_icons.exists() {
        fs::rename(&live_icons, &backup_icons)
            .map_err(|e| format!("Cannot back up previous Explorer icons: {e}"))?;
    }
    if live_menu.exists()
        && let Err(err) = fs::rename(&live_menu, &backup_menu)
    {
        let restore = if backup_icons.exists() {
            fs::rename(&backup_icons, &live_icons)
                .map_err(|e| format!("Cannot restore previous Explorer icons: {e}"))
        } else {
            Ok(())
        };
        return Err(activation_error(
            format!("Cannot back up previous Explorer menu manifest: {err}"),
            backup_dir,
            restore,
        ));
    }
    if let Err(err) = fs::rename(&staged_icons, &live_icons) {
        return Err(activation_error(
            format!("Cannot activate staged Explorer icons: {err}"),
            backup_dir,
            restore_swapped_assets(ctx, backup_dir),
        ));
    }
    if let Err(err) = fs::rename(&staged_menu, &live_menu) {
        return Err(activation_error(
            format!("Cannot activate staged Explorer menu manifest: {err}"),
            backup_dir,
            restore_swapped_assets(ctx, backup_dir),
        ));
    }
    Ok(())
}

pub(super) fn restore_swapped_assets(ctx: &Path, backup_dir: &Path) -> Result<(), String> {
    let live_icons = ctx.join("icons");
    let backup_icons = backup_dir.join("icons");
    let live_menu = ctx.join("menu.json");
    let backup_menu = backup_dir.join("menu.json");

    if live_menu.exists() {
        fs::remove_file(&live_menu)
            .map_err(|e| format!("Cannot remove failed menu manifest: {e}"))?;
    }
    if live_icons.exists() {
        fs::remove_dir_all(&live_icons)
            .map_err(|e| format!("Cannot remove failed icons directory: {e}"))?;
    }
    if backup_icons.exists() {
        fs::rename(&backup_icons, &live_icons)
            .map_err(|e| format!("Cannot restore previous Explorer icons: {e}"))?;
    }
    if backup_menu.exists() {
        fs::rename(&backup_menu, &live_menu)
            .map_err(|e| format!("Cannot restore previous Explorer menu manifest: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check_activation_failure(root: &Path, fail_restore: bool) {
        let stage = root.join("stage");
        let backup = root.join("backup");
        fs::create_dir(&stage).unwrap();
        fs::create_dir(root.join("icons")).unwrap();
        fs::write(root.join("icons/old.ico"), b"old icon").unwrap();
        fs::write(root.join("menu.json"), b"old menu").unwrap();
        if fail_restore {
            // A regular file in the directory slot deterministically makes
            // directory cleanup fail. No sharing violation or live hive needed.
            fs::write(stage.join("icons"), b"file instead of directory").unwrap();
        } else {
            fs::create_dir(stage.join("icons")).unwrap();
        }
        // Missing staged manifest: activation must fail after moving the icons.
        let error = swap_staged_assets(root, &stage, &backup).unwrap_err();
        assert!(error.contains("activate staged Explorer menu"), "{error}");
        if fail_restore {
            assert!(
                error.contains("Cannot remove failed icons directory"),
                "{error}"
            );
            assert!(error.contains(backup.to_str().unwrap()), "{error}");
            assert_eq!(fs::read(backup.join("icons/old.ico")).unwrap(), b"old icon");
            assert_eq!(fs::read(backup.join("menu.json")).unwrap(), b"old menu");
        } else {
            assert_eq!(fs::read(root.join("icons/old.ico")).unwrap(), b"old icon");
            assert_eq!(fs::read(root.join("menu.json")).unwrap(), b"old menu");
        }
    }

    #[test]
    fn failed_classic_activation_restores_both_original_assets() {
        let root = tempfile::tempdir().unwrap();
        check_activation_failure(root.path(), false);
    }

    #[test]
    fn failed_classic_activation_reports_recovery_error_and_surviving_backup() {
        let root = tempfile::tempdir().unwrap();
        check_activation_failure(root.path(), true);
    }
}
