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
- With online collections hidden or Windows offline, verify no new network fetches, and check that saved icons, installed packs, and cached Community artwork stay usable. Preserve attribution.
- Verify keyboard navigation, screen-reader behavior and high-DPI rendering on Windows. Track startup and gallery performance on modest hardware.
- Do not change the stable installer, package update path or releases until the native launch and Explorer tests pass on Windows.

### Step A: pack export and slow paths

- On a disposable Windows test account, open a reviewed pack export with Downloads present, absent, and redirected to a slow location. The app must remain responsive while resolving the initial directory. Choose a new path to export exactly the reviewed pack; cancel or close the app without creating an archive.
- The directory selection unit test does not cover the Windows save dialog or establish foreground latency. Record the Windows desktop result separately before signing off on this gate.

### Step A: cancel before a library worker starts

- Run `cargo test --manifest-path src-tauri/Cargo.toml --no-default-features --features bundled-catalog,personal-community-testing --locked --lib cancel_before_worker_start`. Both regressions must pass: an early Cancel changes neither the library nor installed packs; the next job can still complete.
- Verify the app's Cancel button and notice on Windows, with a disposable profile. The core tests do not exercise the GPUI dispatcher or dialog.

### Step A: text input

- Run the native `input::tests` cases for whole-grapheme committed edits, sanitized and oversized paste, composition commit/cancel, and bounded undo memory.
- On Windows, use Microsoft Pinyin and Japanese IME. Replace a selected word with preedit, cancel via Escape, and confirm the original selection and text survive. Then commit new text, undo, and check candidate placement in a scrolled field at 100%, 150%, and 200%. The model tests do not prove platform IME layout or accessibility.

### Step A: preserve desktop.ini on I/O failure

- Run the `shell::desktop_ini::tests` regressions on Windows, including locked-file write and removal failures, read-only replacement, and backup restoration. Assert that the original bytes and Windows attributes survive a failed operation.
- The old file is never deleted to retry replacement. If Windows cannot restore a recovery copy after a failed replacement, keep the copy and surface its path. Verify recovery on disposable folders, not on an installed user's files.

### Step A: defer launch-path validation

- On Windows, open an Explorer target from a slow or disconnected location and exercise a second launch while a dialog or operation is active. The window must stay responsive, retain intent order, and revalidate a deferred path before presenting it.
- Linux unit tests verify the queue behavior; only the Windows handoff test exercises the named pipe, and neither substitutes for real Explorer smoke testing.

### Step A: profile writer arbitration and interrupted recovery

This slice covers GPUI's existing mutation guards, mutable CLI commands, and admitted non-hook headless dispatch. Legacy Tauri GUI writes, legacy read-command bootstrap and installer registry hooks are not covered. Installed admission remains disabled.

- A writer lease on the actual profile must cover mutable startup and every write from GPUI, the CLI, retained Tauri entry points, Explorer and installer hooks. Acquire it before checking recovery or writing any asset, folder, SQLite or settings state; hold it through the last write. Use an OS-backed persistent sentinel outside purgeable cache, not the GUI launch pipe. Do not wait on the UI thread. Synchronous CLI writes may retry briefly, but timeout must preserve the CLI error contract and make no changes. Ordinary reads must remain available.
- Test separate GPUI instances and actual headless CLI processes contending on one profile, unrelated profiles proceeding, process exit and termination releasing the lease, and untouched files/history on timeout. Keep the existing concurrent success cases in phase 5, concurrent-read case in phase 3, and the phase 6 and launch contracts. A profile lock does not serialize two distinct profiles writing to the same external folder.
- The shipped v0.4.1 binary cannot honor a new lease, and its updater can skip intermediate releases. Prove that the old GUI, CLI and Explorer children are drained and cannot restart during the signed cutover. Keep admission disabled until that cold transition and rollback pass independently for installed and portable users.
- GPUI Keep leaves journals with pending rows open. It does not replay uncertain edits, add an Undo entry, or claim those rows were skipped. This safeguard is not a complete recovery workflow.
- An interrupted pending row is not necessarily unchanged. Record directory identity, original bytes and attributes, and intended icon or link before mutating disk. Verify file presence and bytes, attributes, portable ICO and link after writing; unreadable does not mean absent. Finalize only changes that match the recorded intent. Leave ambiguous legacy entries for review rather than replaying by path or counting them as skipped. Exercise interruption in Apply, Undo and Redo, and prove no schema change breaks the old profile or rollback.

