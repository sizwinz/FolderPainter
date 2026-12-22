# FolderPainter native migration: release gates

Develop the new Rust/GPUI app independently of the existing Tauri release. Keep existing installers, on-disk data, and Explorer registrations untouched until Windows parity is verified. Treat the existing app as the behavior reference, not the UX reference.

For hand-tested Windows evidence, use the [cutover rehearsal checklist](windows-cutover-rehearsal.md). It separates isolated preview testing from signed upgrade and rollback.

## Release-candidate checks (no production changes)

- The [Windows installer packaging dry run](../../.github/workflows/native-installer-dry-run.yml)
  builds the GPUI/CLI and Explorer files into unsigned NSIS and both localized MSIs,
  then unpacks them without installing. Its receipt is packaging evidence only.
  The workflow neither uploads the installer files nor publishes anything.
- The [released portable profile rehearsal](../../native/tests/released_portable_profile.py)
  seeds a test folder and SQLite profile with the actual pinned v0.4.1 CLI on a
  GitHub-hosted Windows runner. It checks candidate reads and writes, then reopens
  a cold backup with the old CLI. This does not test the GPUI window, live Explorer,
  an installed profile, or any in-app update.
- [Offline staged preflight](native-update-preflight.md#batch-check-for-a-complete-staged-windows-release)
  checks the complete future package set with the existing public key. Test
  fixtures and unsigned CI packages do not qualify as a signed release candidate.
- Production remains blocked until safe installed startup, a production-signed
  v0.4.1-to-GPUI upgrade with data and Explorer continuity, cold rollback, and a
  GPUI-to-GPUI in-app update are demonstrated. Do not change the stable feed to run a test.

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

- Run `cargo test -p folderpainter-core --no-default-features --features bundled-catalog,personal-community-testing --locked --lib cancel_before_worker_start`. Both regressions must pass: an early Cancel changes neither the library nor installed packs; the next job can still complete.
- Verify the app's Cancel button and notice on Windows, with a disposable profile. The core tests do not exercise the GPUI dispatcher or dialog.

### Step A: text input

- Run the native `input::tests` cases for whole-grapheme committed edits, sanitized and oversized paste, composition commit/cancel, and bounded undo memory.
- On Windows, use Microsoft Pinyin and Japanese IME. Replace a selected word with preedit, cancel via Escape, and confirm the original selection and text survive. Then commit new text, undo, and check candidate placement in a scrolled field at 100%, 150%, and 200%. The model tests do not prove platform IME layout or accessibility.

### Step A: preserve desktop.ini on I/O failure

- Run the `shell::desktop_ini::tests` regressions on Windows, including locked-file write and removal failures, read-only replacement, and backup restoration. Assert that the original bytes and Windows attributes survive a failed operation.
- Tracked writes distinguish a missing `desktop.ini` from a verified empty one. The batch stops before changing folders if the observed file cannot be read, is not regular, or is a Windows reparse point. This does not reinterpret migrated rows with missing raw bytes. Cover the Unix-only refusal regression separately on Windows, including cloud placeholders where supported.
- Tracked Apply/Restore now recheck short-lived folder identity before mutation and in-process rollback. This detects a replacement already present at the same path. The check is not atomic with path-based writes and is not durable evidence for recovery after restart.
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

### Step A: interrupted Undo and Redo quarantine

This is not automated recovery. Undo and Redo record intent and durable recovery evidence in existing SQLite metadata (`app_meta`, schema v5 unchanged) before changing folders. A successful transaction updates the item records and stack and removes the marker and evidence together. A preflight refusal creates no marker. Failure after marking may leave files changed; retry, recovery by path, and new tracked writes stay blocked. History shows a read-only warning with the blocker reason, not an ordinary completed entry. An inconsistent record must fail closed. The schema version is unchanged.

- Verified at `a3afa20`: `Apply`/`Restore`/`Undo`/`Redo` now persist `DurableFolderIdentity`, before/after `desktop.ini` hashes and Windows attributes, folder attributes, portable `.ico` hashes/attributes, icon file SHA-256, and design links in `app_meta` (`folderpainter_recovery_evidence_v1:` / `folderpainter_recovery_after_v1:`) without bumping `PRAGMA user_version` past 5. Post-write `"applied"` items flush atomically with their observed state. Both `keep` and `rollback` refuse `"pending"` / `"failed"` / `"rollback_failed"` items and refuse missing/mismatched identity, bytes, attributes, or icon ownership; `rollback` never restores by path alone.
- Verified at `a3afa20` on Windows host (rustc `1.100.1-x86_64-pc-windows-msvc`): `cargo test --manifest-path native/Cargo.toml --locked --test history_transition_contract` (`8 passed, 0 failed`), `src-tauri` `--lib` (`213 passed`), `phase2`-`phase6` (`1+2+2+5+5 passed`), `native` unit tests (`94 passed, 1 ignored`), `launch_contract` (`12 passed, 1 ignored`).
- Undo refuses the whole batch, including Force, if History says a portable ICO existed but its bytes are missing. A verified empty file is different.
- Still blocked on disposable Windows 10/11 VMs (lab unavailable in this session; live user registry/profile untouched): real process-kill / power-loss testing during Apply/Undo/Redo, real Explorer icon cache verification, and cold rollback of a signed v0.4.1 (`79b3474`) profile. v0.4.1 ignores the markers and cooperative lock, so cold rollback must restore a verified pre-native backup.

### Step A: Classic Explorer repair is not admitted

Native Classic setup and removal refuse unverified existing registrations before changing the menu. A matching subset of expected values does not prove ownership. Keep installed admission disabled until live VM acceptance passes.

- Verified at `eaecb69`: `ClassicPlan` now snapshots all 3 Classic roots without following `REG_LINK` symlinks (`REG_OPTION_OPEN_LINK`), validates subkey segment length (`<= 255` UTF-16 code units), stages and readback-verifies the submenu tree before touching live keys, stages replacement icons and remapped `menu.json` in a sibling directory (`build_manifest_staged_with_config`), swaps with a backup directory, and restores both the exact prior registry snapshot (keys, value names, REG types, raw bytes) and prior assets if a commit or readback fails.
- Verified at `eaecb69` on Windows host: `phase3_explorer_cli_e2e` (`3 passed, 0 failed`, private-hive lifecycle plus overlong-key and injected mid-commit rollback), `context_menu::native::tests` (`9 passed, 0 failed`), `native` clippy with `--features installed-shell` clean, two-process `launch_contract` named-pipe handoff passed for both default and `installed-shell`, and `native/tests/test_windows_smoke.py` (`5 passed`).
- Note: `src-tauri` clippy under Rust `1.100.1` had 14 pre-existing `chunks_exact_to_as_chunks` lints at `eaecb69`; Step B (`aa79204`) fixed the 7 lib occurrences in `crates/folderpainter-core` so `cargo clippy -p folderpainter-native --locked --all-targets -- -D warnings` passes cleanly.
- Still blocked on disposable Windows 10/11 VMs: live Explorer repair across Explorer restart, graphical desktop `--smoke-test` + first paint + keyboard/pointer + 100%/150%/200% DPI + Microsoft Pinyin / Japanese IME, and signed `v0.4.1` (`79b3474`) -> GPUI upgrade and cold rollback (installed and portable separately).

### Step B: root Cargo workspace and `crates/folderpainter-core` (`aa79204`)

- Extracted shared logic (`cli`, `shell/`, `storage/`, `native_bridge`, pure `commands/`, and later `updater`) into `crates/folderpainter-core` in a root Cargo workspace (`members = ["crates/folderpainter-core", "native", "src-tauri"]`, `exclude = ["src-tauri/shell-ext"]`). Removed the `native -> src-tauri` dependency without altering SQLite schema v5, `desktop.ini`, or COM contracts.
- Measured dependency graph (`cargo tree --locked --edges normal,build --prefix none`):
  - `folderpainter-native`: `691` lines (unchanged from baseline), `0` `folderpainter`/`tauri`/`wry`/`webview2-com` edges.
  - `folderpainter-core --features bundled-catalog`: `276` lines (vs `270` pre-workspace headless `src-tauri`), `0` forbidden edges.
  - Windows crate versions intentionally left unforced: `folderpainter-core` uses `windows 0.60.0` / `windows-sys 0.61.2`, `folderpainter-native` uses `windows 0.60.0`, `0.62.2` / `windows-sys 0.61.2`.

### Step C: module splits and foreground I/O audit (`7120944`)

- Split `crates/folderpainter-core/src/native_bridge.rs` into `native_bridge.rs` (`1,150` lines), `native_bridge/scope.rs` (`172`), `native_bridge/design.rs` (`246`), and `native_bridge/tests.rs` (`1,440`).
- Split `native/src/main.rs` into `main.rs` (`1,603` lines), `studio_types.rs` (`184`), and `studio_commands.rs` (`644`). `native/src/input.rs` (IME/grapheme) and `native/src/launch.rs` were untouched.
- Foreground audit: startup preset swatch rendering (`main.rs:396-401`), design loading (`main.rs:667-670`), sticker/emoji rasterization (`main.rs:512-513,1027,1053,1102-1113`), and all bridge mutations run inside `cx.background_spawn` / `self.run(...)`. Embedded static images (`main.rs:299,301`) decode once during `Studio::new`.
- Contention finding (recorded, not suppressed): `CLI_WRITER_WAIT` is `5s` (`crates/folderpainter-core/src/cli.rs:1017`). During Step C, `phase5_production_quality_e2e::test_phase5_corrupt_inputs_concurrent_ops_and_legacy_settings_compatibility` hit exit code `1` on thread 3 while competing for disk I/O alongside the 1,000-icon test, then passed in isolation (`2.74s`) and in both subsequent full `phase5` runs (`30.80s` and `32.12s`). Do not mask this without measuring real Windows multi-process CLI latency.

### Step D: local parity, packaging contracts, and signed updater core (`d901dd8`, `30c9eb7`, `130755a`, `19fcb9d`)

- **Build scripts & CI (`d901dd8`):** Fixed `scripts/build-portable.ps1` to resolve `CARGO_TARGET_DIR\release` or workspace root `target\release` (instead of stale `src-tauri\target\release`), updated `.github/workflows/ci.yml` cache workspace to `. -> target` and added `folderpainter-core` lib tests, and extended `tests/release-version.test.mjs` to check `crates/folderpainter-core/Cargo.toml` and `native/Cargo.toml`.
- **10-locale i18n parity (`30c9eb7`):** Added build-time parser in `native/build.rs` generating sorted static tables from canonical `src/lib/zh.ts` and `src/lib/locales/*.ts` (807 keys each, build fails on drift or duplicate keys), `native/src/i18n.rs` (`en`, `zh-CN`, `zh-TW`, `ja`, `ko`, `es`, `fr`, `de`, `pt-BR`, `ru`, exact `normalize_language` matching `src/lib/i18n.tsx`), a Settings Language selector, and `.github/workflows/native-windows.yml` path triggers. Partial UI wiring only: `settings_view` matching keys are translated; remaining GPUI-only strings outside Settings still need translation keys before claiming full localized UI parity.
- **Signed updater core (`130755a`):** Added read-only `crates/folderpainter-core/src/updater.rs` reusing `base64`, `minisign-verify`, and `semver` already in `Cargo.lock` (`folderpainter-native` tree: `694` lines, `0` forbidden edges). Matches `tauri-plugin-updater` v2 manifest schema, production pubkey/endpoint constants from `src-tauri/tauri.conf.json`, minisign Ed25519 verification, signed `version:` trusted-comment anti-downgrade check, HTTPS-only URLs, Offline Lock refusal, and portable-vs-installer fallback blocking (`Portable` never falls back to `windows-x86_64`). No production feed change, download execution, or UI auto-update button is enabled until signed VM rehearsal passes.
- **Packaging contract tests (`19fcb9d`):** Added `tests/packaging-contract.test.mjs` asserting NSIS (`currentUser`, `hooks.nsh`), WiX MSI (`upgradeCode: dfb90a72-8879-5cf7-9972-9b28e88c46ca`, `allowDowngrades: false`), MSIX sparse package (`Executable="folderpainter.exe"`, `folderpainter_shell_ext.dll`, CLSID `6C4D7F10-8A2B-4E91-9D34-3A91C0B10001`), portable script, and updater constants.
- **Cutover binary-name requirement (not yet switched):** `src-tauri/windows/hooks.nsh:2,7`, `src-tauri/msix/AppxManifest.xml:43`, and `src-tauri/shell-ext/src/lib.rs:159` all expect `folderpainter.exe`. `native/Cargo.toml:10` still builds `FolderPainter-GPUI.exe` while previewing alongside legacy Tauri (`src/` and `src-tauri/src/tauri_shell.rs` remain intact).
- **Verified at `19fcb9d` on Windows host (`rustc 1.100.1-x86_64-pc-windows-msvc`):**
  - `node --test tests/packaging-contract.test.mjs tests/frontend-regression.test.mjs tests/release-version.test.mjs`: `20 passed, 0 failed`
  - PowerShell AST parse check on `scripts/build-portable.ps1` and `src-tauri/scripts/build-context-menu.ps1`: passed
  - `cargo fmt --manifest-path Cargo.toml -- --check`: passed
  - `cargo clippy -p folderpainter-native --locked --features installed-shell --all-targets -- -D warnings`: passed (`0` warnings)
  - `cargo test -p folderpainter-core --locked --features bundled-catalog --lib updater::tests`: `4 passed, 0 failed` (prior full core lib at `7120944`: `197 passed, 0 failed`)
  - `cargo test -p folderpainter-native --locked --bin FolderPainter-GPUI`: `96 passed, 0 failed, 1 ignored` (at `30c9eb7`)
  - `cargo test -p folderpainter-native --locked --test launch_contract --test history_transition_contract`: `12 passed, 1 ignored` + `8 passed, 0 failed`
  - `cargo test --manifest-path src-tauri/shell-ext/Cargo.toml --locked`: `8 passed, 0 failed` (2 pre-existing `Atomic::fetch_update` deprecation warnings)
  - `cargo test --manifest-path src-tauri/Cargo.toml --locked --no-default-features --features bundled-catalog --no-fail-fast --test phase2_library_e2e --test phase3_explorer_cli_e2e --test phase4_icon_packs_e2e --test phase5_production_quality_e2e --test phase6_profile_upgrade_e2e`: `1 + 3 + 2 + 5 + 5 = 16 passed, 0 failed`
  - Skipped in this session: live disposable Windows 10/11 VM checks (unavailable), graphical `--smoke-test`, real signing/publishing, and production feed updates.

### Cutover follow-up: additional checks, not release approval

- Classic Explorer repair now surfaces the recovery copy if the attempted asset restore also fails. The two filesystem regressions do not cover loss of the process or a live registry repair.
- The installed-shell workflow stages both binaries under the legacy portable filenames in disposable runner storage and tests version output, admission refusal and v5 portable profile relocation. See [portable layout rehearsal](native-portable-layout-rehearsal.md). This does not exercise a v0.4.1 install or an interactive GPUI window.
- The GPUI rail, paint controls, common library screens, import confirmation, and remaining primary views/dialogs (`folder_list`, `gallery_grid`, `history_icons`, `library_admin`, `packs_local`, `history_conflict`, `legacy_review`, `about`) now use the shared 10-locale tables (64 additional keys added across all 9 non-English files). Verify long labels at 150% scaling and review any remaining long prose/dynamic backend messages.
- PR #10 (`68ffbee`, non-RGBA PNG ICO import) is already superseded cleanly on `rewrite/gpui` by `prepare_local_icon_payload_from_bytes` / `normalize_local_ico_pngs` in `crates/folderpainter-core/src/commands/icon_convert.rs`, which normalizes local imports to canonical RGBA8 while keeping `Strict` validation for packs and gallery downloads.
- `About` now includes an explicit-click, Offline-Lock-gated, read-only `Check for updates` button and `Open Releases` link (no startup timer, no download or installer execution while installed admission remains disabled).
- Run [native update preflight](native-update-preflight.md) on each signed candidate. It verifies bounded payloads and binds the signed version and filename to the expected package family; it never installs. The stock v0.4.1 client will not automatically use a staging manifest. Record the update path actually tested.

### Upgrade and rollback rehearsal matrix (blocked on disposable Windows 10/11 VMs)

Use the actual `v0.4.1` release (`79b3474`), not moving `main`. Never test against Sahaj's live registry or profile.

| Path | Steps to execute on disposable Windows 10/11 VM | Pass criteria | Status |
| --- | --- | --- | --- |
| Installed NSIS (`v0.4.1` -> signed GPUI #1 -> GPUI #2) | Install `FolderPainter_0.4.1_x64-setup.exe`, create custom colors, editable designs, History entries, and Classic Explorer menu. Back up `%LocalAppData%\com.folderpainter.app`. Serve signed GPUI #1 `latest.json` on a staging/local HTTPS endpoint (do not alter production feed). Trigger `v0.4.1` updater, then repeat to GPUI #2. | Existing SQLite v5 profile opens intact, `hooks.nsh` runs cleanly with drained processes, Classic Explorer menu works after Explorer restart, GPUI #2 updates via minisign + `version:` binding. | Blocked (no VM / no signed GPUI artifact) |
| Installed MSI (`v0.4.1` -> signed GPUI #1 -> GPUI #2) | Same as NSIS using `en-US` and `zh-CN` MSI (`upgradeCode` `dfb90a72-8879-5cf7-9972-9b28e88c46ca`, `allowDowngrades: false`). | In-place upgrade preserves profile and prevents downgrade install. | Blocked (no VM / no signed GPUI artifact) |
| Installed cold rollback (GPUI #1 -> `v0.4.1`) | Confirm zero GPUI/CLI/Explorer processes remain, uninstall GPUI #1, restore cold pre-native `%LocalAppData%\com.folderpainter.app` backup, reinstall `v0.4.1`. | `v0.4.1` reads profile with no journal/lock conflict (`v0.4.1` does not understand new recovery markers or writer lease). | Blocked (no VM) |
| Portable (`v0.4.1` -> GPUI #1 -> GPUI #2 -> cold rollback) | Extract `FolderPainter_0.4.1_x64-portable.zip`, populate `portable.ini` + `data\`, back up directory, replace binary with GPUI #1 (confirm `windows-x86_64-portable` target never pulls an installer), verify updater refuses installer fallback, test cold rollback from backup. | `%LocalAppData%` untouched throughout; `portable.ini` and `data\` stay isolated and readable. | Blocked (no VM) |

## What the native Windows job actually verifies

The preview workflow covers the shared Rust tests with `bundled-catalog`, phase 2 library migration, phase 3 private-hive Explorer/CLI, phase 4 packs, phase 5 persistence/concurrency, and phase 6 synthetic profile upgrade. The rewrite job also tests the native UI and uses `personal-community-testing`. The separate installed-shell workflow compiles and lints that feature, tests registration decisions and exercises a synthetic two-process launch. Neither workflow installs the app or qualifies a signed upgrade, Classic repair, or cold rollback.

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

- [x] `P1`-`P3` user-reported PASS on isolated unsigned preview (`33ef98c61251f936799d0b26b5d3aee9b51f574e`, `Native GPUI Windows` run `50468431773`, `FolderPainter-GPUI.exe` SHA-256 verified against CI `PE sha256`: `6fa4fedaf63033d35075e9c4a8dc00347a6465280c43b9f29229ff63cea693ba`, Windows 11 Home Single Language Build `26300` 64-bit). Follow-up confirmation: DPI scales (`100%`/`150%`/`200%`) reported working; `About -> Check for updates` online returned `"You are up to date."`. Microsoft Pinyin/Japanese IME at `200%` and `Check for updates` under Offline Lock were not separately confirmed.
- [ ] Launch normally offline, verify first paint and usable keyboard/pointer input, then restart. (Covered under `P1` above on Win11 Build `26300`; Win10 VM still unchecked.)
- [ ] Test display scaling, selection handles and layered editing; save and reopen a test design. (Covered under `P1` above including `100%`/`150%`/`200%` DPI on Win11 Build `26300`; Microsoft Pinyin/Japanese IME at `200%` and Win10 VM still unchecked.)
- [ ] In My Icons, confirm only designs the user saved, created, or imported are listed. Find starter artwork and installed pack artwork under Icons & Packs instead. (Covered under `P2` above on Win11 Build `26300`; Win10 VM still unchecked.)
- [ ] Open Icons & Packs → Community with a fresh test profile. At desktop size and at 150% display scale, confirm the grid fills the space available and visible reviewed thumbnails appear without clicking. Scroll and switch filters during loading; verify the visible tiles and selected preview do not jump back to a stale result. (Covered under `P2` above on Win11 Build `26300`; Win10 VM still unchecked.)
- [ ] With a disposable folder selected, apply a Community icon without saving it first. Check History's icon change, then Undo. On a tile, confirm Save to My Icons and View original are keyboard-reachable and do not apply an icon. Go offline and verify the cached artwork still works. (Covered under `P2`/`P3` above on Win11 Build `26300`; Win10 VM still unchecked.)
- [ ] In the unsigned rewrite-branch ZIP, check all three sources are in one Community view. Verify Folder11 and Minecraft11 require their separate opt-ins and can fetch a user-selected icon. Neither source belongs in the installed build. (Covered under `P2` above on Win11 Build `26300`; personal sources must remain excluded from installed builds.)
- [ ] Exercise the Explorer and recovery checks above on disposable folders. (`R2`/`R3` still open on disposable Win10/11 VMs.)
- [ ] Independently rehearse installed and portable upgrade, rollback and future update handling. (`R1`/`R4`/`R5` still open on disposable Win10/11 VMs.)
      Do not substitute a green CI job for any unchecked row.

**Private MSI rehearsal implementation:** an explicitly feature-gated native
command can drive one verified, same-language MSI major upgrade in a
disposable VM. [Instructions and limits](native-update-preflight.md#private-msi-install-handoff-not-enabled-in-normal-builds).
No signed Windows VM installation, profile migration, rollback, public update,
NSIS/portable handoff or in-app update is certified by this implementation.

## v0.5.0 release decision (2026-12-19)

- **Explicit user approval:** Sahaj approved releasing `v0.5.0` (Rust/GPUI) to `main` on `2026-12-19`, including `installed-shell,personal-community-testing` (`Sameera`, `Folder11`, and `Minecraft11` fetched on demand with zero bundled binaries, per-source opt-in, credits with clickable source links, and non-exportable `.folderpack` guards).
- **Local desktop verification completed by user:** `P1`-`P3` preview on Windows 11 Home Single Language Build `26300` (64-bit), `100%`/`150%`/`200%` DPI, online update check, and iterative local `v0.5.0` testing of `My Icons` grid/favorites/Organize selection, floating **Language** dropdown, **Credits** links, and Classic Explorer `Outdated` -> `Repair / Refresh` (`Position=Top`).
- **Gates waived / unrun (disclosed honestly):** Disposable Windows 10/11 VM gates `R1`-`R5` (cold VM rollback, live Modern sparse MSIX installer upgrade, real process-kill/power-loss during Apply/Undo/Redo, Win10 VM, and IME at `200%`) were not executed; the user explicitly waived them to publish `v0.5.0`.
- **Upgrade caveat:** Users upgrading via NSIS must leave `"Delete application data"` unchecked during `"Uninstall before installing"` and should back up `%LocalAppData%\com.folderpainter.app` first.

## Post-v0.6.0 hardening and open real-world gates (2026-12-23)

- **Native CI & release-staging gates closed:** `.github/workflows/native-windows.yml` now triggers on pushes to `main` (including the synthetic two-process `launch_contract` handoff), and `.github/workflows/release.yml` runs GPUI Clippy (`-D warnings`), GPUI `--tests`, and `launch_contract` before signing any release candidate.
- **MSI-aware updater routing:** `crates/folderpainter-core/src/updater/install_kind.rs` detects `Portable`, `Nsis`, `Msi { EnUs | ZhCn }`, and `Unknown` (`uninstall.exe` check + single-product Windows Installer `UpgradeCode` match). `BundleKind::Msi` no longer falls back to `windows-x86_64` (NSIS). Until live MSI-to-MSI in-app upgrades are verified in a disposable VM, `en-US` MSI opens the matching `_en-US.msi` download URL, `zh-CN` MSI opens Releases for the matching `_zh-CN.msi`, and `Portable`/`Unknown` open Releases.
- **Undo history memory bounded:** `native/src/design_history.rs` interns embedded image data URLs into shared immutable `Arc<str>` buffers (`ImagePool`) and caps retained unique image bytes at `32 MiB` alongside the `50`-entry limit.
- **Localization expanded (all 10 locales):** Added and wired 22 additional `v0.6.0` UI keys across `src/lib/zh.ts` and `src/lib/locales/*.ts` (Settings tabs, Privacy & Network / Offline mode banners, Offline PNG Downloads, Gradient, Start over, Export PNG, and Save to My Icons callsites). Remaining long prose and dynamic backend messages remain follow-up work.
- **Third-party artwork restrictions preserved:** `Folder11` (`icon11-community/Folder11`, upstream personal-use terms; redistribution permission pending) and `Minecraft11` (`dalps/minecraft11`, CC0 does not grant rights to underlying Mojang artwork/trademarks; unofficial fan artwork) remain opt-in, zero-bundled, visibly attributed, and blocked from `.folderpack` and PNG export.
- **Open real-world VM gates (still unchecked, not substituted by CI):**
  - Disposable Windows 10/11 VM process-kill and power-loss testing during Apply/Undo/Redo (`R2`/`R3`).
  - Installed NSIS and MSI upgrade preservation (`v0.4.1` -> current -> next), live in-app MSI upgrade, and cold rollback (`R1`/`R4`/`R5`).
  - Real Windows 10 compatibility, Explorer restart cache checks, and Microsoft Pinyin / Japanese IME at `200%` display scaling.
