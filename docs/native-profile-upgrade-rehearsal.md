# v0.4.1 → native: cold profile rehearsal

Run this from the repository root (with dependencies cached):

```sh
cargo test --locked --offline --no-default-features --manifest-path src-tauri/Cargo.toml --test phase6_profile_upgrade_e2e -- --nocapture
```

Use the test exit code **and** both `PROFILE_REHEARSAL` JSON lines. Each
line identifies one generated layout, the schema, file count, backup and
rollback result, and unresolved browser keys. A pass means **fixture data
only**. `production_admitted` must stay `false`. There is no path argument,
installer, registry action, downloaded icon, user profile or browser input.
Temporary files, including parked edits, expire when the test ends.

## What the test does

1. Creates installed-style `Local/com.folderpainter.app` and portable
   `Portable/data` fixtures independently. Seeds schema 5 via shared storage,
   a v1 design with a managed cover and multi-size ICO, a collection, pin,
   favorite, menu title, settings and a portable INI override. It applies
   the icon to a Unicode folder **outside** app data with an existing
   UTF-16 `desktop.ini`. That disposable folder is part of the lab snapshot.
2. Inventories directories and SHA-256s of every file, moves the original
   to backup and builds a separate copy at the same absolute paths. The
   backup is never opened as a database. Unexpected links, browser trees,
   SQLite sidecars, changed bytes, unknown schema, failed integrity or
   foreign-key checks and pending history block the fixture gate. SQLite's
   ordinary read-only open can create WAL/SHM files. The `immutable=1`
   check is only for this cold, private, sidecar-free test copy.
3. Uses `NativeBridge` to read preferences and the saved design, verify
   256/48/32/16px ICO frames, undo and redo the old entry, recolor **a copy**,
   apply it and reopen the store. Tests portable and absolute icon references.
4. Verifies the backup, parks the edited tree separately, restores the exact
   original bytes, reopens through shared storage and repeats Undo/Redo.
   The parked native data must remain unchanged. A corrupt backup must
   stop rollback **before** moving the edited tree.

Source boundary: v0.4.1 (`79b34744067e1ca53de5ae44e686dc79c029ac12`)
and native `a95badf969ce1389b47c634d95b596189373eb70` share the same
`src-tauri/src/storage/{db,design,paths,portable}.rs` blobs. This uses
the candidate engine to generate a compatible fixture, **not** the old
executable or a captured old database. Recheck the seed against the tag if
the writers change. Keep the six legacy key names in the source audit in
sync with [the preference inventory](native-legacy-preferences.md). These
keys are detected in source, not read from WebView. Unknown does not mean
empty, especially for custom templates that were never saved in My Icons.

## Still required before admitting an installed profile

On an isolated supported Windows desktop with disposable users, exercise
the actual v0.4.1 installed and portable builds separately. Create a real
saved design, a WebView-only preset, menu customization, Undo history and
an unrelated file in the target. Record old state and take a VM snapshot.
Test only the approved lab upgrade path. Check startup, old and new icons,
Explorer launch, preferences, old Undo/Redo, rollback after a native-only
edit, and reopening v0.4.1. Explicitly account for the template in the old
UI; don't scrape the browser profile. Check the subsequent signed update
separately. This fixture cannot establish shell registration, ACLs, stream
or attribute preservation, real process locks, signed upgrades, crash-safe
recovery, or preservation of unrelated changes on a live device. Never
replace a user's target folder with a snapshot as in this disposable lab.