### Step A: interrupted Redo quarantine

This is not automated recovery. Redo records a marker in the existing SQLite metadata before changing any folder. A successful commit moves the stack and updates the item records while clearing the marker in one transaction. A preflight refusal creates no marker. Failure after marking can leave some files changed; retry, recovery by path, and new tracked folder changes stay blocked on reopen. A missing or moved History record must produce a warning, not clear the marker. No SQLite schema version changed.

- Run `cargo test --locked --no-default-features --manifest-path src-tauri/Cargo.toml --lib test_redo_` on Windows. The fixtures cover commit failure, refusal to replay, preflight failure, and reopening the database. A passing fixture is not a release gate.
- On disposable Windows 10/11 profiles, verify ordinary Redo and separately interrupt before the first folder write and after a file change but before History commits. Include a portable icon and a folder with unrelated `desktop.ini` settings. Record the executable SHA, before/after file bytes and attributes, and the stack and marker after reopening. Check that retry, Keep and new writes do not modify either folder, and that no automatic rollback is reported.
- Automatic reconciliation still needs durable directory identity and verified before/after icon and link evidence. Interrupted Apply and Undo have separate gaps. Rehearse cold rollback from a verified pre-native backup; never reopen marked candidate data in v0.4.1, which ignores the marker. Keep installed admission blocked until the signed installed and portable Windows rehearsals pass.

## What the native Windows job actually verifies

The shared tests run with the native feature set (`--no-default-features --features bundled-catalog`).
They cover catalog attribution and rendering as well as the phase 2 library/migration,
phase 3 isolated Explorer/CLI, phase 4 pack and phase 5 persistence/concurrency
fixtures. The isolated Explorer tests are **not** an installed shell extension check.
The phase 5 manifest test checks compatibility with the existing packaging contract;
it does not install or sign a native replacement.

### Launch handoff is a code-level fixture

The rewrite branch's Windows job explicitly opts in to a two-process launch test.
It spawns a second copy of the test executable, uses a disposable synthetic
profile, and checks that the primary gets the expected, reviewable intent.
It does not start the application, access an installed profile, register
Explorer handlers, or prove Explorer context-menu behavior. The test is ignored
by default outside that internal workflow step. The installed application
and its write-capable headless startup remain blocked by profile admission.

### Window creation is a separate gate

Push and pull-request builds report **Not run** for the graphical test. Opt in with
the `smoke_test` workflow input only for a trusted revision, or on an unlocked
disposable Windows 10/11 desktop run this command from that revision's checkout:

```powershell
python -B native/tests/windows_smoke.py native/target/release/FolderPainter-GPUI.exe
```

Use a standard test account, Python 3.11+ and the matching x64 executable. The
harness checks for an input desktop and launches a byte-identical temporary copy
in portable mode. Noninteractive sessions, a hung process, errors or opening the
data directory fail the check. Hosted runners may not expose a graphical desktop;
a skipped or failed check is not a pass. A successful `--smoke-test` only confirms
GPUI opened a window and exited; it bypasses library startup and does not prove
first paint, input, migration or installed Explorer behavior.

Record the commit, EXE SHA-256 (not archive hash), Windows build, display scale
and observed result separately for each of these on clean disposable VMs:

- [ ] Launch normally offline, verify first paint and usable keyboard/pointer input, then restart.
- [ ] Test display scaling, selection handles and layered editing; save and reopen a test design.
- [ ] In My Icons, confirm only designs the user saved, created, or imported are listed. Find starter artwork and installed pack artwork under Icons & Packs instead.
- [ ] Open Icons & Packs → Community with a fresh test profile. At desktop size and at 150% display scale, confirm the grid fills the space available and visible reviewed thumbnails appear without clicking. Scroll and switch filters during loading; verify the visible tiles and selected preview do not jump back to a stale result.
- [ ] With a disposable folder selected, apply a Community icon without saving it first. Check History's icon change, then Undo. On a tile, confirm Save to My Icons and View original are keyboard-reachable and do not apply an icon. Go offline and verify the cached artwork still works.
- [ ] In the unsigned rewrite-branch ZIP, check all three sources are in one Community view. Verify Folder11 and Minecraft11 require their separate opt-ins and can fetch a user-selected icon. Neither source belongs in the installed build.
- [ ] Exercise the Explorer and recovery checks above on disposable folders.
- [ ] Independently rehearse installed and portable upgrade, rollback and future update handling.
      Do not substitute a green CI job for any unchecked row.
