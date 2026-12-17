# FolderPainter native migration: release gates

Develop the new Rust/GPUI app independently of the existing Tauri release. Keep existing installers, on-disk data, and Explorer registrations untouched until Windows parity is verified. Treat the existing app as the behavior reference, not the UX reference.

## First-use workflow

- Without a destination, show “Preview only,” not “Ready to paint.” With a destination, display the folder name and path, and distinguish the current icon from the preview.
- Changing a design updates the same preview that feeds the saved and applied icon. Preview and practice mode never write to a user's folder.
- Change only the selected folder by default. Recursive and multi-folder operations must show the scope and count before confirmation and prevent double submission.
- Name what changed and offer Undo when safe. Distinguish succeeded, skipped, rolled-back and failed folders. Keep Restore Default separate from Undo.
- Make focus visible and predictable; use text and shape as well as color. Keep the destination, scope and action reachable at compact widths.

## Compatibility checks

- Test on actual Windows with disposable folders: apply, restart the app and reopen Explorer, undo, redo, and restore. Include nested folders, Unicode paths, locked paths and portable mode.
- Preserve editable designer state and legacy presets; verify icon and pack imports and exports with fixtures from the current release.
- Use isolated data for preview builds; do not replace stable Explorer handlers or pin registrations. Verify interruption and recovery before sharing stable data.
- With Offline Lock enabled, verify metadata, preview, single and bulk save all block online requests. Existing offline packs must stay available. Preserve attribution.
- Verify keyboard navigation, screen-reader behavior and high-DPI rendering on Windows. Track startup and gallery performance on modest hardware.
- Do not change the stable installer, package update path or releases until the native launch and Explorer tests pass on Windows.
